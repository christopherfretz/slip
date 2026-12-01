//! Caller-agnostic requalification rule engine for namespace migration
//! (`docs/design/09-namespace-migration.md` §6, §8, §9.1–§9.2, §11.2–§11.3,
//! §17.1 row 6; work package WP-195 / M4-R1a).
//!
//! Shared between the native transform (`slip_refactor::relocate`) and, later,
//! 08's `spell` / `requalify` host calls: this library knows nothing of who
//! calls it. Given a written reference (or dependent name), its [`Unit`], a
//! [`BasisLookup`], and basis-backed decision interfaces ([`CaptureSource`],
//! [`DirectiveSource`], [`AliasSource`]), [`RequalifyEngine`] returns a
//! [`Decision`]. Every row the engine is given ends in exactly one of
//! (WP-195 fix round 2, ruling 0: no silent path):
//! - [`Decision::Keep`]: evaluated and kept as written (R2(0), R2(a)–(d),
//!   R2(c), a using-shadow, an ADL reach that still finds the callee, a
//!   read-only reading that needs no edit), with a `keep` vote on its owned
//!   bytes (§3.4, WA1/WA2), tier-2 votes on owned macro-body qualifier
//!   components, and, where another reading of the same bytes may need an
//!   edit, the one spelling this reading accepts (SF-B2);
//! - [`Decision::Replace`]: one whole-name `spelled(K, text)` replacement
//!   (R3, R4, R7, R12) at tier 0, 1 or 2;
//! - [`Decision::Refuse`]: refusal with [`Reason`], anchor range, tier,
//!   optional [`MacroSite`], subjects and a pin set that cures (§11.3), or
//!   `pin none` where only a named user action cures;
//! - [`Decision::Component`]: a namespace component of a qualified name,
//!   decided by the row it qualifies. The writer checks that such a row was
//!   decided; one that was not is a default reached (counted, see
//!   [`defaults_reached_total`]).
//!
//! No empty-capture test double is exposed on any product path (`WP-195.md`
//! deliverable 8): every caller must supply an explicit [`CaptureSource`].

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
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::Ownership;

pub use writer::{RequalifyCounters, defaults_reached_total, plan_requalify};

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
    /// Captured (`09` §6.2 R5 (c1)–(c5)): must not remain as a first
    /// identifier.
    Captured,
}

/// Basis-backed query interface for per-file capture sets (`09` §6.2 R5, R10;
/// supplied by WP-196's fold in production).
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
    /// Kiln selected a built-in candidate (`REF_BUILTIN`): no entity, no
    /// name to respell.
    pub builtin: bool,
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
    /// The one replacement this reading accepts at the site (WP-195 fix
    /// round 2, SF-B2; `spec/edits.md` §4.3): a `spelled(K, text)` piece that
    /// this reading's own R3/R4 construction proves still names its referent
    /// `K` here. `None`: the reading accepts no replacement.
    pub accepts: Option<Piece>,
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
    /// The named cause (WP-195 fix round 3): where Slip cannot see, it
    /// refuses loudly, naming what is missing ([`cause`]). Written as the
    /// claim's note and counted in `m4.r1a.cause.*`; `None` for a refusal
    /// whose reason says it all.
    pub cause: Option<&'static str>,
}

/// Named causes of a refusal (WP-195 fix round 3). A `kiln/` cause names
/// the Kiln query whose answer would let the engine decide; when Kiln
/// lands it, a follow-up replaces the refusal with the query
/// (`docs/requests/kiln-workarounds.md`).
pub mod cause {
    /// A found declaration was reached through a using-declaration that
    /// Kiln recorded no using-shadow for (the written qualifier names a
    /// namespace other than the declaration's, and no using-directive
    /// explains it).
    pub const KILN_MISSING_SHADOW: &str = "kiln/missing-shadow";
    /// An operator with rewritten or reversed candidates (`==`, `!=`, `<`,
    /// `>`, `<=`, `>=`, `<=>`) whose candidate set could gain a declaration:
    /// Kiln does not give the operator names searched (Q2).
    pub const KILN_OPERATOR_CANDIDATES: &str = "kiln/operator-candidates";
    /// The names index was asked about a namespace whose lookup it cannot
    /// answer (a using-directive in it, or an inline child): Kiln's
    /// qualified lookup into a namespace answers it (Q1).
    pub const KILN_NAMESPACE_LOOKUP: &str = "kiln/namespace-lookup";
    /// The capture test has no identifier to ask about (a pasted name, a
    /// qualifier component with no declaration name, a name with no file):
    /// Kiln's unqualified lookup at the written position answers it (Q4,
    /// WP-3696).
    pub const KILN_UNQUALIFIED_LOOKUP: &str = "kiln/unqualified-lookup";
    /// A using-directive's or namespace alias's target whose first
    /// identifier is captured (`09` §6.2 R5, R11), not respellable from the
    /// root to what it found.
    pub const CAPTURED_TARGET: &str = "captured_target";
    /// A `stay` on a namespace-scope alias or using-declaration whose block
    /// moves (or a moving one whose block stays): the block planner renames
    /// a mixed block whole and cannot honour it (WA-C4; WP-193 N-D2,
    /// WP-194's wraps remove it).
    pub const STAY_NOT_HONOURED: &str = "stay_not_honoured";
    /// A using-directive's or namespace alias's target that would name no
    /// namespace post-image (the M4-R4 guard, WP-195 fix round 4, until
    /// M4-R4 retargets it): every part of the target under `from` moves
    /// away, or the spelling, written relative to a moving holder, reaches
    /// no namespace that exists.
    pub const DANGLING_TARGET: &str = "dangling_target";
    /// A row of the written-reference table that reached no decision
    /// (ruling 0, SF-C1): never silently skipped.
    pub const INTERNAL_DEFAULT_REACHED: &str = "internal/default-reached";
    /// Every cause, for the `m4.r1a.cause.*` counters.
    pub const ALL: [&str; 8] = [
        KILN_MISSING_SHADOW,
        KILN_OPERATOR_CANDIDATES,
        KILN_NAMESPACE_LOOKUP,
        KILN_UNQUALIFIED_LOOKUP,
        CAPTURED_TARGET,
        STAY_NOT_HONOURED,
        DANGLING_TARGET,
        INTERNAL_DEFAULT_REACHED,
    ];
    /// The counter that counts refusals of cause `c`: `m4.r1a.cause.` and
    /// `c` with `/` as `.` and `-` as `_`.
    #[must_use]
    pub fn counter_name(c: &str) -> String {
        format!("m4.r1a.cause.{}", c.replace('/', ".").replace('-', "_"))
    }
}

/// Outcome of deciding one written reference or dependent name.
///
/// There is no "not applicable" and no "skip" (WP-195 fix round 2, ruling
/// 0): a row is kept, replaced or refused, or is a namespace component that
/// the row it qualifies decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// A pure namespace (or namespace-alias) `Role::Nns` component: decided
    /// with the qualified reference it belongs to (R3, R12), which the writer
    /// checks was decided.
    Component,
    /// Examined and kept as written.
    Keep {
        /// Primary `keep` vote on this reading's owned bytes (§3.4, WA1/WA2,
        /// WB1: on the name token's own bytes, at its own tier), or `None`
        /// when no byte of the name is owned (a read-only file, a pasted
        /// name), or for an operator token or ud-suffix, which no reading
        /// ever replaces (an operator that needs an edit is refused).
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

    /// The refusal for row `id` of the unit's table when it reached no
    /// decision (ruling 0, SF-C1): `pin none`, cause
    /// [`cause::INTERNAL_DEFAULT_REACHED`]. The writer gives it to every
    /// row it could not account for, so a default refuses the unit.
    #[must_use]
    pub fn refuse_unreached(&mut self, id: WrittenRefId) -> Decision {
        rules::refuse_unreached(&mut self.ctx, id)
    }

    /// The namespace (or namespace-alias) components of entry `id`'s
    /// qualifier: the `Role::Nns` rows that `id`'s decision decides
    /// ([`Decision::Component`]).
    #[must_use]
    pub fn qualifier_components(&self, id: WrittenRefId) -> Vec<WrittenRefId> {
        self.ctx.ns_qualifier_chain(id).components
    }
}

impl<L: BasisPartLoader> std::fmt::Debug for RequalifyEngine<'_, '_, '_, '_, L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequalifyEngine").field("rule", self.ctx.rule).finish_non_exhaustive()
    }
}
