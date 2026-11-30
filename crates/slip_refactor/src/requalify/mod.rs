//! Caller-agnostic requalification rule engine for namespace migration
//! (`docs/design/09-namespace-migration.md` §6, §8, §9.1–§9.2, §11.2–§11.3,
//! §17.1 row 6; work package WP-195 / M4-R1a).
//!
//! Shared between the native transform (`slip_refactor::relocate`) and, later,
//! 08's `spell` / `requalify` host calls: this library knows nothing of who
//! calls it. Given a written reference (or dependent name), its [`Unit`], a
//! [`BasisLookup`], and basis-backed decision interfaces ([`CaptureSource`],
//! [`DirectiveSource`], [`AliasSource`]), [`RequalifyEngine`] returns a
//! [`Decision`]:
//! - [`Decision::NotApplicable`]: role or lookup kind owned by another package
//!   (M4-R2 ADL/operators, M4-R4 directives/usings/aliases, or a pure namespace
//!   `Role::Nns` component owned by its qualified reference);
//! - [`Decision::Skip`]: reference in a read-only file whose referent stays
//!   (R1), or a crossing/macro reference needing no edit;
//! - [`Decision::Keep`]: reference kept as written (R2(0), R2(a)–(d), or a
//!   dependent name needing no edit), with an optional `keep` vote (§3.4) when
//!   of interest to the rule and any tier-2 `keep` votes on owned macro-body
//!   qualifier components;
//! - [`Decision::Replace`]: one whole-name `spelled(K, text)` replacement
//!   (R3, R4, R7, R12) at tier 0, 1 or 2;
//! - [`Decision::Refuse`]: refusal with [`Reason`], anchor range, tier,
//!   optional [`MacroSite`], subjects and pin set (§11.3: R1 `not_owned`, R8
//!   `macro_body`/`pasted`, R9 interim `dependent`, R12 `crossing`).
//!
//! No empty-capture test double is exposed on any product path (`WP-195.md`
//! deliverable 8): every caller must supply an explicit [`CaptureSource`].

mod capture;
mod context;
mod rules;
mod tiers;
mod writer;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{FoundSet, WrittenRefId};
use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::written::{FoundScope, Lookup, Role, UsingShadow};
use slip_model::Digest;
use slip_model::edits::{MacroSite, Piece, Reason};
use slip_model::migrate::{ArrivalMover, BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::Ownership;

pub use capture::BasisCaptureSource;
pub use writer::{RequalifyCounters, plan_requalify};

use context::UnitContext;

/// What a file's capture set (`capture(F)`, `09` §6.2 R5) reports for one
/// first identifier in an owned file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureStatus {
    /// Not in `capture(F)`: free to remain as a first identifier.
    Free,
    /// Declared in the destination closure solely as a merging namespace
    /// (`09` §6.2 R5 `merge-only` exemption): does not capture a qualifier
    /// component naming the corresponding source namespace, but captures
    /// anything else.
    MergeOnly,
    /// Enters `capture(F)` solely via an R11 arrival (`09` §6.2 R5 (c3), R11):
    /// captures first identifiers written in a non-moving context whose chain
    /// already holds `--to` when the referent was found outside `--to`.
    Arrival,
    /// Captured (`09` §6.2 R5 (c1)–(c5)): must not remain as a first
    /// identifier.
    Captured,
}

/// Basis-backed query interface for per-file capture sets (`09` §6.2 R5, R10,
/// R11; supplied by WP-196's fold via [`BasisCaptureSource`] in production).
///
/// The engine never implements a default or fallback capture set on any
/// product path (`WP-195.md` deliverable 8): every caller passes an explicit
/// implementation.
pub trait CaptureSource {
    /// Queries whether `ident` is captured in owned file `file` (canonical
    /// absolute path). Implementations backed by the basis must record the
    /// consultation (positive and negative) in `Consulted`.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the underlying basis part cannot be loaded.
    fn capture_status(&mut self, file: &[u8], ident: &[u8]) -> Result<CaptureStatus, String>;

    /// Queries whether a written root namespace identifier (`legacy` or `acme`)
    /// requires a leading `::` in `file` under R10 (`09` §6.2 R10, (c1)/(c3)/
    /// (c4)/(c5)).
    ///
    /// # Errors
    ///
    /// Returns `Err` if the underlying basis part cannot be loaded.
    fn root_shadowed(&mut self, file: &[u8], root_ident: &[u8]) -> Result<bool, String>;

    /// Queries the moving units arriving under `--to` with identifier `ident`
    /// in `file` (`09` §6.2 R11). Used both for owned R11 capture and for
    /// read-only `refuse(not_owned)` pin sets.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the underlying basis part cannot be loaded.
    fn arrival_movers(
        &mut self,
        _file: &[u8],
        _ident: &[u8],
    ) -> Result<Option<Vec<ArrivalMover>>, String> {
        Ok(None)
    }
}

/// Post-image disposition of an owned `using namespace N;` directive
/// (`09` §7 U1; consulted by R2(c)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectiveDecision {
    /// Directive is unchanged: continues nominating its pre-image namespace.
    Untouched,
    /// Directive is replaced in place to nominate `new_target`.
    Retargeted(Vec<Vec<u8>>),
    /// Original directive is kept and a paired directive nominating
    /// `paired_target` is inserted after it.
    Paired(Vec<Vec<u8>>),
}

/// Basis-backed query interface for U1 using-directive decisions (`09` §6.2
/// R2(c), §7 U1).
pub trait DirectiveSource {
    /// Returns the post-image disposition of using-directive `udir_decl`.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the underlying basis part cannot be loaded.
    fn directive_decision(&mut self, udir_decl: DeclId) -> Result<DirectiveDecision, String>;
}

/// Basis-backed query interface for U3 namespace-alias decisions (`09` §6.2
/// R3, §7 U3).
pub trait AliasSource {
    /// Returns the post-image canonical namespace path that `alias_decl`
    /// denotes, or `None` when the alias is untouched (retains its pre-image
    /// target path).
    ///
    /// # Errors
    ///
    /// Returns `Err` if the underlying basis part cannot be loaded.
    fn alias_post_target(&mut self, alias_decl: DeclId) -> Result<Option<Vec<Vec<u8>>>, String>;
}

/// Default [`DirectiveSource`] before U1 (M4-R4) lands: every using-directive
/// is untouched (retains its pre-image nominated namespace).
#[derive(Clone, Copy, Debug, Default)]
pub struct UntouchedDirectives;

impl DirectiveSource for UntouchedDirectives {
    fn directive_decision(&mut self, _udir_decl: DeclId) -> Result<DirectiveDecision, String> {
        Ok(DirectiveDecision::Untouched)
    }
}

/// Default [`AliasSource`] before U3 (M4-R4) lands: every namespace alias is
/// untouched (retains its pre-image target namespace).
#[derive(Clone, Copy, Debug, Default)]
pub struct UntouchedAliases;

impl AliasSource for UntouchedAliases {
    fn alias_post_target(&mut self, _alias_decl: DeclId) -> Result<Option<Vec<Vec<u8>>>, String> {
        Ok(None)
    }
}

/// One resolved written reference passed into [`RequalifyEngine::decide_resolved`].
#[derive(Clone, Copy, Debug)]
pub struct ResolvedRefInput {
    pub id: WrittenRefId,
    pub role: Role,
    pub name: Span,
    pub first: Loc,
    pub referent: DeclId,
    pub found: Option<DeclId>,
    pub enclosing: Option<DeclId>,
    pub global: bool,
    pub how: Lookup,
    pub using_directive: Option<DeclId>,
    pub found_in: FoundScope,
    pub using_shadow: Option<UsingShadow>,
}

/// One dependent written name passed into [`RequalifyEngine::decide_dependent`].
#[derive(Clone, Copy, Debug)]
pub struct DependentRefInput<'a> {
    pub id: WrittenRefId,
    pub role: Role,
    pub name: Span,
    pub enclosing: Option<DeclId>,
    pub unresolved: bool,
    pub found_at_def: Option<FoundSet<'a>>,
}

/// One `keep` vote site (`09` §3.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeepSite {
    pub file: FileId,
    pub lo: u64,
    pub hi: u64,
    pub tier: u64,
    pub macro_site: Option<MacroSite>,
}

/// A whole-name replacement produced by R3, R4, R7, or R12.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    pub file: FileId,
    pub lo: u64,
    pub hi: u64,
    /// Single `Piece::Spelled { key, text }` covering the whole written name (R12).
    pub piece: Piece,
    /// Mover unit keys responsible for this edit (`edits.subjects`).
    pub subjects: Vec<(Digest, String)>,
    pub tier: u64,
    pub macro_site: Option<MacroSite>,
}

/// A refusal produced by R1, R8, R9 (interim), or R12, with its pin set (§11.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub file: FileId,
    pub lo: u64,
    pub hi: u64,
    pub reason: Reason,
    /// Subjects recorded on the `refuse` claim (non-empty when any unit is known).
    pub subjects: Vec<(Digest, String)>,
    /// Pin set (`09` §11.3): sorted `(unit_key, display_name)` pairs; empty means `pin none`.
    pub pins: Vec<(Digest, String)>,
    pub tier: u64,
    pub macro_site: Option<MacroSite>,
}

/// Outcome of deciding one written reference or dependent name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Owned by another package (M4-R2 ADL/operators, M4-R4 directives/usings/
    /// aliases, or pure-namespace `Role::Nns` component owned by its qualified
    /// reference).
    NotApplicable,
    /// Examined and left alone with no claim written (e.g. R1 stayer in a
    /// read-only file, or a reference of no interest to the rule).
    Skip,
    /// Examined and kept as written.
    Keep {
        /// Primary `keep` vote at this reference when of interest to the rule
        /// (§3.4), or `None` when not of interest or not placeable.
        vote: Option<KeepSite>,
        /// Tier-2 `keep` votes on owned macro-body namespace qualifier
        /// components (e.g. `#define NSNAME legacy` used in `NSNAME::s()`,
        /// contesting a mover block's rename of `NSNAME`).
        macro_keeps: Vec<KeepSite>,
    },
    /// Whole written name replaced by one `spelled(K, text)` piece (R12).
    Replace(Replacement),
    /// Refused with a reason and pin set (§11.3).
    Refuse(Refusal),
}

/// Caller-agnostic requalification engine for one translation unit under a
/// folded migration basis.
pub struct RequalifyEngine<'a, 'u, 'k, 'b, L: BasisPartLoader> {
    ctx: UnitContext<'a, 'u, 'k, 'b, L>,
    capture: &'a mut dyn CaptureSource,
    directives: &'a mut dyn DirectiveSource,
    aliases: &'a mut dyn AliasSource,
}

impl<'a, 'u, 'k, 'b, L: BasisPartLoader> RequalifyEngine<'a, 'u, 'k, 'b, L> {
    /// Creates a new engine over `unit` under `rule`, `ownership`, `basis`,
    /// and explicit decision sources (`capture`, `directives`, `aliases`).
    ///
    /// # Errors
    ///
    /// Returns `Err` if `rule` is invalid or `unit` lacks written-reference
    /// tables (`ParseOptions::written`).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        unit: &'a Unit<'u>,
        rule: &'a MigrateRule,
        ownership: &'a Ownership,
        keys: &'a mut Keys<'k>,
        basis: &'a mut BasisLookup<'b, L>,
        subject_path: &'a dyn Fn(FileId) -> Vec<u8>,
        capture: &'a mut dyn CaptureSource,
        directives: &'a mut dyn DirectiveSource,
        aliases: &'a mut dyn AliasSource,
    ) -> Result<Self, String> {
        rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
        if !unit.ast().written_refs.is_on() || !unit.ast().decl_extents.is_on() {
            return Err(
                "RequalifyEngine requires a unit parsed with ParseOptions::written".to_owned()
            );
        }
        let ctx = UnitContext::new(unit, rule, ownership, keys, basis, subject_path)?;
        Ok(RequalifyEngine { ctx, capture, directives, aliases })
    }

    /// Evaluates the requalification rules (R1, R2(0), R2(a)–(d), R3, R4, R7,
    /// R8, R12) on one resolved written reference.
    ///
    /// # Errors
    ///
    /// Returns `Err` on a basis load failure.
    pub fn decide_resolved(&mut self, input: &ResolvedRefInput) -> Result<Decision, String> {
        rules::eval_resolved(&mut self.ctx, self.capture, self.directives, self.aliases, input)
    }

    /// Evaluates the dependent-name rules (R1, R2, R9 interim `refuse(dependent)`)
    /// on one dependent written name.
    ///
    /// # Errors
    ///
    /// Returns `Err` on a basis load failure.
    pub fn decide_dependent(&mut self, input: &DependentRefInput<'_>) -> Result<Decision, String> {
        rules::eval_dependent(&mut self.ctx, self.capture, self.directives, self.aliases, input)
    }
}

impl<L: BasisPartLoader> std::fmt::Debug for RequalifyEngine<'_, '_, '_, '_, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequalifyEngine").field("rule", self.ctx.rule).finish_non_exhaustive()
    }
}
