//! The relaxed-pair digest (`stream'`, `list'`, `RelaxedUnit`;
//! `spec/digest.md` §8, §9; `docs/design/notes/m4-trusted-base-gaps.md` §1.1,
//! §5.1; work package WP-187).
//!
//! When a walk is given [`Relax`], every candidate in a unit's own stream
//! (`UnresolvedLookupExpr.b`, `TemplateTables.oper_lookups`, `StringLiteral`)
//! or own fact list (`Fact::Found`, `Fact::Oper`) is recorded with a site byte
//! before its payload (`0` not a site, `1` set site, `2` string site), while
//! the strict stream `s`, its digest, `digest.bytes`, keys, memos, names, and
//! causes remain byte-identical to a walk without `Relax`. The operator list of
//! a dependent range-for is a candidate too, with the byte `4` (WP-876). Where
//! the set of a call's callee is a site, what the strict stream says of the
//! callee's form, bare or with a path, is left out too (WP-973). Of a callee that is
//! a plain name nothing but the name and the site stays (WP-1038).
//!
//! In production (WP-187), [`Relax::production`] installs no site predicate
//! (every candidate gets byte `0`, so no `RelaxedUnit` is ever produced and no
//! verdict changes). Tests drive the splice via [`Relax::with_predicate`].

use std::collections::{BTreeSet, HashMap};

use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::written_refs::{SpecRefId, WrittenRefId};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, StmtId, StringLitId};
use slip_kiln::kiln::pp::PpRecord;
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::keys::{KeyKind, Rule, RuleTable};
pub use slip_model::relaxed::{CallForm, Gap, RelaxedSite, RelaxedUnit, SetElem, SiteKind};
use slip_model::relaxed::{
    CallPicks, SCOPED_UNRELATED, frame_digest, frame_with_forms, payload_digest, picks_digest,
    relaxed_digest, set_payload_digest_checked, spelling_digest, text_digest,
};
use slip_model::wire::Encoder;

use crate::gpat::{RelaxScope, RuleScope, SetJoin, StmtRefusal};
use crate::relax_str::{MarkableEdit, RelaxSide};
use crate::stream::Stream;
use crate::units::Written;
use crate::walk::Walk;

/// Named fail-closed cause when a recording input required by `Relax` is absent
/// (`spec/digest.md` §8, `docs/wp/WP-187.md` deliverable 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelaxMissing {
    /// Kiln's written-reference table is off or has unrecorded sources.
    WrittenRefs,
    /// Kiln's pattern-node table is absent.
    PatternNodes,
    /// Kiln's per-specialisation row table is absent.
    SpecRows,
    /// Kiln's preprocessing record (`PpRecord`) is absent.
    PpRecord,
}

impl RelaxMissing {
    /// All four missing-input causes, in index order.
    pub const ALL: [RelaxMissing; 4] = [
        RelaxMissing::WrittenRefs,
        RelaxMissing::PatternNodes,
        RelaxMissing::SpecRows,
        RelaxMissing::PpRecord,
    ];

    const fn index(self) -> usize {
        match self {
            RelaxMissing::WrittenRefs => 0,
            RelaxMissing::PatternNodes => 1,
            RelaxMissing::SpecRows => 2,
            RelaxMissing::PpRecord => 3,
        }
    }

    /// Canonical cause name.
    pub const fn name(self) -> &'static str {
        match self {
            RelaxMissing::WrittenRefs => "relax/no-written-refs",
            RelaxMissing::PatternNodes => "relax/no-pattern-nodes",
            RelaxMissing::SpecRows => "relax/no-spec-rows",
            RelaxMissing::PpRecord => "relax/no-pp-record",
        }
    }

    /// Shard counter name for candidates kept strict due to this absent input
    /// (`spec/digest.md` §12).
    pub const fn counter_name(self) -> &'static str {
        match self {
            RelaxMissing::WrittenRefs => "digest.relax.no_tables.written_refs",
            RelaxMissing::PatternNodes => "digest.relax.no_tables.pattern_nodes",
            RelaxMissing::SpecRows => "digest.relax.no_tables.spec_rows",
            RelaxMissing::PpRecord => "digest.relax.no_tables.pp_record",
        }
    }
}

/// Availability of the recording inputs required by `Relax`
/// (`m4-trusted-base-gaps.md` §1.1 S7; `docs/wp/WP-187.md` deliverable 4).
#[derive(Clone, Copy, Debug, Default)]
pub struct RelaxTables<'a> {
    /// Kiln's written-reference table is on and has no unrecorded sources.
    pub written_refs: bool,
    /// Kiln's pattern-node mapping is recorded.
    pub pattern_nodes: bool,
    /// Kiln's per-specialisation rows are recorded.
    pub spec_rows: bool,
    /// Kiln's preprocessing record, when recorded.
    pub pp_record: Option<&'a PpRecord>,
}

impl<'a> RelaxTables<'a> {
    /// Reads the recording-input status from a parsed Kiln [`slip_kiln::Unit`].
    pub fn from_unit(unit: &'a slip_kiln::Unit<'_>) -> RelaxTables<'a> {
        Self::from_written_refs(&unit.ast().written_refs, unit.pp_record())
    }

    /// Builds [`RelaxTables`] from Kiln's [`WrittenRefs`] and optional [`PpRecord`].
    ///
    /// In Kiln at the pinned revision, `entries` (written references),
    /// `spec_nodes` (pattern nodes), and `specs` (per-specialisation rows) are
    /// all gated by the single `WrittenRefs::is_on()` switch and share
    /// `WrittenRefs::unrecorded()`; Kiln exposes no separate recording switch
    /// for pattern nodes or specialisation rows (`has_pattern_nodes()` and
    /// `spec_len()` report non-emptiness, which is legitimately false/0 for
    /// units with no templates or no instantiations). All four fields remain
    /// distinct on [`RelaxTables`] so each missing cause is checked and
    /// surfaced independently through [`RelaxMissing`] and
    /// `digest.relax.no_tables.<cause>`.
    pub fn from_written_refs(
        wr: &slip_kiln::kiln::ast::written_refs::WrittenRefs,
        pp_record: Option<&'a PpRecord>,
    ) -> RelaxTables<'a> {
        let written_ok = wr.is_on() && wr.unrecorded().is_empty();
        RelaxTables {
            written_refs: written_ok,
            pattern_nodes: written_ok,
            spec_rows: written_ok,
            pp_record,
        }
    }

    /// True when all three tables required for set sites are present.
    pub const fn has_set_tables(&self) -> bool {
        self.written_refs && self.pattern_nodes && self.spec_rows
    }

    /// True when the preprocessing record required for string sites is present.
    pub const fn has_string_tables(&self) -> bool {
        self.pp_record.is_some()
    }

    /// Named missing causes for set sites (empty when all three are present).
    pub fn missing_for_sets(&self) -> Vec<RelaxMissing> {
        let mut out = Vec::new();
        if !self.written_refs {
            out.push(RelaxMissing::WrittenRefs);
        }
        if !self.pattern_nodes {
            out.push(RelaxMissing::PatternNodes);
        }
        if !self.spec_rows {
            out.push(RelaxMissing::SpecRows);
        }
        out
    }

    /// Named missing cause for string sites (`None` when `pp_record` is present).
    pub const fn missing_for_strings(&self) -> Option<RelaxMissing> {
        if self.pp_record.is_none() { Some(RelaxMissing::PpRecord) } else { None }
    }
}

/// Which of the candidate positions a candidate sits at (`spec/digest.md` §8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CandidateKind {
    /// `UnresolvedLookupExpr.b` in the unit's own stream.
    UnresolvedLookup,
    /// `TemplateTables.oper_lookups` after the presence bit in the unit's own stream.
    OperLookup,
    /// `Fact::Found` in the unit's own fact list (`list'`).
    FactFound,
    /// `Fact::Oper` in the unit's own fact list (`list'`).
    FactOper,
    /// `StringLiteral` (type, kind, and string) in the unit's own stream.
    StringLiteral,
}

impl CandidateKind {
    pub const fn is_set(self) -> bool {
        matches!(
            self,
            CandidateKind::UnresolvedLookup
                | CandidateKind::OperLookup
                | CandidateKind::FactFound
                | CandidateKind::FactOper
        )
    }

    pub const fn is_string(self) -> bool {
        matches!(self, CandidateKind::StringLiteral)
    }
}

/// Context passed to a site predicate at a candidate position.
#[derive(Clone, Copy)]
pub struct Candidate<'a> {
    pub kind: CandidateKind,
    pub expr: ExprId,
    /// For `StringLiteral`: `true` when the literal is the operand (through
    /// parentheses only) of an `ArrayToPointerDecay` written in the same stream
    /// and `by_value == 0`.
    pub decayed: bool,
    /// The exact strict payload bytes that follow byte `0` (or that byte `1`/`2`
    /// replace).
    pub strict_payload: &'a [u8],
    /// For set candidates: the deduplicated, sorted `write_ref` byte encodings
    /// produced by `Walk::write_refs_sorted_encoded` (empty for `StringLiteral`
    /// and empty sets; WP-187 N-a).
    pub encoded_refs: &'a [Vec<u8>],
    pub ast: &'a Ast,
    pub sm: &'a SourceManager,
    pub pp_record: Option<&'a PpRecord>,
}

impl std::fmt::Debug for Candidate<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Candidate")
            .field("kind", &self.kind)
            .field("expr", &self.expr)
            .field("decayed", &self.decayed)
            .field("strict_payload_len", &self.strict_payload.len())
            .field("encoded_refs_len", &self.encoded_refs.len())
            .field("pp_record", &self.pp_record.is_some())
            .finish_non_exhaustive()
    }
}

/// Per-element metadata supplied by a set-site predicate, parallel to
/// [`Candidate::encoded_refs`] (`m4-trusted-base-gaps.md` §3.1; WP-187 N-a).
///
/// The walk takes each element's `ref_bytes` directly from `write_refs_sorted`
/// rather than from the predicate, so no predicate can re-split the payload
/// bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SetElemMeta {
    pub key: Option<Digest>,
    pub scoped: u64,
}

/// Per-set-site data returned by a site predicate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetSiteData {
    pub keep: bool,
    pub rows: u64,
    pub hider: bool,
    /// `RelaxedSite::clear` (WP-189 FR5).
    pub clear: bool,
    /// `RelaxedSite::hider_refs` (WP-189 FR6).
    pub hider_refs: Vec<Vec<u8>>,
    /// Per-element `(key, scoped)` metadata, parallel to
    /// [`Candidate::encoded_refs`]. Must match `encoded_refs.len()` (else the
    /// candidate fails closed as `NotAdmitted`).
    pub elem_meta: Vec<SetElemMeta>,
    /// Encoded selection rows for `sel` (§3.2); sorted and deduplicated when
    /// building `sel`.
    pub sel_rows: Vec<Vec<u8>>,
}

/// One part of a string site's marked content (`m4-trusted-base-gaps.md` §4.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkedPart {
    /// Unmarked stretch of tokens (`uv 0, uv len, bytes`).
    Unmarked(Vec<u8>),
    /// Marked run (`uv 1, uv len, payload`).
    Marked(Vec<u8>),
}

/// Encodes the marked content that follows byte `2` for a string site
/// (`m4-trusted-base-gaps.md` §4.2): literal kind tag, element type digest
/// (no bound), count, then each part (`uv 0, bytes` or `uv 1, bytes`).
pub fn encode_marked_content(
    kind_tag: u64,
    elem_type_digest: &Digest,
    parts: &[MarkedPart],
) -> Vec<u8> {
    let mut e = Encoder::new();
    e.uv(kind_tag).digest(elem_type_digest).count(parts.len());
    for part in parts {
        match part {
            MarkedPart::Unmarked(b) => {
                e.uv(0).bytes(b);
            }
            MarkedPart::Marked(p) => {
                e.uv(1).bytes(p);
            }
        }
    }
    e.into_bytes()
}

/// Encodes `sel` (`m4-trusted-base-gaps.md` §3.2): count of set sites, then per
/// set site a count and its sorted, deduplicated length-prefixed rows.
pub fn encode_sel(per_site_rows: &[Vec<Vec<u8>>]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(per_site_rows.len());
    for rows in per_site_rows {
        let mut sorted: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
        sorted.sort_unstable();
        sorted.dedup();
        e.count(sorted.len());
        for row in sorted {
            e.bytes(row);
        }
    }
    e.into_bytes()
}

/// Per-string-site data returned by a site predicate.
///
/// The predicate supplies structured content; [`relax.rs`](self) encodes it
/// through [`encode_marked_content`] when framing `stream'`, rather than
/// trusting each predicate to frame its own bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringSiteData {
    /// The proof for this string site. Only in memory, never a stream tag.
    pub kind: SiteKind,
    /// String literal kind tag (`tag StringKind`).
    pub kind_tag: u64,
    /// Element type digest (no array bound).
    pub elem_type_digest: Digest,
    /// Unmarked stretches and marked runs, in order.
    pub parts: Vec<MarkedPart>,
    /// Claim indices of the markers, in order.
    pub marks: Vec<u64>,
    /// See [`RelaxedSite::spaces`].
    pub spaces: Vec<(u64, u64)>,
    /// See [`RelaxedSite::gap`].
    pub gap: Option<Gap>,
}

/// Decision of a site predicate at one candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteDecision {
    /// Not a site: byte `0`, strict payload follows.
    NotSite,
    /// Candidate rejected (counted in `digest.relax.sites.not_admitted`): byte `0`,
    /// strict payload follows.
    NotAdmitted,
    /// Set site (byte `1`, nothing follows).
    Set(SetSiteData),
    /// String site (byte `2`, marked content follows).
    String(StringSiteData),
}

/// Site predicate callback signature.
pub type SitePredicate<'a> = &'a dyn Fn(&Candidate<'_>) -> SiteDecision;

/// Configuration for a relaxed walk (`m4-trusted-base-gaps.md` §1.1, §3,
/// §4.2).
///
/// Production post-image walks (step 1) construct this via
/// [`Relax::production`] or [`Relax::for_strings`] (with `OVLY` v2 markable
/// edits for G-str, WP-188); either enables G-pat set sites when a namespace
/// rule is used in this observer (`rule_use`). Pre-image walks (step 4)
/// construct this via [`Relax::for_pre`] with the [`RelaxScope`] returned by
/// step 1, or via [`Relax::for_strings`] when step 1 returned none. Tests can
/// also drive the splice directly via [`Relax::with_predicate`].
#[derive(Clone, Copy)]
pub struct Relax<'a> {
    pub tables: RelaxTables<'a>,
    /// Which image this walk is digesting (`Pre` reads `pre_lo..pre_hi`,
    /// `Post` reads `post_lo..post_hi`).
    pub side: RelaxSide,
    /// Markable edits for G-str (`m4-trusted-base-gaps.md` §4.2); empty when
    /// no namespace rule or no `OVLY` v2 markable span is present.
    pub edits: &'a [MarkableEdit],
    predicate: Option<SitePredicate<'a>>,
    scope: Option<&'a RelaxScope>,
    /// The observer's main file (WP-189 FR2 MF3): a set site written in it
    /// (not in a re-inclusion of it) carries `RelaxedSite::main`. `None`
    /// marks no site.
    main_file: Option<FileId>,
    /// The longest redeclaration chain of a C-linkage entity that G-pat's
    /// split rule reads; a longer one is split (fail closed). `REDECL_LIMIT`
    /// in production; lowered only by tests
    /// ([`Relax::with_c_linkage_redecl_limit`], WP-189 FR6).
    c_linkage_redecl_limit: usize,
}

impl std::fmt::Debug for Relax<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relax")
            .field("tables", &self.tables)
            .field("side", &self.side)
            .field("edits_len", &self.edits.len())
            .field("predicate", &self.predicate.is_some())
            .field("scope", &self.scope.is_some())
            .field("main_file", &self.main_file)
            .field("c_linkage_redecl_limit", &self.c_linkage_redecl_limit)
            .finish()
    }
}

impl<'a> Relax<'a> {
    /// Whether any relaxed site kind (G-dep, G-pat, or G-str) is switched on in
    /// production `slip verify` (`docs/wp/WP-187.md`, `docs/wp/WP-189.md`).
    ///
    /// `true` since WP-188 (G-str) and WP-189 (G-pat).
    pub const fn any_site_enabled() -> bool {
        Self::set_sites_enabled() || Self::string_sites_enabled()
    }

    /// Whether set sites (G-pat) are switched on in production `slip verify`
    /// (`true` since WP-189; active only under a used namespace rule).
    pub const fn set_sites_enabled() -> bool {
        true
    }

    /// Whether string sites (G-str) are switched on in production `slip verify`
    /// (`true` in WP-188, active for `OVLY` v2 overlays with markable edits;
    /// with or without a namespace rule since WP-285).
    pub const fn string_sites_enabled() -> bool {
        true
    }

    /// Production configuration for the post-image walk (step 1) with no
    /// markable edits: checks recording tables and runs G-pat set sites using
    /// the observer's own `rule_use` (emits nothing when no namespace rule is
    /// used); admits no string sites.
    pub const fn production(tables: RelaxTables<'a>) -> Relax<'a> {
        Relax {
            tables,
            side: RelaxSide::Post,
            edits: &[],
            predicate: None,
            scope: None,
            main_file: None,
            c_linkage_redecl_limit: crate::units::REDECL_LIMIT,
        }
    }

    /// Production configuration for G-str (`m4-trusted-base-gaps.md` §4.2,
    /// WP-188): admits string sites whose edited tokens align with `edits` on
    /// `side`. On the post-image it also runs G-pat as [`Relax::production`]
    /// does.
    pub const fn for_strings(
        tables: RelaxTables<'a>,
        side: RelaxSide,
        edits: &'a [MarkableEdit],
    ) -> Relax<'a> {
        Relax {
            tables,
            side,
            edits,
            predicate: None,
            scope: None,
            main_file: None,
            c_linkage_redecl_limit: crate::units::REDECL_LIMIT,
        }
    }

    /// Production configuration for the pre-image walk (step 4): runs G-pat set
    /// sites against the used-namespace-rule [`RelaxScope`] carried from step 1,
    /// and G-str string sites against `edits` on [`RelaxSide::Pre`].
    pub const fn for_pre(
        tables: RelaxTables<'a>,
        scope: &'a RelaxScope,
        edits: &'a [MarkableEdit],
    ) -> Relax<'a> {
        Relax {
            tables,
            side: RelaxSide::Pre,
            edits,
            predicate: None,
            scope: Some(scope),
            main_file: None,
            c_linkage_redecl_limit: crate::units::REDECL_LIMIT,
        }
    }

    /// Test-only configuration that drives the relaxed-pair splice via
    /// `predicate`. Still enforces recording-table fail-closed checks: if the
    /// required table for a candidate's kind is absent, the predicate is NOT
    /// allowed to admit a site (the candidate stays strict with byte `0` and
    /// `digest.relax.no_tables` plus `digest.relax.no_tables.<cause>` are
    /// incremented).
    #[doc(hidden)]
    pub fn with_predicate(tables: RelaxTables<'a>, predicate: SitePredicate<'a>) -> Relax<'a> {
        Relax {
            tables,
            side: RelaxSide::Post,
            edits: &[],
            predicate: Some(predicate),
            scope: None,
            main_file: None,
            c_linkage_redecl_limit: crate::units::REDECL_LIMIT,
        }
    }
}

impl Relax<'_> {
    /// The same configuration with the observer's main file (WP-189 FR2 MF3,
    /// `spec/verify.md` §4 step 2r), when the front end entered one: set
    /// sites written in `main` carry `RelaxedSite::main`, so a lost
    /// non-moving member there may pass. `None` keeps every site strict.
    #[must_use]
    pub const fn with_main(mut self, main: Option<FileId>) -> Self {
        self.main_file = main;
        self
    }

    /// Test-only: lowers the redeclaration-chain limit of G-pat's C-linkage
    /// split rule to `limit` (WP-189 FR6, re-check e E4lim), so a test can
    /// reach the guard: a C-linkage entity with a longer chain is split, its
    /// element `scoped` 0 (fail closed). Production keeps `REDECL_LIMIT`.
    #[doc(hidden)]
    #[must_use]
    pub const fn with_c_linkage_redecl_limit(mut self, limit: usize) -> Self {
        self.c_linkage_redecl_limit = limit;
        self
    }

    /// The C-linkage split rule's redeclaration-chain limit.
    pub(crate) const fn c_linkage_redecl_limit(&self) -> usize {
        self.c_linkage_redecl_limit
    }
}

/// Whether `loc` is written in the observer's main file `main` itself: its
/// expansion is in `main`'s own buffer range, not in an inclusion (so a
/// re-inclusion of the main file, or a file another observer includes, is
/// not; WP-189 FR2 MF3). Fails closed (`false`) for any location the source
/// manager cannot place.
fn written_in_main(sm: &SourceManager, main: Option<FileId>, loc: Loc) -> bool {
    let Some(main) = main else {
        return false;
    };
    let at = sm.expansion_loc(loc);
    if !at.is_valid() || sm.include_loc(at).is_valid() {
        return false;
    }
    sm.offset_of(at).is_some_and(|(f, _)| f == main)
}

/// Per-walk relaxed state stored on [`Walk`].
pub(crate) struct RelaxState<'a> {
    pub config: Relax<'a>,
    holders: crate::relax_str::Holders<'a>,
    pub sites_sets: u64,
    pub sites_strings: u64,
    pub sites_not_admitted: u64,
    pub sites_statements: u64,
    /// By [`StmtRefusal`].
    stmt_not_admitted: [u64; StmtRefusal::COUNT],
    pub no_tables: u64,
    pub no_tables_by_cause: [u64; 4],
    pub missing: BTreeSet<RelaxMissing>,
}

impl<'a> RelaxState<'a> {
    pub(crate) fn new(config: Relax<'a>) -> RelaxState<'a> {
        let mut missing = BTreeSet::new();
        for m in config.tables.missing_for_sets() {
            missing.insert(m);
        }
        if (config.predicate.is_some() || !config.edits.is_empty())
            && let Some(m) = config.tables.missing_for_strings()
        {
            missing.insert(m);
        }
        RelaxState {
            config,
            holders: crate::relax_str::Holders::default(),
            sites_sets: 0,
            sites_strings: 0,
            sites_not_admitted: 0,
            sites_statements: 0,
            stmt_not_admitted: [0; StmtRefusal::COUNT],
            no_tables: 0,
            no_tables_by_cause: [0; 4],
            missing,
        }
    }

    /// Whether the tables that a set site needs are there; counts a candidate
    /// without them.
    fn has_set_tables(&mut self) -> bool {
        let has = self.config.tables.has_set_tables();
        if !has {
            self.no_tables += 1;
            for m in self.config.tables.missing_for_sets() {
                self.no_tables_by_cause[m.index()] += 1;
                self.missing.insert(m);
            }
        }
        has
    }

    /// Appends non-zero `digest.relax.*` counters to `counters`.
    pub(crate) fn counters(&self, out: &mut Vec<slip_model::Counter>) {
        for (name, value) in [
            ("digest.relax.no_tables", self.no_tables),
            ("digest.relax.sites.not_admitted", self.sites_not_admitted),
            ("digest.relax.sites.sets", self.sites_sets),
            ("digest.relax.sites.statements", self.sites_statements),
            ("digest.relax.sites.stmt_not_admitted", self.stmt_not_admitted.iter().sum()),
            ("digest.relax.sites.strings", self.sites_strings),
        ]
        .into_iter()
        .chain(StmtRefusal::COUNTERS.into_iter().zip(self.stmt_not_admitted))
        {
            if value > 0 {
                out.push(slip_model::Counter { name: name.to_owned(), value });
            }
        }
        for m in RelaxMissing::ALL {
            let value = self.no_tables_by_cause[m.index()];
            if value > 0 {
                out.push(slip_model::Counter { name: m.counter_name().to_owned(), value });
            }
        }
    }
}

/// Replacement recorded at one candidate in `stream'` (predicate mode).
#[derive(Clone, Debug)]
enum EditKind {
    Strict,
    Set,
    String { kind_tag: u64, elem_type_digest: Digest, parts: Vec<MarkedPart> },
}

#[derive(Clone, Debug)]
struct StreamEdit {
    start: usize,
    end: usize,
    kind: EditKind,
}

/// Candidate recorded in `stream'` during production G-pat, finalized after the
/// strict walk finishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PendingEdit {
    Strict {
        start: usize,
        end: usize,
    },
    Candidate {
        start: usize,
        end: usize,
        decls: Vec<DeclId>,
        join: SetJoin,
        /// The callee whose set it is, and whether it is written with a path
        /// (WP-973).
        callee: Option<(ExprId, bool)>,
    },
    /// A part of the strict stream that says how `callee` is written, bare or
    /// with a path. Where the callee's set is a site, `mark` stands for it:
    /// a byte that the strict stream does not have there (WP-973).
    CallForm {
        start: usize,
        end: usize,
        callee: ExprId,
        mark: u8,
    },
    /// The callee of a dependent call that the front end resolved at the definition
    /// to `function`, by its path (WP-1038). It is a site like the bare callee, of
    /// which `stream'` has the name and the set alone.
    Resolved {
        start: usize,
        end: usize,
        callee: ExprId,
        function: DeclId,
    },
    /// The operator list of a dependent range-for (WP-876).
    Statement {
        start: usize,
        end: usize,
        decls: Vec<DeclId>,
        st: StmtId,
    },
    /// The member list of a class (WP-877).
    Members {
        start: usize,
        end: usize,
        members: Vec<Listed>,
    },
    /// A G-str string site (WP-188), final when recorded: byte `2` and its
    /// marked content replace the strict payload.
    String {
        start: usize,
        end: usize,
        kind_tag: u64,
        elem_type_digest: Digest,
        parts: Vec<MarkedPart>,
        site: Box<RelaxedSite>,
    },
}

/// One entry of a class's member list, in the order of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    /// The member's key as the list writes it.
    key: Vec<u8>,
    /// How many `static_assert` members of the class have it.
    assertions: usize,
}

/// One fact-list entry recorded during production G-pat, finalized after the
/// strict walk finishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PendingFact {
    Raw(Vec<u8>),
    Set { tag: u64, decls: Vec<DeclId>, strict_bytes: Vec<u8>, join: SetJoin },
}

/// Per-unit pending G-pat data saved until `rule_use` and strict outputs are
/// finalized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingUnitRelax {
    strict_stream: Vec<u8>,
    edits: Vec<PendingEdit>,
    facts: Vec<PendingFact>,
    list_due: bool,
}

/// Output of `Walk::relax_finish`: either already finalized (predicate mode) or
/// pending post-walk G-pat finalization (production mode).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UnitRelaxOut {
    Ready(RelaxedDraft),
    Pending(PendingUnitRelax),
}

/// Per-unit relaxed recorder held in `UnitState::relax` while a unit's own
/// stream is written.
#[derive(Clone, Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "per-unit relaxed recording state separates mode and stream/list/pending presence flags"
)]
pub(crate) struct UnitRelax {
    /// Identity of the unit's own `Stream` (hashed with `UNIT_TAG`). Any nested
    /// stream (type digest, key, profile, sorted sub-stream, scratch) has a
    /// different id and is ignored automatically.
    stream_id: u64,
    /// `true` in production G-pat mode (deferred finalization); `false` in
    /// test-predicate mode (synchronous finalization).
    production: bool,
    /// Byte offset in the strict stream right before `write_unit_list`.
    stream_end: Option<usize>,
    /// Candidate edits in `stream'`, in strictly non-decreasing offset order
    /// (predicate mode).
    edits: Vec<StreamEdit>,
    has_stream_site: bool,
    /// Built `list'` bytes (predicate mode: empty unless `due || has_list_site`).
    list_prime: Vec<u8>,
    has_list_site: bool,
    /// Sites in `stream'` order, then `list'` order (predicate mode).
    sites: Vec<RelaxedSite>,
    /// Per-set-site selection rows (predicate mode; parallel to set sites).
    set_sels: Vec<Vec<Vec<u8>>>,
    /// Pending `stream'` edits (production G-pat mode).
    pending_edits: Vec<PendingEdit>,
    /// Pending `list'` entries (production G-pat mode).
    pending_facts: Vec<PendingFact>,
    pending_list_due: bool,
    has_pending_site: bool,
    /// The callees of the calls written so far whose set can be a site
    /// (production G-pat mode).
    callees: HashMap<ExprId, Callee>,
}

/// What of a callee `stream'` leaves out.
#[derive(Clone, Copy, Debug)]
enum Callee {
    /// With written template arguments: the qualifier and whether it is open.
    TemplateId,
    /// A plain name: the whole node but the name and the set, since with a path it
    /// can be another node (WP-1038).
    Plain {
        /// The function, if the front end has resolved the callee.
        resolved: Option<DeclId>,
        /// Where what is left out next starts.
        start: Option<usize>,
    },
}

/// Finalized relaxed digests and sites of a unit (before class/key/digest are
/// attached after collisions and grouping).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelaxedDraft {
    pub relaxed: Digest,
    pub open: Digest,
    pub frame: Digest,
    pub sites: Vec<RelaxedSite>,
}

impl UnitRelax {
    pub(crate) fn new(stream_id: u64, production: bool) -> UnitRelax {
        UnitRelax {
            stream_id,
            production,
            stream_end: None,
            edits: Vec::new(),
            has_stream_site: false,
            list_prime: Vec::new(),
            has_list_site: false,
            sites: Vec::new(),
            set_sels: Vec::new(),
            pending_edits: Vec::new(),
            pending_facts: Vec::new(),
            pending_list_due: false,
            has_pending_site: false,
            callees: HashMap::new(),
        }
    }

    pub(crate) const fn stream_id(&self) -> u64 {
        self.stream_id
    }

    pub(crate) const fn is_production(&self) -> bool {
        self.production
    }

    pub(crate) fn set_stream_end(&mut self, end: usize) {
        self.stream_end = Some(end);
    }

    pub(crate) fn set_list_prime(&mut self, bytes: Vec<u8>, has_site: bool) {
        self.list_prime = bytes;
        self.has_list_site = has_site;
    }

    pub(crate) fn set_pending_facts(
        &mut self,
        facts: Vec<PendingFact>,
        list_due: bool,
        has_site: bool,
    ) {
        self.pending_facts = facts;
        self.pending_list_due = list_due;
        self.has_pending_site |= has_site;
    }

    /// Builds `stream'`, `sel`, `frame(U)` and `relaxed(U)` when at least one
    /// site fired (predicate mode), or captures [`PendingUnitRelax`] when at
    /// least one G-pat candidate joined (production mode); returns `None` when
    /// no site fired (zero hashing/copying overhead).
    pub(crate) fn finish(self, strict_bytes: &[u8]) -> Option<UnitRelaxOut> {
        let stream_end = self.stream_end.unwrap_or(strict_bytes.len());
        assert!(
            stream_end <= strict_bytes.len(),
            "relaxed stream_end out of bounds: stream_end={stream_end} len={}",
            strict_bytes.len()
        );
        if self.production {
            if !self.has_pending_site {
                return None;
            }
            return Some(UnitRelaxOut::Pending(PendingUnitRelax {
                strict_stream: strict_bytes[..stream_end].to_vec(),
                edits: self.pending_edits,
                facts: self.pending_facts,
                list_due: self.pending_list_due,
            }));
        }
        if !self.has_stream_site && !self.has_list_site {
            return None;
        }
        assert!(!self.sites.is_empty(), "relaxed unit marked with a site has no site records");
        let strict = &strict_bytes[..stream_end];
        let mut stream_prime = Vec::with_capacity(strict.len() + self.edits.len());
        let mut cursor = 0usize;
        for edit in &self.edits {
            assert!(
                edit.start >= cursor && edit.end >= edit.start && edit.end <= stream_end,
                "relaxed splice out of order: cursor={cursor} start={} end={} stream_end={stream_end}",
                edit.start,
                edit.end
            );
            stream_prime.extend_from_slice(&strict[cursor..edit.start]);
            match &edit.kind {
                EditKind::Strict => {
                    stream_prime.push(0);
                    stream_prime.extend_from_slice(&strict[edit.start..edit.end]);
                }
                EditKind::Set => {
                    stream_prime.push(1);
                }
                EditKind::String { kind_tag, elem_type_digest, parts } => {
                    stream_prime.push(2);
                    let marked = encode_marked_content(*kind_tag, elem_type_digest, parts);
                    stream_prime.extend_from_slice(&marked);
                }
            }
            cursor = edit.end;
        }
        stream_prime.extend_from_slice(&strict[cursor..stream_end]);

        let sel = encode_sel(&self.set_sels);
        let frame = frame_digest(&stream_prime, &self.list_prime);
        let relaxed = relaxed_digest(&stream_prime, &self.list_prime, &sel);
        Some(UnitRelaxOut::Ready(RelaxedDraft { relaxed, open: relaxed, frame, sites: self.sites }))
    }
}

fn has_namespace_rule(rules: &RuleTable) -> bool {
    rules.rules().iter().any(|r| r.kind == KeyKind::Namespace)
}

impl Walk<'_> {
    fn relax_is_predicate(&self) -> bool {
        self.relax.as_ref().is_some_and(|r| r.config.predicate.is_some())
    }

    fn relax_is_production(&self) -> bool {
        let Some(r) = &self.relax else { return false };
        if r.config.predicate.is_some() {
            return false;
        }
        match r.config.scope {
            Some(scope) => !scope.used_ns_rules.is_empty(),
            None => self.rule_use.is_some() && has_namespace_rule(self.rules),
        }
    }

    /// Arms a [`UnitRelax`] on the current `UnitState` when `Relax` is active
    /// and we are not inside a probe or dropped stream.
    pub(crate) fn relax_begin(&mut self, s: &Stream) {
        if self.probe != 0 || self.dropped != 0 {
            return;
        }
        if self.relax_is_predicate() {
            self.unit.relax = Some(UnitRelax::new(s.id(), false));
        } else if self.relax_is_production() {
            self.unit.relax = Some(UnitRelax::new(s.id(), true));
        } else if self.relax.as_ref().is_some_and(|r| !r.config.edits.is_empty()) {
            // G-str alone (WP-188): synchronous finalization, no set site.
            self.unit.relax = Some(UnitRelax::new(s.id(), false));
        }
    }

    /// Marks the end of the unit stream before `write_unit_list`.
    pub(crate) fn relax_mark_stream_end(&mut self, s: &Stream) {
        if let Some(ur) = &mut self.unit.relax
            && ur.stream_id() == s.id()
        {
            ur.set_stream_end(s.as_bytes().len());
        }
    }

    /// Finishes the current unit's relaxed draft (returns `None` when `Relax`
    /// is off or no site fired). Must be called before `s.finish(UNIT_TAG)`.
    pub(crate) fn relax_finish(&mut self, s: &Stream) -> Option<UnitRelaxOut> {
        let ur = self.unit.relax.take()?;
        if ur.stream_id() != s.id() {
            return None;
        }
        ur.finish(s.as_bytes())
    }

    /// True when a candidate written to `s` counts for the current unit's
    /// `stream'` (154 §6.6 step 10 seat conditions 1 and 2: full walk, the
    /// unit's own stream, no key, no type digest, no profile frame, not
    /// numbering, not dropped, not detached, not probe).
    pub(crate) fn relax_in_unit_stream(&self, s: &Stream) -> bool {
        self.relax.is_some()
            && self.probe == 0
            && self.in_own_stream()
            && self.unit.relax.as_ref().is_some_and(|ur| ur.stream_id() == s.id())
    }

    /// Evaluates one set candidate in production G-pat mode (strictly read-only
    /// on AST/tables; `sel`, `scoped`, and `hider` are finalized after the
    /// strict walk).
    pub(crate) fn eval_production_set_join(
        &mut self,
        kind: CandidateKind,
        expr: ExprId,
        decls: &[DeclId],
        s6_excluded: bool,
    ) -> SetJoin {
        let Some(state) = &mut self.relax else {
            return SetJoin::NotAdmitted;
        };
        if !state.has_set_tables() {
            return SetJoin::NotAdmitted;
        }
        if s6_excluded {
            state.sites_not_admitted += 1;
            return SetJoin::NotAdmitted;
        }
        let callee = kind == CandidateKind::UnresolvedLookup && self.is_relax_callee(expr);
        let Some(state) = &mut self.relax else {
            return SetJoin::NotAdmitted;
        };
        let join = crate::gpat::join_set_entries(self.ast, kind, expr, decls, callee);
        if matches!(join, SetJoin::NotAdmitted) {
            state.sites_not_admitted += 1;
        }
        join
    }

    /// Evaluates one candidate against the recording-table fail-closed guards
    /// and the site predicate (test-predicate mode). Returns
    /// `Some(SiteDecision::Set/String)` ONLY when tables are present and the
    /// predicate admits a matching kind.
    fn eval_candidate(
        &mut self,
        kind: CandidateKind,
        expr: ExprId,
        decayed: bool,
        strict_payload: &[u8],
        encoded_refs: &[Vec<u8>],
    ) -> SiteDecision {
        let Some(state) = &mut self.relax else {
            return SiteDecision::NotSite;
        };
        // Fail closed on absent recording tables (m4-trusted-base-gaps.md §1.1 S7;
        // WP-187 deliverable 4).
        if kind.is_set() && !state.has_set_tables() {
            return SiteDecision::NotSite;
        }
        if kind.is_string() && !state.config.tables.has_string_tables() {
            state.no_tables += 1;
            if let Some(m) = state.config.tables.missing_for_strings() {
                state.no_tables_by_cause[m.index()] += 1;
                state.missing.insert(m);
            }
            return SiteDecision::NotSite;
        }
        let pred = state.config.predicate;
        let pp_record = state.config.tables.pp_record;
        let side = state.config.side;
        let edits = state.config.edits;
        let decision = if let Some(pred) = pred {
            let cand = Candidate {
                kind,
                expr,
                decayed,
                strict_payload,
                encoded_refs,
                ast: self.ast,
                sm: self.sm,
                pp_record,
            };
            pred(&cand)
        } else if kind.is_string() && !edits.is_empty() {
            let Some(pp) = pp_record else {
                return SiteDecision::NotSite;
            };
            let elem_ty = self.string_elem_type_digest(expr);
            let Some(state) = &mut self.relax else { return SiteDecision::NotSite };
            crate::relax_str::eval_string_site(
                self.ast,
                self.sm,
                pp,
                self.subject_path,
                expr,
                || {
                    if decayed {
                        Some(SiteKind::String)
                    } else if self.by_value == 0 {
                        state.holders.deferred(self.ast, self.sm, pp, expr)
                    } else {
                        None
                    }
                },
                elem_ty,
                side,
                edits,
            )
        } else {
            SiteDecision::NotSite
        };
        let Some(state) = &mut self.relax else {
            return SiteDecision::NotSite;
        };
        match decision {
            SiteDecision::NotSite => SiteDecision::NotSite,
            SiteDecision::Set(data) if kind.is_set() => {
                // WP-187 N-a: `elem_meta` must align 1-to-1 with the walk's
                // `write_refs_sorted` encoding; otherwise fail closed.
                if data.elem_meta.len() != encoded_refs.len() {
                    state.sites_not_admitted += 1;
                    return SiteDecision::NotAdmitted;
                }
                state.sites_sets += 1;
                SiteDecision::Set(data)
            }
            SiteDecision::String(data) if kind.is_string() && data.kind != SiteKind::Set => {
                state.sites_strings += 1;
                SiteDecision::String(data)
            }
            // Rejected or mismatched site kind for candidate kind: fail closed as not admitted.
            SiteDecision::NotAdmitted | SiteDecision::Set(_) | SiteDecision::String(_) => {
                state.sites_not_admitted += 1;
                SiteDecision::NotAdmitted
            }
        }
    }

    /// Zips `encoded_refs` from `write_refs_sorted_encoded` with `elem_meta`
    /// into sorted `SetElem` records (`WP-187` N-a).
    fn build_set_elems(encoded_refs: &[Vec<u8>], elem_meta: &[SetElemMeta]) -> Vec<SetElem> {
        debug_assert_eq!(encoded_refs.len(), elem_meta.len());
        encoded_refs
            .iter()
            .zip(elem_meta)
            .map(|(ref_bytes, meta)| SetElem {
                ref_bytes: ref_bytes.clone(),
                key: meta.key,
                scoped: meta.scoped,
            })
            .collect()
    }

    /// Records a set candidate (`UnresolvedLookupExpr.b` or `oper_lookups`)
    /// whose strict payload occupies `s.as_bytes()[start..end]`.
    #[allow(
        clippy::too_many_arguments,
        reason = "the candidate, its declarations and their encoding"
    )]
    pub(crate) fn relax_set_candidate(
        &mut self,
        s: &Stream,
        kind: CandidateKind,
        expr: ExprId,
        decls: &[DeclId],
        start: usize,
        end: usize,
        encoded_refs: &[Vec<u8>],
    ) {
        if !self.relax_in_unit_stream(s) {
            return;
        }
        if self.unit.relax.as_ref().is_some_and(UnitRelax::is_production) {
            let s6 = self.is_s6_excluded();
            let path = self.is_relax_callee(expr).then(|| {
                crate::gpat::callee_form(self.ast, expr) == Some(crate::gpat::CalleeForm::Path)
            });
            let callee = path.map(|path| (expr, path));
            let join = self.eval_production_set_join(kind, expr, decls, s6);
            let Some(ur) = &mut self.unit.relax else { return };
            if let Some(Callee::Plain { start: from, .. }) = ur.callees.get_mut(&expr) {
                *from = Some(end);
            }
            match join {
                SetJoin::NotSite | SetJoin::NotAdmitted => {
                    ur.pending_edits.push(PendingEdit::Strict { start, end });
                }
                join @ SetJoin::Pattern { .. } => {
                    ur.has_pending_site = true;
                    ur.pending_edits.push(PendingEdit::Candidate {
                        start,
                        end,
                        decls: decls.to_vec(),
                        join,
                        callee,
                    });
                }
            }
            return;
        }
        let strict_payload = &s.as_bytes()[start..end];
        let decision = self.eval_candidate(kind, expr, false, strict_payload, encoded_refs);
        match decision {
            SiteDecision::Set(data) => {
                let payload = payload_digest(strict_payload);
                let elems = Self::build_set_elems(encoded_refs, &data.elem_meta);
                let Some(ur) = &mut self.unit.relax else { return };
                ur.has_stream_site = true;
                ur.edits.push(StreamEdit { start, end, kind: EditKind::Set });
                ur.sites.push(RelaxedSite {
                    kind: SiteKind::Set,
                    payload,
                    keep: data.keep,
                    rows: data.rows,
                    hider: data.hider,
                    clear: data.clear,
                    hider_refs: data.hider_refs,
                    elems,
                    main: false,
                    marks: Vec::new(),
                    spaces: Vec::new(),
                    text: None,
                    gap: None,
                    call: None,
                });
                ur.set_sels.push(data.sel_rows);
            }
            SiteDecision::NotSite | SiteDecision::NotAdmitted | SiteDecision::String(_) => {
                let Some(ur) = &mut self.unit.relax else { return };
                ur.edits.push(StreamEdit { start, end, kind: EditKind::Strict });
            }
        }
    }

    /// Whether `e` is the callee of a call that the unit's own stream has.
    fn is_relax_callee(&self, e: ExprId) -> bool {
        self.unit.relax.as_ref().is_some_and(|ur| ur.callees.contains_key(&e))
    }

    /// Records that the flags of a call whose callee is `callee` are at the end
    /// of `s`, from `start` on. `mark`: [`PendingEdit::CallForm`].
    pub(crate) fn relax_call(&mut self, s: &Stream, callee: ExprId, start: usize, mark: u8) {
        if !self.relax_in_unit_stream(s) {
            return;
        }
        let ast = self.ast;
        let resolved = (ast.exprs.get(callee).kind() == ExprKind::DeclRefExpr)
            .then(|| DeclId::try_new(ast.exprs.get(callee).a()).map(|d| ast.strip_shadow(d)))
            .flatten();
        // A resolved callee is no candidate that `join_set_entries` sees.
        if resolved.is_some()
            && (self.is_s6_excluded()
                || self.relax.as_ref().is_none_or(|r| !r.config.tables.has_set_tables()))
        {
            return;
        }
        let Some(ur) = self.unit.relax.as_mut().filter(|ur| ur.is_production()) else { return };
        let plain = !ast.templates.expr_targs.contains(callee);
        let what = if plain { Callee::Plain { resolved, start: None } } else { Callee::TemplateId };
        ur.callees.insert(callee, what);
        let end = s.as_bytes().len();
        ur.pending_edits.push(PendingEdit::CallForm { start, end, callee, mark });
    }

    /// Called where the rows of `e` start. Whether it is a callee that is a plain
    /// name, for which [`Walk::relax_callee_end`] is called where they end.
    pub(crate) fn relax_callee_start(&mut self, s: &Stream, e: ExprId) -> bool {
        if !self.is_relax_callee(e) || !self.relax_in_unit_stream(s) {
            return false;
        }
        match self.unit.relax.as_mut().and_then(|ur| ur.callees.get_mut(&e)) {
            Some(Callee::Plain { start, .. }) => {
                *start = Some(s.as_bytes().len());
                true
            }
            _ => false,
        }
    }

    /// [`Walk::relax_callee_start`]
    pub(crate) fn relax_callee_end(&mut self, s: &Stream, e: ExprId) {
        let end = s.as_bytes().len();
        let Some(ur) = &mut self.unit.relax else { return };
        let Some(Callee::Plain { resolved, start: Some(start) }) = ur.callees.get(&e).copied()
        else {
            return;
        };
        ur.has_pending_site |= resolved.is_some();
        let mark = crate::expr_core::FORM_LEFT_OUT;
        ur.pending_edits.push(if let Some(function) = resolved {
            PendingEdit::Resolved { start, end, callee: e, function }
        } else {
            PendingEdit::CallForm { start, end, callee: e, mark }
        });
    }

    /// As [`Walk::relax_call`], for a part of the expression `e` itself, if it is
    /// such a callee. Of a plain name everything is left out before its name, which
    /// follows `is_open`, and after its set.
    pub(crate) fn relax_callee_part(&mut self, s: &Stream, e: ExprId, start: usize, mark: u8) {
        if !self.is_relax_callee(e) || !self.relax_in_unit_stream(s) {
            return;
        }
        let end = s.as_bytes().len();
        let Some(ur) = &mut self.unit.relax else { return };
        let start = match ur.callees.get_mut(&e) {
            Some(Callee::Plain { start: from, .. }) => match from.take() {
                Some(from) => from,
                None => return,
            },
            _ => start,
        };
        ur.pending_edits.push(PendingEdit::CallForm { start, end, callee: e, mark });
    }

    /// Records the operator list `decls` of the dependent range-for `st`, whose
    /// strict payload is at the end of `s`, from `start` on (WP-876). It is a
    /// site under a namespace rule only; a test predicate is not asked.
    pub(crate) fn relax_stmt_candidate(
        &mut self,
        s: &Stream,
        st: StmtId,
        decls: Vec<DeclId>,
        start: usize,
    ) {
        if !self.relax_in_unit_stream(s) {
            return;
        }
        let end = s.as_bytes().len();
        let excluded = self.is_s6_excluded();
        let (Some(state), Some(ur)) = (&mut self.relax, &mut self.unit.relax) else { return };
        if !ur.is_production() {
            ur.edits.push(StreamEdit { start, end, kind: EditKind::Strict });
            return;
        }
        let tables = state.has_set_tables();
        if tables && excluded {
            state.stmt_not_admitted[StmtRefusal::Excluded as usize] += 1;
        }
        ur.pending_edits.push(if tables && !excluded {
            ur.has_pending_site = true;
            PendingEdit::Statement { start, end, decls, st }
        } else {
            PendingEdit::Strict { start, end }
        });
    }

    /// Records the member list `s.as_bytes()[start..]` of a class: the written
    /// keys `encoded`, ascending, and those of its assertions, one for each
    /// declaration, ascending (WP-877).
    pub(crate) fn relax_members(
        &mut self,
        s: &Stream,
        start: usize,
        encoded: Vec<Vec<u8>>,
        asserted: &[Vec<u8>],
    ) {
        if !self.relax_in_unit_stream(s) {
            return;
        }
        let Some(ur) = self.unit.relax.as_mut().filter(|ur| ur.is_production()) else { return };
        let listed = |key: Vec<u8>| {
            let assertions =
                asserted.partition_point(|a| *a <= key) - asserted.partition_point(|a| *a < key);
            Listed { key, assertions }
        };
        let members = encoded.into_iter().map(listed).collect();
        ur.has_pending_site |= !asserted.is_empty();
        ur.pending_edits.push(PendingEdit::Members { start, end: s.as_bytes().len(), members });
    }

    /// Records a `StringLiteral` candidate whose strict payload (type, kind,
    /// string) occupies `s.as_bytes()[start..end]`.
    pub(crate) fn relax_string_candidate(
        &mut self,
        s: &Stream,
        expr: ExprId,
        decayed: bool,
        start: usize,
        end: usize,
    ) {
        if !self.relax_in_unit_stream(s) {
            return;
        }
        let strict_payload = &s.as_bytes()[start..end];
        let can_decay = decayed && self.by_value == 0;
        let text = StringLitId::try_new(self.ast.exprs.get(expr).a())
            .map(|id| text_digest(self.ast.strings.get(id).1));
        // A string candidate is evaluated only by a test predicate or with
        // markable edits (G-str, WP-188); G-pat alone leaves it strict.
        let strings_on = self
            .relax
            .as_ref()
            .is_some_and(|r| r.config.predicate.is_some() || !r.config.edits.is_empty());
        let decision = if strings_on {
            self.eval_candidate(CandidateKind::StringLiteral, expr, can_decay, strict_payload, &[])
        } else {
            SiteDecision::NotSite
        };
        if self.unit.relax.as_ref().is_some_and(UnitRelax::is_production) {
            // Deferred G-pat mode: a G-str site (WP-188) is final now, and is
            // spliced in order with the pending set sites.
            let Some(ur) = &mut self.unit.relax else { return };
            match decision {
                SiteDecision::String(data) => {
                    ur.has_pending_site = true;
                    ur.pending_edits.push(PendingEdit::String {
                        start,
                        end,
                        kind_tag: data.kind_tag,
                        elem_type_digest: data.elem_type_digest,
                        parts: data.parts,
                        site: Box::new(RelaxedSite {
                            kind: data.kind,
                            payload: payload_digest(strict_payload),
                            keep: false,
                            rows: 0,
                            hider: false,
                            clear: false,
                            hider_refs: Vec::new(),
                            elems: Vec::new(),
                            main: false,
                            marks: data.marks,
                            spaces: data.spaces,
                            text,
                            gap: data.gap,
                            call: None,
                        }),
                    });
                }
                SiteDecision::NotSite | SiteDecision::NotAdmitted | SiteDecision::Set(_) => {
                    ur.pending_edits.push(PendingEdit::Strict { start, end });
                }
            }
            return;
        }
        match decision {
            SiteDecision::String(data) => {
                let payload = payload_digest(strict_payload);
                let Some(ur) = &mut self.unit.relax else { return };
                ur.has_stream_site = true;
                ur.edits.push(StreamEdit {
                    start,
                    end,
                    kind: EditKind::String {
                        kind_tag: data.kind_tag,
                        elem_type_digest: data.elem_type_digest,
                        parts: data.parts,
                    },
                });
                ur.sites.push(RelaxedSite {
                    kind: data.kind,
                    payload,
                    keep: false,
                    rows: 0,
                    hider: false,
                    clear: false,
                    hider_refs: Vec::new(),
                    elems: Vec::new(),
                    main: false,
                    marks: data.marks,
                    spaces: data.spaces,
                    text,
                    gap: data.gap,
                    call: None,
                });
            }
            SiteDecision::NotSite | SiteDecision::NotAdmitted | SiteDecision::Set(_) => {
                let Some(ur) = &mut self.unit.relax else { return };
                ur.edits.push(StreamEdit { start, end, kind: EditKind::Strict });
            }
        }
    }

    /// Evaluates a `Fact::Found` or `Fact::Oper` candidate in `write_unit_list`
    /// (predicate mode). Returns `true` if it became a set site (byte `1`,
    /// nothing follows; site and `sel` appended to `UnitRelax`), `false` if not
    /// a site (byte `0`, strict payload follows).
    pub(crate) fn relax_fact_candidate(
        &mut self,
        s: &Stream,
        kind: CandidateKind,
        expr: ExprId,
        strict_payload: &[u8],
        encoded_refs: &[Vec<u8>],
    ) -> bool {
        if self.unit.relax.as_ref().is_none_or(|ur| ur.stream_id() != s.id()) {
            return false;
        }
        let decision = self.eval_candidate(kind, expr, false, strict_payload, encoded_refs);
        match decision {
            SiteDecision::Set(data) => {
                let payload = payload_digest(strict_payload);
                let elems = Self::build_set_elems(encoded_refs, &data.elem_meta);
                let Some(ur) = &mut self.unit.relax else { return false };
                ur.sites.push(RelaxedSite {
                    kind: SiteKind::Set,
                    payload,
                    keep: data.keep,
                    rows: data.rows,
                    hider: data.hider,
                    clear: data.clear,
                    hider_refs: data.hider_refs,
                    elems,
                    main: false,
                    marks: Vec::new(),
                    spaces: Vec::new(),
                    text: None,
                    gap: None,
                    call: None,
                });
                ur.set_sels.push(data.sel_rows);
                true
            }
            SiteDecision::NotSite | SiteDecision::NotAdmitted | SiteDecision::String(_) => false,
        }
    }
}

/// Finalizes all relaxed units at the end of `walk::run_relaxed`, AFTER all
/// strict outputs (`digests`, `counters`, `causes`, `names`, `rule_use`,
/// `made`, `fixed`, `existing_use`, `owned_lists`) are frozen.
#[allow(
    clippy::too_many_lines,
    reason = "post-walk relaxed unit collection keeps strict-invariance isolation and counter emission in one sequential pass"
)]
pub(crate) fn collect_relaxed(
    w: &mut Walk<'_>,
    written: &[Written],
    digests: &slip_model::digests::Digests,
    rule_use: &[slip_model::agreement::Use],
    rule_use_enabled: bool,
    counters: &mut Vec<slip_model::Counter>,
) -> (Vec<RelaxedUnit>, Vec<RelaxMissing>, Option<RelaxScope>) {
    let Some(cfg) = w.relax.as_ref().map(|r| r.config) else {
        return (Vec::new(), Vec::new(), None);
    };

    // Save walk counters/state for belt-and-suspenders hygiene while collecting
    // moved keys and finalizing pending sites (all strict outputs are already
    // frozen).
    let saved_unit = w.take_unit();
    let saved_bytes = w.bytes;
    let saved_op_refs = w.op_refs;
    let saved_names = w.names_off();

    // Determine `RuleScope` and optional `RelaxScope` to pass from step 1 to step 4.
    let (rule_scope, relax_scope) = if cfg.predicate.is_some() {
        (None, None)
    } else if let Some(carry) = cfg.scope {
        (Some(RuleScope::from_pre(w.ast, carry)), None)
    } else if rule_use_enabled && has_namespace_rule(w.rules) {
        let all_rules = w.rules.rules();
        let used_ns_rules: Vec<Rule> = rule_use
            .iter()
            .filter(|u| u.via > 0 || u.direct > 0 || u.kept_via > 0)
            .filter_map(|u| usize::try_from(u.rule).ok().and_then(|i| all_rules.get(i)))
            .filter(|r| r.kind == KeyKind::Namespace)
            .cloned()
            .collect();
        let (rs, carry) = RuleScope::from_post(w, used_ns_rules);
        (Some(rs), Some(carry))
    } else {
        (None, None)
    };

    // Select determinate units with a relaxed record in groups with detail.
    let candidates: Vec<usize> = written
        .iter()
        .enumerate()
        .filter_map(|(i, u)| {
            (u.cause().is_none()
                && u.relaxed().is_some()
                && digests
                    .groups
                    .binary_search_by(|g| (g.class, g.file.as_slice()).cmp(&(u.class, &u.file)))
                    .ok()
                    .is_some_and(|gi| digests.groups[gi].units.is_some()))
            .then_some(i)
        })
        .collect();

    let has_pending =
        candidates.iter().any(|&i| matches!(written[i].relaxed(), Some(UnitRelaxOut::Pending(_))));
    let specs_by_entry: Option<HashMap<WrittenRefId, Vec<SpecRefId>>> =
        if has_pending && rule_scope.as_ref().is_some_and(RuleScope::has_used_ns_rule) {
            Some(w.ast.written_refs.specs_by_entry())
        } else {
            None
        };

    // The relaxed digests of each assertion, which the list of its class takes.
    let mut asserted: HashMap<Digest, Asserted> = HashMap::new();
    let lists = |&i: &usize| {
        matches!(written[i].relaxed(), Some(UnitRelaxOut::Pending(p))
            if p.edits.iter().any(|e| matches!(e, PendingEdit::Members { .. })))
    };
    let (classes, others): (Vec<usize>, Vec<usize>) = candidates.into_iter().partition(lists);
    let mut finalized: Vec<(usize, RelaxedDraft)> = Vec::new();
    for i in others.into_iter().chain(classes) {
        match written[i].relaxed() {
            Some(UnitRelaxOut::Ready(draft)) => {
                finalized.push((i, draft.clone()));
            }
            Some(UnitRelaxOut::Pending(pending)) => {
                let scope = match (&rule_scope, &specs_by_entry) {
                    (Some(rs), Some(specs)) if rs.has_used_ns_rule() => Some((rs, specs)),
                    _ => None,
                };
                if let Some(draft) = finalize_pending_unit(w, pending, scope, &asserted) {
                    if written[i].kind == KeyKind::StaticAssert {
                        let RelaxedDraft { relaxed, open, .. } = draft;
                        asserted.insert(written[i].key, Asserted { relaxed, open });
                    }
                    finalized.push((i, draft));
                }
            }
            None => {}
        }
    }

    w.names_end(saved_names);
    w.op_refs = saved_op_refs;
    w.bytes = saved_bytes;
    w.unit = saved_unit;

    let shown: Vec<(Digest, String)> = if finalized.is_empty() {
        Vec::new()
    } else {
        let owned: Vec<Written> = finalized.iter().map(|&(i, _)| written[i].clone()).collect();
        crate::names::names(w, &owned)
    };

    let mut units: Vec<RelaxedUnit> = finalized
        .into_iter()
        .map(|(i, draft)| {
            let u = &written[i];
            let name = shown
                .binary_search_by(|(k, _)| k.cmp(&u.key))
                .map_or_else(|_| String::new(), |at| shown[at].1.clone());
            RelaxedUnit {
                class: u.class,
                key: u.key,
                digest: u.digest,
                relaxed: draft.relaxed,
                open: draft.open,
                frame: draft.frame,
                sites: draft.sites,
                entity: u.code_of(),
                name,
            }
        })
        .collect();
    units.sort_by_key(|u| (u.class, u.key, u.digest));

    let missing = if let Some(state) = &w.relax {
        state.counters(counters);
        counters.sort_by(|a, b| a.name.cmp(&b.name));
        state.missing.iter().copied().collect()
    } else {
        Vec::new()
    };

    (units, missing, relax_scope)
}

#[allow(
    clippy::too_many_lines,
    reason = "single sequential splice of stream', list', and sel preserving exact site order"
)]
fn finalize_pending_unit(
    w: &mut Walk<'_>,
    pending: &PendingUnitRelax,
    scope: Option<(&RuleScope, &HashMap<WrittenRefId, Vec<SpecRefId>>)>,
    asserted: &HashMap<Digest, Asserted>,
) -> Option<RelaxedDraft> {
    let strict = &pending.strict_stream;
    let mut stream_prime = Vec::with_capacity(strict.len() + pending.edits.len());
    let mut cursor = 0usize;
    let mut sites: Vec<RelaxedSite> = Vec::new();
    let mut set_sels: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut has_stream_site = false;
    // The flags of a call stand before the set of its callee.
    let callees = callee_sites(w, pending, scope);
    // The places in `set_sels` of the callees that are a plain name.
    let mut plain = Vec::new();
    // Where `stream'` has the relaxed digest of an assertion, with its `open`.
    let mut opens: Vec<(usize, Digest)> = Vec::new();
    let is_plain = |e: ExprId, ast: &Ast| !ast.templates.expr_targs.contains(e);

    for edit in &pending.edits {
        match edit {
            PendingEdit::CallForm { start, end, callee, mark } => {
                assert!(
                    *start >= cursor && *end >= *start && *end <= strict.len(),
                    "relaxed splice out of order"
                );
                stream_prime.extend_from_slice(&strict[cursor..*start]);
                if callees.contains_key(callee) {
                    stream_prime.push(*mark);
                } else {
                    stream_prime.extend_from_slice(&strict[*start..*end]);
                }
                cursor = *end;
            }
            PendingEdit::Strict { start, end } => {
                assert!(
                    *start >= cursor && *end >= *start && *end <= strict.len(),
                    "relaxed splice out of order"
                );
                stream_prime.extend_from_slice(&strict[cursor..*start]);
                stream_prime.push(0);
                stream_prime.extend_from_slice(&strict[*start..*end]);
                cursor = *end;
            }
            PendingEdit::Candidate { start, end, decls, join, callee } => {
                assert!(
                    *start >= cursor && *end >= *start && *end <= strict.len(),
                    "relaxed splice out of order"
                );
                stream_prime.extend_from_slice(&strict[cursor..*start]);
                let payload_bytes = &strict[*start..*end];
                let Some((rule_scope, specs_by_entry)) = scope else {
                    // No used namespace rule: G-pat is off, the set stays strict.
                    stream_prime.push(0);
                    stream_prime.extend_from_slice(payload_bytes);
                    cursor = *end;
                    continue;
                };
                let site = match callee {
                    Some((callee, _)) => callees.get(callee).cloned(),
                    None => {
                        finalize_set_site(w, payload_bytes, decls, join, rule_scope, specs_by_entry)
                    }
                };
                if let Some((site, sel_rows)) = site {
                    if let Some(st) = &mut w.relax {
                        st.sites_sets += 1;
                    }
                    stream_prime.push(1);
                    if callee.is_some_and(|(callee, _)| is_plain(callee, w.ast)) {
                        plain.push(set_sels.len());
                    }
                    sites.push(site);
                    set_sels.push(sel_rows);
                    has_stream_site = true;
                } else {
                    if let Some(st) = &mut w.relax {
                        st.sites_not_admitted += 1;
                    }
                    stream_prime.push(0);
                    stream_prime.extend_from_slice(payload_bytes);
                }
                cursor = *end;
            }
            PendingEdit::Resolved { start, end, callee, function } => {
                assert!(
                    *start >= cursor && *end >= *start && *end <= strict.len(),
                    "relaxed splice out of order"
                );
                stream_prime.extend_from_slice(&strict[cursor..*start]);
                if let Some((site, sel_rows)) = callees.get(callee).cloned() {
                    if let Some(st) = &mut w.relax {
                        st.sites_sets += 1;
                    }
                    let mut name = Stream::new();
                    w.write_name(&mut name, *function);
                    // What stays of a bare callee: the name and the mark of its set.
                    stream_prime.push(crate::expr_core::FORM_LEFT_OUT);
                    stream_prime.extend_from_slice(name.as_bytes());
                    stream_prime.extend_from_slice(&[1, crate::expr_core::FORM_LEFT_OUT]);
                    plain.push(set_sels.len());
                    sites.push(site);
                    set_sels.push(sel_rows);
                    has_stream_site = true;
                } else {
                    stream_prime.extend_from_slice(&strict[*start..*end]);
                }
                cursor = *end;
            }
            PendingEdit::Statement { start, end, decls, st } => {
                assert!(
                    *start >= cursor && *end >= *start && *end <= strict.len(),
                    "relaxed splice out of order"
                );
                stream_prime.extend_from_slice(&strict[cursor..*start]);
                let payload = &strict[*start..*end];
                // As for an expression: without a used namespace rule the list
                // stays strict and is not counted.
                let site = scope.map(|_| finalize_stmt_site(w, payload, decls, *st));
                if let (Some(state), Some(site)) = (&mut w.relax, &site) {
                    match site {
                        Ok(_) => state.sites_statements += 1,
                        Err(why) => state.stmt_not_admitted[*why as usize] += 1,
                    }
                }
                if let Some(Ok((site, sel_rows))) = site {
                    stream_prime.push(4);
                    sites.push(site);
                    set_sels.push(sel_rows);
                    has_stream_site = true;
                } else {
                    stream_prime.push(0);
                    stream_prime.extend_from_slice(payload);
                }
                cursor = *end;
            }
            PendingEdit::Members { start, end, members } => {
                assert!(
                    *start >= cursor && *end >= *start && *end <= strict.len(),
                    "relaxed splice out of order"
                );
                stream_prime.extend_from_slice(&strict[cursor..*start]);
                if let Some((list, keys, open)) = member_sites(members, asserted) {
                    stream_prime.push(3);
                    stream_prime.extend_from_slice(&list);
                    // The digests are the end of the list.
                    let first = stream_prime.len() - open.len() * size_of::<Digest>();
                    let places = (first..).step_by(size_of::<Digest>());
                    opens.extend(places.zip(open));
                    sites.extend(keys.into_iter().map(RelaxedSite::member));
                    has_stream_site = true;
                } else {
                    stream_prime.push(0);
                    stream_prime.extend_from_slice(&strict[*start..*end]);
                }
                cursor = *end;
            }
            PendingEdit::String { start, end, kind_tag, elem_type_digest, parts, site } => {
                assert!(
                    *start >= cursor && *end >= *start && *end <= strict.len(),
                    "relaxed splice out of order"
                );
                stream_prime.extend_from_slice(&strict[cursor..*start]);
                stream_prime.push(2);
                stream_prime.extend_from_slice(&encode_marked_content(
                    *kind_tag,
                    elem_type_digest,
                    parts,
                ));
                sites.push((**site).clone());
                has_stream_site = true;
                cursor = *end;
            }
        }
    }
    stream_prime.extend_from_slice(&strict[cursor..]);

    let mut fact_sites: Vec<bool> = Vec::with_capacity(pending.facts.len());
    let mut has_list_site = false;
    for fact in &pending.facts {
        match fact {
            PendingFact::Raw(_) => fact_sites.push(false),
            PendingFact::Set { decls, strict_bytes, join, .. } => {
                let Some((rule_scope, specs_by_entry)) = scope else {
                    fact_sites.push(false);
                    continue;
                };
                if join.is_admitted()
                    && let Some((site, sel_rows)) =
                        finalize_set_site(w, strict_bytes, decls, join, rule_scope, specs_by_entry)
                {
                    if let Some(st) = &mut w.relax {
                        st.sites_sets += 1;
                    }
                    sites.push(site);
                    set_sels.push(sel_rows);
                    has_list_site = true;
                    fact_sites.push(true);
                } else {
                    if join.is_admitted()
                        && let Some(st) = &mut w.relax
                    {
                        st.sites_not_admitted += 1;
                    }
                    fact_sites.push(false);
                }
            }
        }
    }

    if !has_stream_site && !has_list_site {
        return None;
    }

    let list_prime = if pending.list_due || has_list_site {
        let mut lp = Encoder::new();
        lp.count(pending.facts.len());
        for (fact, is_site) in pending.facts.iter().zip(fact_sites) {
            match fact {
                PendingFact::Raw(bytes) => {
                    for &b in bytes {
                        lp.u8(b);
                    }
                }
                PendingFact::Set { tag, strict_bytes, .. } => {
                    lp.uv(*tag);
                    if is_site {
                        lp.u8(1);
                    } else {
                        lp.u8(0);
                        for &b in strict_bytes {
                            lp.u8(b);
                        }
                    }
                }
            }
        }
        lp.into_bytes()
    } else {
        Vec::new()
    };

    let sel = encode_sel(&set_sels);
    let frame = frame_with_forms(frame_digest(&stream_prime, &list_prime), &sites);
    let relaxed = relaxed_digest(&stream_prime, &list_prime, &sel);
    let open = if plain.is_empty() && opens.is_empty() {
        relaxed
    } else {
        for at in plain {
            set_sels[at].clear();
        }
        for (at, open) in opens {
            stream_prime[at..at + size_of::<Digest>()].copy_from_slice(open.as_bytes());
        }
        relaxed_digest(&stream_prime, &list_prime, &encode_sel(&set_sels))
    };
    Some(RelaxedDraft { relaxed, open, frame, sites })
}

/// The sites of the callees of `pending` with their selection rows, each with
/// the form of its callee (WP-973). Empty without `scope`: G-pat is off.
fn callee_sites(
    w: &mut Walk<'_>,
    pending: &PendingUnitRelax,
    scope: Option<(&RuleScope, &HashMap<WrittenRefId, Vec<SpecRefId>>)>,
) -> HashMap<ExprId, (RelaxedSite, Vec<Vec<u8>>)> {
    let mut out = HashMap::new();
    let Some((rule_scope, specs_by_entry)) = scope else { return out };
    let mut parts: HashMap<ExprId, Vec<&[u8]>> = HashMap::new();
    for edit in &pending.edits {
        if let PendingEdit::CallForm { start, end, callee, .. }
        | PendingEdit::Resolved { start, end, callee, .. } = edit
        {
            parts.entry(*callee).or_default().push(&pending.strict_stream[*start..*end]);
        }
    }
    for edit in &pending.edits {
        let (e, path, sole, site) = match edit {
            PendingEdit::Candidate { start, end, decls, join, callee: Some((e, path)) } => {
                let payload = &pending.strict_stream[*start..*end];
                let sole = matches!(join, SetJoin::Pattern { entries, .. }
                    if crate::gpat::selects_the_only_function(w.ast, decls, entries, specs_by_entry));
                let site = finalize_set_site(w, payload, decls, join, rule_scope, specs_by_entry);
                (*e, *path, sole, site)
            }
            PendingEdit::Resolved { callee, function, .. } => {
                (*callee, true, true, resolved_site(w, *function).map(|s| (s, Vec::new())))
            }
            _ => continue,
        };
        let Some((mut site, sel_rows)) = site else { continue };
        let spelling = spelling_digest(parts.get(&e).into_iter().flatten().copied());
        let rows = picks_digest(&encode_sel(std::slice::from_ref(&sel_rows)));
        site.call = Some(CallForm { path, spelling, picks: CallPicks { rows, sole } });
        out.insert(e, (site, sel_rows));
    }
    out
}

/// The site of a callee that the front end resolved to `function`: the set that its
/// bare name finds at the definition. No element has a class by which another set
/// could pass.
fn resolved_site(w: &mut Walk<'_>, function: DeclId) -> Option<RelaxedSite> {
    let mut set = Stream::new();
    w.write_refs_sorted(&mut set, &[function]);
    let payload = payload_digest(set.as_bytes());
    let elems = set_elems(w, &[function], payload, |_, _, _| SCOPED_UNRELATED)?;
    Some(RelaxedSite { kind: SiteKind::Set, elems, ..RelaxedSite::member(payload) })
}

/// What the list of a class has of an assertion: [`RelaxedUnit::open`] and
/// [`RelaxedUnit::relaxed`] of its unit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Asserted {
    open: Digest,
    relaxed: Digest,
}

/// The member list of a class with its assertions as sites (`spec/digest.md`
/// §8.1, WP-877): the keys of the other members, then the relaxed digests of
/// the assertions, ascending; and the keys of these assertions in that order.
/// An assertion without a relaxed digest stays among the keys, and so do two
/// of one relaxed digest: which of them is which in the other image cannot be
/// said. `None` without a site.
///
/// The order is by [`Asserted::open`] first, which is one in both images where a
/// callee has a path in one alone (WP-1038). These are the last part of the answer.
#[allow(clippy::type_complexity, reason = "the list, and two digests of each site")]
fn member_sites(
    members: &[Listed],
    asserted: &HashMap<Digest, Asserted>,
) -> Option<(Vec<u8>, Vec<Digest>, Vec<Digest>)> {
    // The relaxed digests, the key, how many have it.
    let mut found: Vec<(Asserted, Digest, usize)> = members
        .iter()
        .filter(|m| m.assertions > 0)
        .filter_map(|m| {
            let key = Digest(m.key.as_slice().try_into().ok()?);
            Some((*asserted.get(&key)?, key, m.assertions))
        })
        .collect();
    found.sort_unstable();
    let sites: Vec<(Asserted, Digest)> = found
        .chunk_by(|a, b| a.0 == b.0)
        .filter_map(|alike| match alike {
            [(of, key, 1)] => Some((*of, *key)),
            _ => None,
        })
        .collect();
    if sites.is_empty() {
        return None;
    }
    let mut list = Encoder::new();
    list.count(members.len() - sites.len());
    for m in members.iter().filter(|m| sites.iter().all(|(_, key)| key.0 != *m.key)) {
        for &b in &m.key {
            list.u8(b);
        }
    }
    list.count(sites.len());
    for (of, _) in &sites {
        list.digest(&of.relaxed);
    }
    let (of, keys): (Vec<_>, Vec<_>) = sites.into_iter().unzip();
    Some((list.into_bytes(), keys, of.into_iter().map(|of| of.open).collect()))
}

#[allow(clippy::too_many_lines, reason = "one site: its joined elements, classes and flags")]
fn finalize_set_site(
    w: &mut Walk<'_>,
    strict_payload: &[u8],
    decls: &[DeclId],
    join: &SetJoin,
    rule_scope: &RuleScope,
    specs_by_entry: &HashMap<WrittenRefId, Vec<SpecRefId>>,
) -> Option<(RelaxedSite, Vec<Vec<u8>>)> {
    let payload = payload_digest(strict_payload);
    // The site's context (WP-189 FR2 MF2): a rule-namespace member passes only
    // where the site itself moved.
    let site_enclosing = match join {
        SetJoin::Pattern { entries, .. } => {
            entries.first().and_then(|&(_, id)| w.ast.written_refs.get(id).enclosing)
        }
        SetJoin::NotSite | SetJoin::NotAdmitted => None,
    };
    let ctx_moved = rule_scope.site_context_moved(w, site_enclosing);
    // The site's place (WP-189 FR2 MF3): written in the observer's main file.
    let site_loc = match join {
        SetJoin::Pattern { entries, .. } => {
            entries.first().map(|&(_, id)| w.ast.written_refs.get(id).range.lo)
        }
        SetJoin::NotSite | SetJoin::NotAdmitted => None,
    };
    let main_file = w.relax.as_ref().and_then(|r| r.config.main_file);
    let main = site_loc.is_some_and(|l| written_in_main(w.sm, main_file, l));
    let elems = set_elems(w, decls, payload, |w, d, key| {
        rule_scope.scoped_of_entity(w, d, key, ctx_moved)
    })?;

    match join {
        SetJoin::Pattern { entries, site_name } => {
            let (sel_rows, rows) = crate::gpat::encode_sel_rows(w, entries, specs_by_entry)?;
            let chain = entries.first().map_or(crate::gpat::Chain::Closed, |&(_, id)| {
                rule_scope.chain_on_lexical_chain(w.ast, w.sm, w.rules, id, *site_name)
            });
            let (hider, clear, hider_refs) = site_chain(w, chain, *site_name);
            Some((
                RelaxedSite {
                    kind: SiteKind::Set,
                    payload,
                    keep: false,
                    rows,
                    hider,
                    clear,
                    hider_refs,
                    elems,
                    main,
                    marks: Vec::new(),
                    spaces: Vec::new(),
                    text: None,
                    gap: None,
                    call: None,
                },
                sel_rows,
            ))
        }
        SetJoin::NotSite | SetJoin::NotAdmitted => None,
    }
}

/// The elements of a set site whose strict payload has the digest `payload`,
/// each with the class that `scoped` gives it.
fn set_elems(
    w: &mut Walk<'_>,
    decls: &[DeclId],
    payload: Digest,
    scoped: impl Fn(&mut Walk<'_>, DeclId, Option<Digest>) -> u64,
) -> Option<Vec<SetElem>> {
    let mut elems: Vec<SetElem> = Vec::with_capacity(decls.len());
    for &d in decls {
        let mut one = Stream::new();
        let before_locals = w.unit.local_uses;
        w.write_ref(&mut one, d);
        if one.cause().is_some() || w.unit.local_uses != before_locals {
            return None;
        }
        let ref_bytes = one.as_bytes().to_vec();
        let key = extract_unit_key(&ref_bytes);
        let scoped = scoped(w, d, key);
        elems.push(SetElem { ref_bytes, key, scoped });
    }
    elems.sort_by(|a, b| a.ref_bytes.cmp(&b.ref_bytes));
    // Fail closed if two distinct declarations produced identical ref_bytes
    // with conflicting `(key, scoped)`.
    for pair in elems.windows(2) {
        if pair[0].ref_bytes == pair[1].ref_bytes
            && (pair[0].key != pair[1].key || pair[0].scoped != pair[1].scoped)
        {
            return None;
        }
    }
    elems.dedup_by(|a, b| a.ref_bytes == b.ref_bytes);
    (set_payload_digest_checked(&elems) == Some(payload)).then_some(elems)
}

/// The site of a range-for's operator list with its selection rows (WP-876).
/// The front end records no name, no place and no whole set for the list, so no
/// element has a class by which a difference could pass.
fn finalize_stmt_site(
    w: &mut Walk<'_>,
    strict_payload: &[u8],
    decls: &[DeclId],
    st: StmtId,
) -> Result<(RelaxedSite, Vec<Vec<u8>>), StmtRefusal> {
    let selections = crate::gpat::stmt_selections(w.ast, st, decls)?;
    let payload = payload_digest(strict_payload);
    let elems = set_elems(w, decls, payload, |_, _, _| SCOPED_UNRELATED);
    let elems = elems.ok_or(StmtRefusal::Reference)?;
    let rows = crate::gpat::encode_stmt_rows(w, &selections);
    let (sel_rows, rows) = rows.ok_or(StmtRefusal::Reference)?;
    let site = RelaxedSite {
        kind: SiteKind::Statement,
        payload,
        keep: false,
        rows,
        hider: false,
        clear: false,
        hider_refs: Vec::new(),
        elems,
        main: false,
        marks: Vec::new(),
        spaces: Vec::new(),
        text: None,
        gap: None,
        call: None,
    };
    Ok((site, sel_rows))
}

/// A set site's `(hider, clear, hider_refs)` from its chain (WP-189 FR5,
/// FR6): a hider whose declarations cannot all be written, or that has none,
/// is no hider (fail closed: a differing `scoped` 1 element then refuses).
fn site_chain(
    w: &mut Walk<'_>,
    chain: crate::gpat::Chain,
    site_name: Option<slip_kiln::kiln::ast::names::DeclName>,
) -> (bool, bool, Vec<Vec<u8>>) {
    match (chain, site_name) {
        (crate::gpat::Chain::Hider(ns), Some(name)) => match RuleScope::hider_refs(w, ns, name) {
            Some(refs) if !refs.is_empty() => (true, false, refs),
            _ => (false, false, Vec::new()),
        },
        (crate::gpat::Chain::Clear, _) => (false, true, Vec::new()),
        _ => (false, false, Vec::new()),
    }
}

fn extract_unit_key(ref_bytes: &[u8]) -> Option<Digest> {
    if ref_bytes.len() == 33 && ref_bytes[0] == crate::refs::REF_UNIT as u8 {
        let mut k = [0u8; 32];
        k.copy_from_slice(&ref_bytes[1..33]);
        Some(Digest(k))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_kiln::kiln::ast::written_refs::{Unrecorded, WrittenRefs};

    fn dummy_site() -> RelaxedSite {
        RelaxedSite {
            kind: SiteKind::Set,
            payload: Digest([0; 32]),
            keep: false,
            rows: 0,
            hider: false,
            clear: false,
            hider_refs: Vec::new(),
            elems: Vec::new(),
            main: false,
            marks: Vec::new(),
            spaces: Vec::new(),
            text: None,
            gap: None,
            call: None,
        }
    }

    /// Kills M12 (`unrecorded()` ignored in `RelaxTables::from_written_refs`).
    #[test]
    fn from_written_refs_fails_closed_when_unrecorded_non_empty() {
        let mut wr = WrittenRefs::default();
        assert!(!RelaxTables::from_written_refs(&wr, None).has_set_tables());

        wr.set_on(true);
        let on = RelaxTables::from_written_refs(&wr, None);
        assert!(on.written_refs && on.pattern_nodes && on.spec_rows && on.has_set_tables());
        assert!(!on.has_string_tables());

        wr.note_unrecorded(Unrecorded::Prefix { files: 1 });
        let partial = RelaxTables::from_written_refs(&wr, None);
        assert!(!partial.written_refs, "unrecorded prefix must fail closed on written_refs");
        assert!(!partial.pattern_nodes, "unrecorded prefix must fail closed on pattern_nodes");
        assert!(!partial.spec_rows, "unrecorded prefix must fail closed on spec_rows");
        assert!(!partial.has_set_tables());
        assert_eq!(
            partial.missing_for_sets(),
            vec![RelaxMissing::WrittenRefs, RelaxMissing::PatternNodes, RelaxMissing::SpecRows]
        );
    }

    /// Kills N1: `UnitRelax::finish` enforces edit order in release builds, not `debug_assert`.
    #[test]
    #[should_panic(expected = "relaxed splice out of order")]
    fn finish_panics_on_overlapping_edits() {
        let mut ur = UnitRelax::new(1, false);
        ur.has_stream_site = true;
        ur.sites.push(dummy_site());
        ur.set_sels.push(Vec::new());
        ur.edits.push(StreamEdit { start: 2, end: 5, kind: EditKind::Set });
        ur.edits.push(StreamEdit { start: 4, end: 6, kind: EditKind::Strict });
        let _ = ur.finish(b"0123456789");
    }

    #[test]
    #[should_panic(expected = "relaxed splice out of order")]
    fn finish_panics_on_inverted_edit() {
        let mut ur = UnitRelax::new(1, false);
        ur.has_stream_site = true;
        ur.sites.push(dummy_site());
        ur.set_sels.push(Vec::new());
        ur.edits.push(StreamEdit { start: 5, end: 3, kind: EditKind::Set });
        let _ = ur.finish(b"0123456789");
    }

    #[test]
    #[should_panic(expected = "relaxed splice out of order")]
    fn finish_panics_on_out_of_bounds_edit() {
        let mut ur = UnitRelax::new(1, false);
        ur.has_stream_site = true;
        ur.sites.push(dummy_site());
        ur.set_sels.push(Vec::new());
        ur.edits.push(StreamEdit { start: 2, end: 20, kind: EditKind::Set });
        let _ = ur.finish(b"0123456789");
    }

    /// The slots of the selections at the one dependent range-for of `text`, which
    /// finds no operator at its definition, or why its list is no site.
    fn selections(text: &str) -> Result<Vec<u8>, StmtRefusal> {
        use slip_kiln::kiln::ast::written_refs::TokenLessCause;
        use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
        let files = [("m.cpp", text)];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++17" };
        let of = |p: &slip_kiln::snippet::Parsed<'_>| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let rows = p.ast.written_refs.token_less_selections();
            let mut statements: Vec<StmtId> = rows
                .filter(|r| r.is_dependent())
                .filter_map(|r| match r.cause {
                    TokenLessCause::Stmt(st) => Some(st),
                    _ => None,
                })
                .collect();
            statements.dedup();
            let [st] = statements[..] else { panic!("{statements:?}") };
            assert_eq!(
                crate::gpat::stmt_selections(p.ast, st, &[p.ast.tu]).unwrap_err(),
                StmtRefusal::List
            );
            crate::gpat::stmt_selections(p.ast, st, &[]).map(|found| {
                let mut slots: Vec<u8> = found.iter().map(|&(slot, ..)| slot).collect();
                slots.sort_unstable();
                slots
            })
        };
        parse_with_tables(&snippet, &Extra::default(), of).expect("the snippet parses")
    }

    /// WP-876: the front end marks a `begin` that is a data member with a call
    /// operator as not complete. One such instantiation keeps the list strict,
    /// also beside whole ones.
    #[test]
    fn incomplete_statement_rows_are_not_admitted() {
        let text = "struct Fn { int *p; int *operator()() const { return p; } };
struct R { int a[2] = {}; Fn begin{a}; Fn end{a + 2}; };
template <class C> void loop(C &c) { for (auto x : c) (void)x; }
";
        let with = |rest: &str| selections(&format!("{text}{rest}"));
        assert_eq!(with(""), Ok(vec![]));
        assert_eq!(with("void g(int (&a)[2]) { loop(a); }"), Ok(vec![0, 1, 2, 3, 4]));
        let two = with("void g(int (&a)[2], int (&b)[3]) { loop(a); loop(b); }");
        assert_eq!(two, Ok(vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4]));
        assert_eq!(with("void g(R &r) { loop(r); }"), Err(StmtRefusal::Rows));
        assert_eq!(with("void g(int (&a)[2], R &r) { loop(a); loop(r); }"), Err(StmtRefusal::Rows));
    }

    /// The list of a class (`spec/digest.md` §8.1, WP-877): a site for each
    /// assertion that has a relaxed digest of its own, by that digest and not by
    /// the key; every other member by its key.
    #[test]
    fn member_sites_are_the_assertions_with_a_relaxed_digest_of_their_own() {
        let key = |k: u8| Digest([k; 32]);
        let listed = |k: u8, assertions| Listed { key: key(k).0.to_vec(), assertions };
        let same = |r: u8| Asserted { open: key(r), relaxed: key(r) };
        let relaxed = |of: &[(u8, u8)]| of.iter().map(|&(k, r)| (key(k), same(r))).collect();
        // The keys, and the sites as `(relaxed, key)`.
        let sites = |members: &[Listed], of: &[(u8, u8)]| {
            member_sites(members, &relaxed(of)).map(|(list, sites, open)| {
                let mut d = slip_model::wire::Decoder::new(&list);
                let mut run = || -> Vec<u8> {
                    let n = d.uv().unwrap();
                    (0..n).map(|_| d.digest().unwrap().0[0]).collect()
                };
                let (keys, digests) = (run(), run());
                assert_eq!(d.remaining(), 0, "nothing after the two lists");
                assert_eq!(open.iter().map(|k| k.0[0]).collect::<Vec<_>>(), digests);
                (keys, digests.into_iter().zip(sites.iter().map(|k| k.0[0])).collect::<Vec<_>>())
            })
        };

        let two = [listed(1, 0), listed(2, 1), listed(3, 1)];
        assert_eq!(sites(&two, &[(2, 9), (3, 8)]), Some((vec![1], vec![(8, 3), (9, 2)])));
        assert_eq!(sites(&two, &[(3, 8)]), Some((vec![1, 2], vec![(8, 3)])));
        // No assertion with a relaxed digest, or two alike.
        assert_eq!(sites(&two, &[(1, 7)]), None);
        assert_eq!(sites(&two, &[(2, 9), (3, 9)]), None);
        assert_eq!(sites(&[listed(1, 0), listed(2, 2)], &[(2, 9)]), None);
        // Two alike leave a third its site.
        let three = [listed(2, 1), listed(3, 1), listed(4, 1)];
        let found = sites(&three, &[(2, 9), (3, 9), (4, 5)]);
        assert_eq!(found, Some((vec![2, 3], vec![(5, 4)])));
        // WP-1038: the order is that of `open`, which both images have.
        let both =
            |k: u8, open, relaxed| (key(k), Asserted { open: key(open), relaxed: key(relaxed) });
        let of = HashMap::from([both(2, 6, 9), both(3, 7, 8)]);
        let (_, sites, open) = member_sites(&two, &of).unwrap();
        assert_eq!((sites, open), (vec![key(2), key(3)], vec![key(6), key(7)]));
    }
}
