//! The relaxed-pair digest (`stream'`, `list'`, `RelaxedUnit`;
//! `spec/digest.md` §8, §9; `docs/design/notes/m4-trusted-base-gaps.md` §1.1,
//! §5.1; work package WP-187).
//!
//! When a walk is given [`Relax`], every candidate in a unit's own stream
//! (`UnresolvedLookupExpr.b`, `TemplateTables.oper_lookups`, `StringLiteral`)
//! or own fact list (`Fact::Found`, `Fact::Oper`) is recorded with a site byte
//! before its payload (`0` not a site, `1` set site, `2` string site), while
//! the strict stream `s`, its digest, `digest.bytes`, keys, memos, names, and
//! causes remain byte-identical to a walk without `Relax`.
//!
//! In production (WP-187), [`Relax::production`] installs no site predicate
//! (every candidate gets byte `0`, so no `RelaxedUnit` is ever produced and no
//! verdict changes). Tests drive the splice via [`Relax::with_predicate`].

use std::collections::BTreeSet;

use slip_kiln::kiln::ast::{Ast, ExprId};
use slip_kiln::kiln::pp::PpRecord;
use slip_kiln::kiln::source::SourceManager;
use slip_model::Digest;
pub use slip_model::relaxed::{RelaxedSite, RelaxedUnit, SetElem, SiteKind};
use slip_model::relaxed::{frame_digest, payload_digest, relaxed_digest};
use slip_model::wire::Encoder;

use crate::relax_str::{MarkableEdit, RelaxSide};
use crate::stream::Stream;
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
    /// String literal kind tag (`tag StringKind`).
    pub kind_tag: u64,
    /// Element type digest (no array bound).
    pub elem_type_digest: Digest,
    /// Unmarked stretches and marked runs, in order.
    pub parts: Vec<MarkedPart>,
    /// Claim indices of the markers, in order.
    pub marks: Vec<u64>,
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

/// Configuration for a relaxed walk (`m4-trusted-base-gaps.md` §1.1, §4.2).
///
/// Production code constructs this via [`Relax::for_strings`] (WP-188 G-str
/// with markable edits from an `OVLY` v2 overlay) or [`Relax::production`]
/// (empty edits, admitting no sites). Tests drive the splice via
/// [`Relax::with_predicate`].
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
}

impl std::fmt::Debug for Relax<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relax")
            .field("tables", &self.tables)
            .field("side", &self.side)
            .field("edits_len", &self.edits.len())
            .field("predicate", &self.predicate.is_some())
            .finish()
    }
}

impl<'a> Relax<'a> {
    /// Whether set sites (G-pat / G-dep) are switched on in production
    /// `slip verify` (`false` until WP-189 / WP-190).
    pub const fn set_sites_enabled() -> bool {
        false
    }

    /// Whether string sites (G-str) are switched on in production `slip verify`
    /// (`true` in WP-188, active only for `OVLY` v2 overlays with markable
    /// edits under a namespace rule).
    pub const fn string_sites_enabled() -> bool {
        true
    }

    /// Whether any relaxed site kind (G-dep, G-pat, or G-str) is switched on in
    /// production `slip verify`.
    pub const fn any_site_enabled() -> bool {
        Self::set_sites_enabled() || Self::string_sites_enabled()
    }

    /// Production configuration with no markable edits: checks recording
    /// tables, admits no string sites (and no set sites until WP-189).
    pub const fn production(tables: RelaxTables<'a>) -> Relax<'a> {
        Relax { tables, side: RelaxSide::Post, edits: &[], predicate: None }
    }

    /// Production configuration for G-str (`m4-trusted-base-gaps.md` §4.2,
    /// WP-188): admits string sites whose edited tokens align with `edits` on
    /// `side`.
    pub const fn for_strings(
        tables: RelaxTables<'a>,
        side: RelaxSide,
        edits: &'a [MarkableEdit],
    ) -> Relax<'a> {
        Relax { tables, side, edits, predicate: None }
    }

    /// Test-only configuration that drives the relaxed-pair splice via
    /// `predicate`. Still enforces recording-table fail-closed checks: if the
    /// required table for a candidate's kind is absent, the predicate is NOT
    /// allowed to admit a site (the candidate stays strict with byte `0` and
    /// `digest.relax.no_tables` plus `digest.relax.no_tables.<cause>` are
    /// incremented).
    #[doc(hidden)]
    pub fn with_predicate(tables: RelaxTables<'a>, predicate: SitePredicate<'a>) -> Relax<'a> {
        Relax { tables, side: RelaxSide::Post, edits: &[], predicate: Some(predicate) }
    }
}

/// Per-walk relaxed state stored on [`Walk`].
pub(crate) struct RelaxState<'a> {
    pub config: Relax<'a>,
    pub sites_sets: u64,
    pub sites_strings: u64,
    pub sites_not_admitted: u64,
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
        if let Some(m) = config.tables.missing_for_strings() {
            missing.insert(m);
        }
        RelaxState {
            config,
            sites_sets: 0,
            sites_strings: 0,
            sites_not_admitted: 0,
            no_tables: 0,
            no_tables_by_cause: [0; 4],
            missing,
        }
    }

    /// Appends non-zero `digest.relax.*` counters to `counters`.
    /// When `Relax` produces no sites, no refusals and no missing tables
    /// (production WP-187 with tables on), nothing is emitted, keeping shards
    /// byte-identical to `main`.
    pub(crate) fn counters(&self, out: &mut Vec<slip_model::Counter>) {
        for (name, value) in [
            ("digest.relax.no_tables", self.no_tables),
            ("digest.relax.sites.not_admitted", self.sites_not_admitted),
            ("digest.relax.sites.sets", self.sites_sets),
            ("digest.relax.sites.strings", self.sites_strings),
        ] {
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

/// Replacement recorded at one candidate in `stream'`.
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

/// Per-unit relaxed recorder held in `UnitState::relax` while a unit's own
/// stream is written.
#[derive(Clone, Debug)]
pub(crate) struct UnitRelax {
    /// Identity of the unit's own `Stream` (hashed with `UNIT_TAG`). Any nested
    /// stream (type digest, key, profile, sorted sub-stream, scratch) has a
    /// different id and is ignored automatically.
    stream_id: u64,
    /// Byte offset in the strict stream right before `write_unit_list`.
    stream_end: Option<usize>,
    /// Candidate edits in `stream'`, in strictly non-decreasing offset order.
    edits: Vec<StreamEdit>,
    has_stream_site: bool,
    /// Built `list'` bytes (empty unless `due || has_list_site`).
    list_prime: Vec<u8>,
    has_list_site: bool,
    /// Sites in `stream'` order, then `list'` order.
    sites: Vec<RelaxedSite>,
    /// Per-set-site selection rows (parallel to set sites in `sites`).
    set_sels: Vec<Vec<Vec<u8>>>,
}

/// Finalized relaxed digests and sites of a unit (before class/key/digest are
/// attached after collisions and grouping).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelaxedDraft {
    pub relaxed: Digest,
    pub frame: Digest,
    pub sites: Vec<RelaxedSite>,
}

impl UnitRelax {
    pub(crate) fn new(stream_id: u64) -> UnitRelax {
        UnitRelax {
            stream_id,
            stream_end: None,
            edits: Vec::new(),
            has_stream_site: false,
            list_prime: Vec::new(),
            has_list_site: false,
            sites: Vec::new(),
            set_sels: Vec::new(),
        }
    }

    pub(crate) const fn stream_id(&self) -> u64 {
        self.stream_id
    }

    pub(crate) fn set_stream_end(&mut self, end: usize) {
        self.stream_end = Some(end);
    }

    pub(crate) fn set_list_prime(&mut self, bytes: Vec<u8>, has_site: bool) {
        self.list_prime = bytes;
        self.has_list_site = has_site;
    }

    /// Builds `stream'`, `sel`, `frame(U)` and `relaxed(U)` when at least one
    /// site fired; returns `None` when no site fired (zero hashing overhead).
    pub(crate) fn finish(self, strict_bytes: &[u8]) -> Option<RelaxedDraft> {
        if !self.has_stream_site && !self.has_list_site {
            return None;
        }
        assert!(!self.sites.is_empty(), "relaxed unit marked with a site has no site records");
        let stream_end = self.stream_end.unwrap_or(strict_bytes.len());
        assert!(
            stream_end <= strict_bytes.len(),
            "relaxed stream_end out of bounds: stream_end={stream_end} len={}",
            strict_bytes.len()
        );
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
        Some(RelaxedDraft { relaxed, frame, sites: self.sites })
    }
}

impl Walk<'_> {
    /// Arms a [`UnitRelax`] on the current `UnitState` when `Relax` is active
    /// and we are not inside a probe or dropped stream.
    pub(crate) fn relax_begin(&mut self, s: &Stream) {
        if self.relax.is_some() && self.probe == 0 && self.dropped == 0 {
            self.unit.relax = Some(UnitRelax::new(s.id()));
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
    pub(crate) fn relax_finish(&mut self, s: &Stream) -> Option<RelaxedDraft> {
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

    /// Evaluates one candidate against the recording-table fail-closed guards
    /// and the site predicate. Returns `Some(SiteDecision::Set/String)` ONLY
    /// when tables are present and the predicate admits a matching kind.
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
        if kind.is_set() && !state.config.tables.has_set_tables() {
            state.no_tables += 1;
            for m in state.config.tables.missing_for_sets() {
                state.no_tables_by_cause[m.index()] += 1;
                state.missing.insert(m);
            }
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
            crate::relax_str::eval_string_site(
                self.ast,
                self.sm,
                pp,
                self.subject_path,
                expr,
                decayed,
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
            SiteDecision::String(data) if kind.is_string() => {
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
    pub(crate) fn relax_set_candidate(
        &mut self,
        s: &Stream,
        kind: CandidateKind,
        expr: ExprId,
        start: usize,
        end: usize,
        encoded_refs: &[Vec<u8>],
    ) {
        if !self.relax_in_unit_stream(s) {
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
                    elems,
                    marks: Vec::new(),
                });
                ur.set_sels.push(data.sel_rows);
            }
            SiteDecision::NotSite | SiteDecision::NotAdmitted | SiteDecision::String(_) => {
                let Some(ur) = &mut self.unit.relax else { return };
                ur.edits.push(StreamEdit { start, end, kind: EditKind::Strict });
            }
        }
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
        let decision =
            self.eval_candidate(CandidateKind::StringLiteral, expr, can_decay, strict_payload, &[]);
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
                    kind: SiteKind::String,
                    payload,
                    keep: false,
                    rows: 0,
                    hider: false,
                    elems: Vec::new(),
                    marks: data.marks,
                });
            }
            SiteDecision::NotSite | SiteDecision::NotAdmitted | SiteDecision::Set(_) => {
                let Some(ur) = &mut self.unit.relax else { return };
                ur.edits.push(StreamEdit { start, end, kind: EditKind::Strict });
            }
        }
    }

    /// Evaluates a `Fact::Found` or `Fact::Oper` candidate in `write_unit_list`.
    /// Returns `true` if it became a set site (byte `1`, nothing follows; site
    /// and `sel` appended to `UnitRelax`), `false` if not a site (byte `0`,
    /// strict payload follows).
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
                    elems,
                    marks: Vec::new(),
                });
                ur.set_sels.push(data.sel_rows);
                true
            }
            SiteDecision::NotSite | SiteDecision::NotAdmitted | SiteDecision::String(_) => false,
        }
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
            elems: Vec::new(),
            marks: Vec::new(),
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
        let mut ur = UnitRelax::new(1);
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
        let mut ur = UnitRelax::new(1);
        ur.has_stream_site = true;
        ur.sites.push(dummy_site());
        ur.set_sels.push(Vec::new());
        ur.edits.push(StreamEdit { start: 5, end: 3, kind: EditKind::Set });
        let _ = ur.finish(b"0123456789");
    }

    #[test]
    #[should_panic(expected = "relaxed splice out of order")]
    fn finish_panics_on_out_of_bounds_edit() {
        let mut ur = UnitRelax::new(1);
        ur.has_stream_site = true;
        ur.sites.push(dummy_site());
        ur.set_sels.push(Vec::new());
        ur.edits.push(StreamEdit { start: 2, end: 20, kind: EditKind::Set });
        let _ = ur.finish(b"0123456789");
    }
}
