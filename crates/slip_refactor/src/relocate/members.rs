//! Namespace block members raw fact writer (`FACT_KIND_MEMBERS`, M1–M3).
//!
//! Records, per owned file, every namespace opening under `--from`: its byte
//! bounds, its member units keyed by their enclosing namespace-scope unit
//! (`09` §2, MF1) in source order with file byte ranges, directives and
//! `#include`s at member level (bucketed by `FileId` in one O(N) pass, MF2),
//! and whether a skipped conditional group lies at member level (`WP-175`
//! decision 3).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::{Keys, NoUnitId};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, NamespaceData, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::TypeView;
use slip_kiln::kiln::pp::{CondIx, CondKind, CondOutcome, PpRecord};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::openings::PlacementReason;
use slip_kiln::readings::Readings;
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BarrierKind, MemberBarrier, MemberPlacement, MemberUnit, MembersFact, NamespaceOpening,
    RoleGap, UnkeyedUnit, UnnamedUnit,
};
use slip_model::transform::FileClass;

use super::wrap_directives::{DirectiveWrap, checked_cuts, directives};
use super::{
    FileCache, FriendTies, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key,
    unit_key_why,
};

/// One view of an opening in a file: `(open_offset, namespace_path, in_included_root,
/// name)` (MF1; WP-193 K2: the name token's range, so two inclusions that put it at
/// different places stay two entries).
type ViewKey = (u64, Vec<Vec<u8>>, bool, Option<(u64, u64)>);

/// One bucketed conditional directive record in a file.
struct CondRecord {
    lo: u64,
    hi: u64,
    entry: Loc,
    is_taken: bool,
    is_skipped: bool,
    branch_span: Option<(u64, u64)>,
    /// On a matched `#endif`, the complete chain's byte range.
    chain_span: Option<(u64, u64)>,
    closed: bool,
}

/// Pre-bucketed, offset-sorted preprocessor records for a single `FileId` (MF2).
#[derive(Default)]
struct FilePpRecords {
    /// Conditional directives sorted by `(lo, hi)`.
    conds: Vec<CondRecord>,
    /// `(lo, hi)` of file `#include` directives sorted by `(lo, hi)`.
    incs: Vec<(u64, u64)>,
    /// `lo` offsets of file `#define` and `#undef` directives sorted ascending.
    defs_undefs: Vec<u64>,
    wrap_directives: Vec<(u64, DirectiveWrap)>,
}

/// Candidate namespace opening discovered in Pass 1 before querying bucketed PP records.
#[allow(clippy::struct_excessive_bools, reason = "independent facts of one opening")]
struct OpeningCandidate {
    decl: DeclId,
    file: FileId,
    /// Base `Loc` of the inclusion (buffer range) holding the opening (MF1: one
    /// header included several times in one TU gives one candidate per inclusion).
    incl: Loc,
    /// `false` for a view whose path is not under `--from` (MF2): an owned opening
    /// included inside another namespace. Such a view records no members.
    under_from: bool,
    file_path: Vec<u8>,
    ns_path: Vec<Vec<u8>>,
    is_inline: bool,
    /// N3 (FR9): `NamespaceOpening::owned_macro`.
    owned_macro: bool,
    in_included_root: bool,
    open_offset: u64,
    body_lo: u64,
    body_hi: u64,
    close_offset: u64,
    /// WP-193 K2: `NamespaceOpening::name`.
    name: Option<(u64, u64)>,
}

/// Per-opening accumulator shared between Pass 3a (`members(d)`) and Pass 3b (`decl_extents`, WA1).
#[derive(Default)]
struct OpeningState {
    members_set: BTreeSet<MemberUnit>,
    barriers_set: BTreeSet<MemberBarrier>,
    member_spans: Vec<(u64, u64)>,
    /// MF-I2 (FR9): members recorded at their own span that are a class declared by an
    /// elaborated-type-specifier with no body (`struct F` in `struct F *p;`), as
    /// `(lo, hi, key)`: candidates for a first declaration written inside another member.
    elaborated: Vec<(u64, u64, Digest)>,
    /// FR10: units with no key written at member level (`NamespaceOpening::unkeyed`).
    unkeyed_set: BTreeSet<UnkeyedUnit>,
    /// WP-232: keyed unnamed/content-keyed units at member spans (`NamespaceOpening::unnamed`).
    unnamed_set: BTreeSet<UnnamedUnit>,
    /// WP-232 (design 232r §3.1): the files the TU-local units of `unnamed_set` are
    /// scoped by (`Keys::unit_id_and_file`); the opening's own file, or the extract fails.
    unnamed_scopes: BTreeSet<Vec<u8>>,
    /// FR10: `(lo, hi, unit entity)` of every unit with no key recorded here, for the
    /// keyed units tied to a keyless one (`FriendTies::by_keyless_unit`).
    keyless_ents: Vec<(u64, u64, DeclId)>,
    /// WP-221: `(invocation, span)` for each member span recorded from a declaration
    /// with an end written by a macro: `invocation` is the file range of the outermost
    /// invocation holding that end (Kiln's `SourceManager::expansion_span`). The units
    /// of one invocation share its text ([`merge_macro_shared_spans`]).
    macro_rows: Vec<(Span, (u64, u64))>,
    /// Macro-written using and alias declarations whose lookup can depend on
    /// names outside the invocation's placement certificate.
    macro_lookup_spans: BTreeSet<(u64, u64)>,
}

impl OpeningState {
    /// WP-221: notes the member span `span` of a declaration whose extent is `full`
    /// under the outermost invocation of each of its ends written by a macro.
    fn note_macro_ends(&mut self, sm: &SourceManager, full: Span, span: (u64, u64)) {
        for end in [full.lo, full.hi] {
            if end.is_macro() {
                let inv = sm.expansion_span(end);
                if inv.lo.is_valid() && inv.hi.is_valid() {
                    self.macro_rows.push((inv, span));
                }
            }
        }
    }

    fn note_macro_member(
        &mut self,
        sm: &SourceManager,
        full: Span,
        span: (u64, u64),
        kind: DeclKind,
    ) {
        self.note_macro_ends(sm, full, span);
        if (full.lo.is_macro() || full.hi.is_macro())
            && matches!(
                kind,
                DeclKind::UsingDirective
                    | DeclKind::NamespaceAlias
                    | DeclKind::Using
                    | DeclKind::UsingEnum
            )
        {
            self.macro_lookup_spans.insert(span);
        }
    }

    /// FR10: records a unit under `--from` with no unit key at member span `[lo, hi)`:
    /// a barrier there (`unrecognised`, or `macro_expansion` for text a macro writes),
    /// so nothing treats its text as a unit's, and, when nothing can track the unit
    /// (`why` is a cause, [`unit_key_why`]), an `unkeyed` entry, which pins the root
    /// block (`spec/migrate.md` §2.2, `09` §5.3 `unkeyed_unit`).
    fn record_keyless(
        &mut self,
        ast: &Ast,
        span: (u64, u64),
        is_macro: bool,
        unit_ent: DeclId,
        why: Option<String>,
    ) {
        let (lo, hi) = span;
        let kind = if is_macro { BarrierKind::MacroExpansion } else { BarrierKind::Unrecognised };
        self.barriers_set.insert(MemberBarrier { lo, hi, kind });
        self.keyless_ents.push((lo, hi, unit_ent));
        if let Some(cause) = why
            && lo < hi
        {
            let name = slip_digest::display_name(ast, unit_ent);
            self.unkeyed_set.insert(UnkeyedUnit { lo, hi, name, cause });
        }
    }
}

/// Ask Kiln about the file edges of each macro-spelled member, after shared
/// invocation rows have been grouped to their physical span.
fn classify_macro_members(
    unit: &Unit<'_>,
    opening: &OpeningCandidate,
    state: &mut OpeningState,
) -> Vec<MemberPlacement> {
    let mut placements = Vec::new();
    let mut macro_envelopes = Vec::new();
    let keyless: BTreeSet<_> = state.keyless_ents.iter().map(|&(lo, hi, _)| (lo, hi)).collect();
    state.barriers_set = std::mem::take(&mut state.barriers_set)
        .into_iter()
        .filter_map(|mut barrier| {
            let MemberBarrier { lo, hi, kind } = barrier;
            if kind != BarrierKind::MacroExpansion || lo == hi {
                return Some(barrier);
            }
            let before = macro_member_side(unit, opening, lo, true);
            let after = macro_member_side(unit, opening, hi, false);
            placements.push(MemberPlacement {
                lo,
                hi,
                paste_before: matches!(before, Ok(Some(_))),
                paste_after: matches!(after, Ok(Some(_))),
            });
            if keyless.contains(&(lo, hi)) || state.macro_lookup_spans.contains(&(lo, hi)) {
                return Some(barrier);
            }
            match (before, after) {
                (Ok(Some(first)), Ok(Some(last))) => {
                    // One adjacent namespace, linkage or export declaration can carry
                    // several units of a single macro invocation.
                    let aggregate = matches!(
                        unit.ast().decls.get(first).kind(),
                        DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
                    );
                    let several = aggregate
                        && state
                            .members_set
                            .range(MemberUnit { lo, hi, key: Digest([0; 32]) }..)
                            .take_while(|member| (member.lo, member.hi) == (lo, hi))
                            .nth(1)
                            .is_some();
                    if first == last && !several {
                        return None;
                    }
                    macro_envelopes.push(MemberBarrier {
                        lo,
                        hi,
                        kind: BarrierKind::MacroEnvelope,
                    });
                }
                (Err(PlacementReason::InsideMacroInvocation), _)
                | (_, Err(PlacementReason::InsideMacroInvocation)) => {}
                _ => barrier.kind = BarrierKind::Unrecognised,
            }
            Some(barrier)
        })
        .collect();
    state.barriers_set.extend(macro_envelopes);
    // A conditional envelope is just a placement certificate. It cannot
    // preserve the lookup of a macro-written directive whose supporting
    // declarations are outside the envelope.
    state.barriers_set.extend(state.macro_lookup_spans.iter().map(|&(lo, hi)| MemberBarrier {
        lo,
        hi,
        kind: BarrierKind::Unrecognised,
    }));
    placements
}

fn macro_member_side(
    unit: &Unit<'_>,
    opening: &OpeningCandidate,
    at: u64,
    before: bool,
) -> Result<Option<DeclId>, PlacementReason> {
    let offset = u32::try_from(at).map_err(|_| PlacementReason::UnknownText)?;
    let placement = unit.placement_admissible(opening.file, offset)?;
    if placement.opening != opening.decl {
        return Ok(None);
    }
    let neighbor = if before { placement.next } else { placement.prev };
    Ok(neighbor.filter(|&decl| {
        unit.ast().decl_extents.rows_of(decl).any(|extent| {
            file_span_offsets(unit.sm(), extent.full).is_some_and(|(file, lo, hi)| {
                opening.file == file && at == if before { lo } else { hi }
            })
        })
    }))
}

#[allow(
    clippy::too_many_lines,
    reason = "collects namespace openings, buckets PP records once per file, and builds MembersFact"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    rd: &Readings<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &mut FriendTies,
    pp_barrier_checks: &mut u64,
) -> Result<Collected, String> {
    let ast = unit.ast();
    let sm = unit.sm();

    // Pass 1: find all owned namespace openings under `--from` (including nested unnamed
    // namespaces, W3) and their `FileId`s.
    let mut candidates: Vec<OpeningCandidate> = Vec::new();
    let mut candidate_files: HashMap<DeclId, FileId> = HashMap::new();
    let mut opening_files: HashSet<FileId> = HashSet::new();
    // MF-F1 (FR6): namespaces under `--from` whose text is not within one inclusion of
    // one file (`open.h` = `namespace v2 {`, `close.h` = `}`). They are no opening of
    // their own; their enclosing opening and every opening inside them carry a
    // `foreign_opening` barrier, and their units are never that opening's direct members.
    // MF-G1 (FR7): the same for every other declaration written at namespace scope
    // under `--from` (a linkage specification or `export` block, a class, a
    // specialisation, a function): one row `(decl, full)` per written row whose text
    // spans inclusions. Its units are recorded at its home span with a barrier, never
    // at their own spans, or the extract fails closed.
    let mut foreign: Vec<(DeclId, Span)> = Vec::new();
    for (raw_d, ext) in ast.decl_extents.iter() {
        let kind = ast.decls.get(raw_d).kind();
        if kind == DeclKind::Namespace
            || !(spans_inclusions(sm, ext.full) || spans_inclusions(sm, ext.body))
            || is_synthetic_or_invalid(ast, raw_d)
            || !written_in_from(ast, ns_cache, raw_d)
        {
            continue;
        }
        foreign.push((raw_d, ext.full));
    }

    // WP-193 K3 (design revisit of 2026-12-01 §3.1): one role row per namespace
    // declaration whose first token lies in an owned reading, written here with the
    // candidate it becomes or the reason it does not (`RoleGap`). No other writer
    // walks declarations for the reading rows.
    let mut roles: Vec<RoleCand> = Vec::new();
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let under_from = ns_cache.under_from(ast, d);
        // The reading the opening's first token lies in (a macro-written one at its
        // invocation). A declaration no instance holds gets no role row; it still
        // becomes a candidate as before, and the fold's cross-check finds its block
        // row without a role row (a malformed blob) unless its reading is opaque.
        let placed = rd.instance_of(ext.full.lo).filter(|&(f, _, _)| file_cache.is_owned(f));
        let (rfile, rinst, roff) = match placed {
            Some(p) => p,
            None => match loc_offset(sm, ext.full.lo) {
                Some((f, o)) => (f, usize::MAX, o),
                None => continue,
            },
        };
        let mut role = RoleCand {
            file: rfile,
            inst: rinst,
            decl: d,
            open: roff,
            path: ns_cache.path_with_anon(ast, d),
            name: None,
            spelled: false,
            inline: ast.decls.namespace(d).is_some_and(NamespaceData::is_inline),
            in_included_root: !under_from,
            under_from,
            complete: None,
            component: (0, 1),
        };
        let outcome = opening_candidate(
            unit,
            ast,
            sm,
            ns_cache,
            file_cache,
            d,
            under_from,
            &mut role,
            &mut foreign,
        );
        if let Some(cand) = outcome {
            if cand.under_from {
                opening_files.insert(cand.file);
                candidate_files.insert(d, cand.file);
            }
            candidates.push(cand);
        }
        if placed.is_some() {
            roles.push(role);
        }
    }

    // N1: for C++17 nested form (`namespace legacy::a::b {`), multiple `Namespace` decls
    // share `(inclusion, open_offset)`; deterministically retain the innermost one (longest
    // path). MF1: the key is the inclusion, not the file, so every inclusion of one header
    // in this TU keeps its own candidate (its own members and its own view).
    let mut deduped: BTreeMap<(Loc, u64), OpeningCandidate> = BTreeMap::new();
    let mut dropped: Vec<(DeclId, (Loc, u64))> = Vec::new();
    for cand in candidates {
        let key = (cand.incl, cand.open_offset);
        match deduped.get(&key) {
            Some(prev) if prev.ns_path.len() > cand.ns_path.len() => dropped.push((cand.decl, key)),
            _ => {
                if let Some(prev) = deduped.insert(key, cand) {
                    dropped.push((prev.decl, key));
                }
            }
        }
    }
    // WP-193 K3: a candidate the dedup drops wrote no block row of its own. An
    // outer component of the kept nested-name definition is accounted for by it
    // (the rows share `full`); anything else at that offset is not.
    if !dropped.is_empty() {
        let row_of: HashMap<DeclId, usize> =
            roles.iter().enumerate().map(|(i, r)| (r.decl, i)).collect();
        for (dd, key) in dropped {
            let kept = deduped.get(&key).map(|c| c.decl);
            let outer = kept.is_some_and(|k| component_chain(ast, k).contains(&dd));
            if !outer && let Some(&i) = row_of.get(&dd) {
                roles[i].complete = Some(RoleGap::OffsetShared);
            }
        }
    }
    component_counts(ast, &mut roles);
    let candidates: Vec<OpeningCandidate> = deduped.into_values().collect();
    // Outside-opening units (MF3) per owned file path.
    let mut outside_by_file: BTreeMap<Vec<u8>, BTreeSet<Digest>> = BTreeMap::new();

    // Pass 2 (MF2): bucket PpRecord entries by `FileId` in ONE O(N) pass, keeping ONLY
    // files that actually contain owned namespace openings under `--from`.
    let pp_by_file: HashMap<FileId, FilePpRecords> =
        unit.pp_record().map(|pp| bucket_pp_records(sm, pp, &opening_files)).unwrap_or_default();

    // MF-F1: where the units of each foreign namespace are recorded (`(cand_idx, lo, hi)`,
    // the part of its text in its enclosing opening's inclusion), and the barriers it puts.
    let foreign_set: HashSet<DeclId> = foreign.iter().map(|&(d, _)| d).collect();
    let mut foreign_home: HashMap<DeclId, (usize, u64, u64)> = HashMap::new();
    let mut cand_of_decl: HashMap<DeclId, usize> = HashMap::new();
    let mut foreign_barriers: Vec<(usize, u64, u64)> = Vec::new();
    if !foreign.is_empty() {
        for (i, c) in candidates.iter().enumerate() {
            if c.under_from {
                cand_of_decl.insert(c.decl, i);
            }
        }
        for &(f, full) in &foreign {
            let Some(ci) = enclosing_candidate(ast, f, &cand_of_decl) else { continue };
            let c = &candidates[ci];
            let incs: &[(u64, u64)] = pp_by_file.get(&c.file).map_or(&[], |p| p.incs.as_slice());
            let lo = map_into_inclusion(sm, full.lo, c.incl, incs, false);
            let hi = map_into_inclusion(sm, full.hi, c.incl, incs, true);
            let (lo, hi) = match (lo, hi) {
                (Some(lo), Some(hi)) => {
                    let lo = lo.clamp(c.body_lo, c.body_hi);
                    (lo, hi.clamp(lo, c.body_hi))
                }
                _ => (c.body_lo, c.body_hi),
            };
            let (lo, hi) = if lo < hi { (lo, hi) } else { (c.body_lo, c.body_hi) };
            foreign_barriers.push((ci, lo, hi));
            if lo < hi {
                foreign_home.entry(f).or_insert((ci, lo, hi));
            }
        }
        // An opening inside a foreign namespace (`begin.h` = `namespace legacy {` around
        // `namespace v2 { ... }` in `x.h`): its root is no opening of any file.
        for (i, c) in candidates.iter().enumerate() {
            if c.under_from && inside_foreign(ast, c.decl, &foreign_set) {
                foreign_barriers.push((i, c.body_lo, c.body_hi));
            }
        }
    }
    let mut states: Vec<OpeningState> =
        (0..candidates.len()).map(|_| OpeningState::default()).collect();
    for (ci, lo, hi) in foreign_barriers {
        states[ci].barriers_set.insert(MemberBarrier { lo, hi, kind: BarrierKind::ForeignOpening });
    }

    // Pass 3a: collect direct member units (plus `#include`d units, W1, and whole-macro
    // nested openings, W2) from `ast.decls.members(d)`.
    let anon_union_objects = build_anon_union_objects(ast, keys, ns_cache);
    let mut seen_3a_direct: HashSet<DeclId> = HashSet::new();
    for (cand_idx, cand) in candidates.iter().enumerate() {
        if !cand.under_from {
            continue;
        }
        let d = cand.decl;
        let file = cand.file;
        let body_lo = cand.body_lo;
        let body_hi = cand.body_hi;
        let file_incs: &[(u64, u64)] = pp_by_file.get(&file).map_or(&[], |p| p.incs.as_slice());
        let st = &mut states[cand_idx];

        for m in ast.decls.members(d) {
            if is_synthetic_or_invalid(ast, m) {
                continue;
            }
            let mk = ast.decls.get(m).kind();
            if mk == DeclKind::Namespace {
                // MF-F1: a foreign namespace's units are recorded at its home (Pass 3b).
                if foreign_set.contains(&m) {
                    continue;
                }
                if candidate_files.get(&m) == Some(&file) {
                    // Nested namespace opening has its own NamespaceOpening record in this file
                    // (counted by offset containment during fold, B1/W3).
                    if let Some(m_ext) = ast.decl_extents.get(m)
                        && let Some((mf, mlo, mhi)) = file_span_offsets(sm, m_ext.full)
                        && mf == file
                        && body_lo <= mlo
                        && mhi <= body_hi
                    {
                        st.member_spans.push((mlo, mhi));
                    }
                    continue;
                }
                // W1: nested namespace opening coming from an `#include`d file -> record all
                // units declared inside it at the `#include` directive's range in `file`.
                let m_loc = ast.decls.get(m).loc();
                if let Some((mf, _)) = loc_offset(sm, m_loc)
                    && mf != file
                {
                    if let Some((ilo, ihi)) =
                        include_span_in_file(sm, file, body_lo, body_hi, file_incs, m_loc)
                    {
                        let mut sub = SubtreeUnits::default();
                        collect_subtree_units(
                            (ast, sm, keys, file_cache),
                            (ties, &cand.file_path),
                            &anon_union_objects,
                            m,
                            UsingEnumShadows::Omitted,
                            &mut sub,
                        );
                        for (key, _) in sub.keys {
                            st.members_set.insert(MemberUnit { lo: ilo, hi: ihi, key });
                        }
                        for (u, _, _) in sub.unnamed {
                            add_unnamed(st, ilo, ihi, u);
                        }
                        for (ent, why) in sub.keyless {
                            st.record_keyless(ast, (ilo, ihi), false, ent, why);
                        }
                    }
                    continue;
                }
                // W2: nested namespace opening written wholly by a macro invocation in `file`
                // -> record all units inside it at the invocation's file range as one member.
                if let Some(m_ext) = ast.decl_extents.get(m)
                    && let Some((mf, mlo, mhi)) = file_span_offsets(sm, m_ext.full)
                    && mf == file
                    && body_lo <= mlo
                    && mlo < mhi
                    && mhi <= body_hi
                {
                    st.member_spans.push((mlo, mhi));
                    let mut sub = SubtreeUnits::default();
                    collect_subtree_units(
                        (ast, sm, keys, file_cache),
                        (ties, &cand.file_path),
                        &anon_union_objects,
                        m,
                        UsingEnumShadows::Omitted,
                        &mut sub,
                    );
                    for (key, _) in sub.keys {
                        st.members_set.insert(MemberUnit { lo: mlo, hi: mhi, key });
                    }
                    for (u, _, _) in sub.unnamed {
                        add_unnamed(st, mlo, mhi, u);
                    }
                    let is_macro = m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro();
                    st.note_macro_ends(sm, m_ext.full, (mlo, mhi));
                    for (ent, why) in sub.keyless {
                        st.record_keyless(ast, (mlo, mhi), is_macro, ent, why);
                    }
                    if is_macro {
                        st.barriers_set.insert(MemberBarrier {
                            lo: mlo,
                            hi: mhi,
                            kind: BarrierKind::MacroExpansion,
                        });
                    }
                }
                continue;
            }
            if matches!(mk, DeclKind::LinkageSpec | DeclKind::Export) {
                // MF-G1: a block whose text spans inclusions is recorded at its home (3b).
                if foreign_set.contains(&m) {
                    continue;
                }
                // SF-G1 (FR7): a linkage specification or `export` block (braced or not)
                // is one member: every unit in it, nested openings included, is recorded
                // at the block's span, so the fold moves or keeps the block whole and no
                // wrap lands inside its braces. A block in an `#include`d file is recorded
                // at the directive's range (W1).
                let Some(m_ext) = ast.decl_extents.get(m) else { continue };
                let span = match file_span_offsets(sm, m_ext.full) {
                    Some((mf, mlo, mhi)) if mf == file => {
                        (body_lo <= mlo && mlo < mhi && mhi <= body_hi).then_some((mlo, mhi))
                    }
                    Some(_) => {
                        include_span_in_file(sm, file, body_lo, body_hi, file_incs, m_ext.full.lo)
                    }
                    None => None,
                };
                let Some((mlo, mhi)) = span else { continue };
                st.member_spans.push((mlo, mhi));
                let mut sub = SubtreeUnits::default();
                collect_subtree_units(
                    (ast, sm, keys, file_cache),
                    (ties, &cand.file_path),
                    &anon_union_objects,
                    m,
                    UsingEnumShadows::Omitted,
                    &mut sub,
                );
                let is_macro = m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro();
                st.note_macro_ends(sm, m_ext.full, (mlo, mhi));
                for (ent, why) in sub.keyless {
                    st.record_keyless(ast, (mlo, mhi), is_macro, ent, why);
                }
                if sub.keys.is_empty() || is_macro {
                    let kind = if is_macro {
                        BarrierKind::MacroExpansion
                    } else {
                        BarrierKind::Unrecognised
                    };
                    st.barriers_set.insert(MemberBarrier { lo: mlo, hi: mhi, kind });
                }
                for (key, _) in sub.keys {
                    st.members_set.insert(MemberUnit { lo: mlo, hi: mhi, key });
                }
                for (u, _, _) in sub.unnamed {
                    add_unnamed(st, mlo, mhi, u);
                }
                continue;
            }
            for m_ext in ast.decl_extents.rows_of(m) {
                let is_macro = m_ext.full.lo.is_macro() || m_ext.full.hi.is_macro();
                // MF-G1: a row whose text spans inclusions is recorded at its home (3b).
                if spans_inclusions(sm, m_ext.full) || spans_inclusions(sm, m_ext.body) {
                    continue;
                }
                // Any other row with no file range of its own is no text the fold could
                // move or wrap; a unit left unrecorded by this fails the completeness check.
                let Some((mf, mlo, mhi)) = file_span_offsets(sm, m_ext.full) else { continue };
                if mf != file {
                    // W1: member declared in an `#include`d file -> record its unit at the
                    // `#include` line's range in `file`.
                    if let Some((ilo, ihi)) =
                        include_span_in_file(sm, file, body_lo, body_hi, file_incs, m_ext.full.lo)
                    {
                        let mu = member_units(
                            (ast, sm, keys, file_cache),
                            (ties, &cand.file_path),
                            &anon_union_objects,
                            m,
                            mk,
                            UsingEnumShadows::Omitted,
                        );
                        match mu.key {
                            Ok(key) => {
                                st.members_set.insert(MemberUnit { lo: ilo, hi: ihi, key });
                            }
                            Err(why) => st.record_keyless(ast, (ilo, ihi), false, mu.unit, why),
                        }
                        for (u, _, _) in mu.unnamed {
                            add_unnamed(st, ilo, ihi, u);
                        }
                        // WP-220 fix round 4: its using-shadows, as below.
                        for (k, _) in mu.shadows {
                            st.members_set.insert(MemberUnit { lo: ilo, hi: ihi, key: k });
                        }
                        for (ent, why) in mu.shadow_keyless {
                            st.record_keyless(ast, (ilo, ihi), false, ent, why);
                        }
                    }
                    continue;
                }
                if !(body_lo <= mlo && mlo < mhi && mhi <= body_hi) {
                    continue;
                }
                seen_3a_direct.insert(m);
                st.member_spans.push((mlo, mhi));
                st.note_macro_member(sm, m_ext.full, (mlo, mhi), mk);

                // MF1 / W4 / WA3 / MF-B: key each member by its enclosing namespace-scope unit.
                let mu = member_units(
                    (ast, sm, keys, file_cache),
                    (ties, &cand.file_path),
                    &anon_union_objects,
                    m,
                    mk,
                    UsingEnumShadows::Omitted,
                );
                match mu.key {
                    Ok(key) => {
                        st.members_set.insert(MemberUnit { lo: mlo, hi: mhi, key });
                        // WP-192 review C1: a redeclaration too (`friend struct MB;` in
                        // `A`, then `struct MB` in a parameter in `A`'s text): the row is
                        // the unit's own declaration whichever declaration came first.
                        if mk == DeclKind::CXXRecord
                            && mu.unit == keys.entity(m)
                            && !m_ext.body.lo.is_valid()
                        {
                            st.elaborated.push((mlo, mhi, key));
                        }
                        if is_macro {
                            st.barriers_set.insert(MemberBarrier {
                                lo: mlo,
                                hi: mhi,
                                kind: BarrierKind::MacroExpansion,
                            });
                        }
                    }
                    Err(why) => st.record_keyless(ast, (mlo, mhi), is_macro, mu.unit, why),
                }
                for (u, _, _) in mu.unnamed {
                    add_unnamed(st, mlo, mhi, u);
                }
                // WP-220 fix round 4 (design 220r2 §4, contract E1 of
                // `spec/migrate.md` §5.2): a namespace-scope using-declaration's
                // using-shadows are units of their own (`slip units`), whose text is the
                // using-declaration's: each is a row at its span, tied to the
                // using-declaration both ways ([`shadow_units`]), so a staying one
                // reaches `kept`. A shadow with a cause (no key the fold could keep) is
                // unkeyed there: the block is pinned. Closing commit (review 220e N1): a
                // `using enum`'s too, which has no key of its own (content-keyed).
                if is_macro && !mu.shadows.is_empty() {
                    st.barriers_set.insert(MemberBarrier {
                        lo: mlo,
                        hi: mhi,
                        kind: BarrierKind::MacroExpansion,
                    });
                }
                for (k, _) in mu.shadows {
                    st.members_set.insert(MemberUnit { lo: mlo, hi: mhi, key: k });
                }
                for (ent, why) in mu.shadow_keyless {
                    st.record_keyless(ast, (mlo, mhi), is_macro, ent, why);
                }
            }
        }
    }

    // Build per-file opening containment index (O(K log K)) and Pass-3a merged member spans
    // so Pass 3b attributes explicit instantiations (and any other member-level `decl_extents`
    // rows not in `ast.decls.members(ns)`, WA1) in O(log K + depth).
    let file_openings = build_file_opening_index(&candidates);
    let merged_3a: Vec<Vec<(u64, u64)>> =
        states.iter().map(|s| merge_non_contained_spans(s.member_spans.clone())).collect();
    // Memoised per inclusion range base `Loc` (not `FileId`, because `sm.loc(file, 0)` is
    // in the buffer's own range without `included_from`, and the same file may be `#include`d
    // multiple times): ancestor `(cand_idx, ilo, ihi)` `#include` directives pulling it in.
    let mut inc_targets_cache: HashMap<Loc, Vec<(usize, u64, u64)>> = HashMap::new();

    // Pass 3b (WA1): single scan over `ast.decl_extents.iter()` to catch explicit instantiations
    // of class members (`template void S<long>::m();`, `template int S<long>::sm;`,
    // `template struct S<long>::Inner;`, `template void S<long>::mf<double>();`), variable
    // templates (`template int vv<int>;`), function templates (`extern template void ft<int>(int);`)
    // and any other member-level written rows not attached to `ast.decls.members(ns)`.
    for (raw_d, ext) in ast.decl_extents.iter() {
        if !ext.full.lo.is_valid() {
            continue;
        }
        let kind = ast.decls.get(raw_d).kind();
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::LinkageSpec
                | DeclKind::Export
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::StaticAssert
                | DeclKind::EnumConstant
        ) {
            continue;
        }
        // MF-F1 / MF-G1: a unit inside a foreign declaration (before any opening inside
        // it), or a foreign row itself, is recorded at the foreign declaration's home span,
        // never as a direct member at its own span. With no home (the root written by
        // headers: `begin.h` = `namespace legacy {`, `end.h` = `}`) no opening of any file
        // holds its text, so nothing could move it: an owned unit there fails the extract
        // closed.
        let own_row_foreign = !foreign_set.is_empty()
            && foreign_set.contains(&raw_d)
            && (spans_inclusions(sm, ext.full) || spans_inclusions(sm, ext.body));
        let owner = if own_row_foreign {
            Some(raw_d)
        } else if foreign_set.is_empty() {
            None
        } else {
            foreign_owner(ast, raw_d, &cand_of_decl, &foreign_set)
        };
        if let Some(f) = owner {
            if !is_synthetic_or_invalid(ast, raw_d) {
                let unit_ent = namespace_scope_unit(ast, keys, raw_d);
                if ns_cache.under_from(ast, unit_ent) {
                    if let Some(&(ci, lo, hi)) = foreign_home.get(&f) {
                        let mu = member_units(
                            (ast, sm, keys, file_cache),
                            (ties, &candidates[ci].file_path),
                            &anon_union_objects,
                            raw_d,
                            kind,
                            UsingEnumShadows::Omitted,
                        );
                        let st = &mut states[ci];
                        match mu.key {
                            Ok(key) => {
                                st.members_set.insert(MemberUnit { lo, hi, key });
                            }
                            Err(why) => st.record_keyless(ast, (lo, hi), false, mu.unit, why),
                        }
                        for (u, _, _) in mu.unnamed {
                            add_unnamed(st, lo, hi, u);
                        }
                        // Closing commit (contract E1): its using-shadows at the same home
                        // span, as on the direct, W1 and subtree paths.
                        for (k, _) in mu.shadows {
                            st.members_set.insert(MemberUnit { lo, hi, key: k });
                        }
                        for (ent, why) in mu.shadow_keyless {
                            st.record_keyless(ast, (lo, hi), false, ent, why);
                        }
                    } else if keys.owned(unit_ent) {
                        let name = slip_digest::display_name(ast, unit_ent);
                        let what = match ast.decls.get(f).kind() {
                            DeclKind::Namespace => "a namespace",
                            DeclKind::LinkageSpec => "a linkage specification",
                            DeclKind::Export => "an export block",
                            _ => "a declaration",
                        };
                        return Err(format!(
                            "unit_unknown: owned unit {name} is written in {what} whose text \
                             is not within one inclusion of one file (its two ends, or its \
                             name and its braces, are in different files), inside no opening \
                             of any file; nothing could move its text (spec/migrate.md §2.2, \
                             kind 3)"
                        ));
                    }
                }
            }
            continue;
        }
        let is_explicit_inst = is_explicit_instantiation(ast, raw_d);
        if !is_explicit_inst && seen_3a_direct.contains(&raw_d) {
            continue;
        }
        let exp_lo =
            if ext.full.lo.is_macro() { sm.expansion_loc(ext.full.lo) } else { ext.full.lo };
        let Some((mf, _)) = sm.offset_of(exp_lo) else { continue };
        // MF1: openings are indexed per inclusion (buffer range), not per file.
        let entry_key = sm.entry_bounds(exp_lo).map_or(exp_lo, |(lo, _)| lo);
        let slots = file_openings.get(&entry_key);
        let inc_targets = inc_targets_cache.entry(entry_key).or_insert_with(|| {
            compute_include_targets(sm, exp_lo, &file_openings, &pp_by_file, pp_barrier_checks)
        });
        let span = file_span_offsets(sm, ext.full).filter(|&(sf, _, _)| sf == mf);
        let inner = match (slots, span) {
            (Some(slots), Some((_, mlo, mhi))) => {
                innermost_opening(slots, mlo, mhi, pp_barrier_checks)
            }
            _ => None,
        };
        if inner.is_none() && inc_targets.is_empty() {
            // MF3: a unit under `--from` written in an owned file outside every opening
            // under `--from` (a qualified file-scope declaration) gets the accepted status
            // `outside_opening`: its side follows its entity; R7 respells its declarator.
            if file_cache.is_owned(mf)
                && !is_synthetic_or_invalid(ast, raw_d)
                && (is_explicit_inst || written_outside_from(ast, ns_cache, raw_d))
            {
                let unit_ent = namespace_scope_unit(ast, keys, raw_d);
                if ns_cache.under_from(ast, unit_ent)
                    && let Some(key) = unit_key(ast, sm, keys, file_cache, unit_ent)
                    && let Some(path) = file_cache.path(mf).map(<[u8]>::to_vec)
                {
                    outside_by_file.entry(path).or_default().insert(key);
                }
            }
            continue;
        }
        if is_synthetic_or_invalid(ast, raw_d) {
            continue;
        }

        // 1. Direct containment inside an opening in `mf`'s inclusion.
        if let Some((_, mlo, mhi)) = span
            && let Some(cand_idx) = inner
        {
            let is_macro = ext.full.lo.is_macro() || ext.full.hi.is_macro();
            let already_covered = if is_explicit_inst && is_macro {
                strictly_inside_sorted(&merged_3a[cand_idx], mlo, mhi)
            } else {
                contained_in_sorted(&merged_3a[cand_idx], mlo, mhi)
            };
            if !already_covered {
                let unit_ent = namespace_scope_unit(ast, keys, raw_d);
                if ns_cache.under_from(ast, unit_ent) {
                    // WP-221 (Kiln request KM1): a declaration written inside another
                    // declaration (a member of a class, a local of a function) is no
                    // member of the opening: its text is covered by the enclosing
                    // declaration, a member of this opening. Reaching here, that
                    // declaration is no member of this opening (Kiln lists it in another
                    // opening of the namespace), so nothing here holds its text and a
                    // wrap would land inside it: fail closed. An explicit instantiation of
                    // a member (`template int C<int>::x;`) is written at namespace scope,
                    // though Kiln's context for it is the class's.
                    if !is_explicit_inst && let Some(p) = written_inside_declaration(ast, raw_d) {
                        let cand = &candidates[cand_idx];
                        let path: Vec<String> = cand
                            .ns_path
                            .iter()
                            .map(|c| String::from_utf8_lossy(c).into_owned())
                            .collect();
                        return Err(format!(
                            "unit_unknown: member_outside_its_declaration: in {} (namespace \
                             {}), {} ({mlo}..{mhi}) is written inside {}, which is no member \
                             of this opening: no wrap may land inside a declaration \
                             (`spec/migrate.md` §2.2, kind 3; Kiln request KM1)",
                            String::from_utf8_lossy(&cand.file_path),
                            path.join("::"),
                            slip_digest::display_name(ast, raw_d),
                            slip_digest::display_name(ast, p),
                        ));
                    }
                    let mu = member_units(
                        (ast, sm, keys, file_cache),
                        (ties, &candidates[cand_idx].file_path),
                        &anon_union_objects,
                        raw_d,
                        kind,
                        UsingEnumShadows::Omitted,
                    );
                    let st = &mut states[cand_idx];
                    st.member_spans.push((mlo, mhi));
                    st.note_macro_member(sm, ext.full, (mlo, mhi), kind);
                    // A content key is recorded only at a non-empty span.
                    let unnamed_here = mu.key.is_ok() || mlo < mhi;
                    match mu.key {
                        Ok(key) => {
                            st.members_set.insert(MemberUnit { lo: mlo, hi: mhi, key });
                            if is_macro {
                                st.barriers_set.insert(MemberBarrier {
                                    lo: mlo,
                                    hi: mhi,
                                    kind: BarrierKind::MacroExpansion,
                                });
                            }
                        }
                        Err(why) => st.record_keyless(ast, (mlo, mhi), is_macro, mu.unit, why),
                    }
                    if unnamed_here {
                        for (u, _, _) in mu.unnamed {
                            add_unnamed(st, mlo, mhi, u);
                        }
                    }
                    if is_macro && !mu.shadows.is_empty() {
                        st.barriers_set.insert(MemberBarrier {
                            lo: mlo,
                            hi: mhi,
                            kind: BarrierKind::MacroExpansion,
                        });
                    }
                    for (k, _) in mu.shadows {
                        st.members_set.insert(MemberUnit { lo: mlo, hi: mhi, key: k });
                    }
                    for (ent, why) in mu.shadow_keyless {
                        st.record_keyless(ast, (mlo, mhi), is_macro, ent, why);
                    }
                }
            }
        }

        // 2. Explicit instantiation written inside a file `#include`d at member level (W1 + WA1).
        if is_explicit_inst && !inc_targets.is_empty() {
            let unit_ent = namespace_scope_unit(ast, keys, raw_d);
            if ns_cache.under_from(ast, unit_ent) {
                // The shadow tie's file: the first `#include` target's (an explicit
                // instantiation writes no using-shadow).
                let path = candidates[inc_targets[0].0].file_path.clone();
                let mu = member_units(
                    (ast, sm, keys, file_cache),
                    (ties, &path),
                    &anon_union_objects,
                    raw_d,
                    kind,
                    UsingEnumShadows::Omitted,
                );
                for &(cand_idx, ilo, ihi) in inc_targets.iter() {
                    let st = &mut states[cand_idx];
                    match &mu.key {
                        Ok(key) => {
                            st.members_set.insert(MemberUnit { lo: ilo, hi: ihi, key: *key });
                        }
                        Err(why) => {
                            st.record_keyless(ast, (ilo, ihi), false, mu.unit, why.clone());
                        }
                    }
                    for (u, _, _) in &mu.unnamed {
                        add_unnamed(st, ilo, ihi, u.clone());
                    }
                    for &(k, _) in &mu.shadows {
                        st.members_set.insert(MemberUnit { lo: ilo, hi: ihi, key: k });
                    }
                    for (ent, why) in &mu.shadow_keyless {
                        st.record_keyless(ast, (ilo, ihi), false, *ent, why.clone());
                    }
                }
            }
        }
    }

    // WP-221: the units whose text shares a macro invocation (`LLVM_DECLARE_ENUM_AS_BITMASK
    // (E, L);` writes two specialisations, the second ending at the `;` after the
    // invocation) are one text: each is recorded at the union of their spans.
    for st in &mut states {
        merge_macro_shared_spans(st);
    }

    // MF-I2 (FR9): a class first declared by an elaborated-type-specifier inside another
    // member's declaration (`struct C { struct F *p; };`, `int use(struct F *p);`, a return
    // type, a template argument, a base specifier, an initializer) is a member of the
    // namespace whose text is part of that member: no wrap may land inside it, and it cannot
    // be requalified (`struct ::acme::F *` declares nothing). It is recorded at the
    // enclosing member's span and tied to every unit there, as a friend-first declaration
    // is to its class (WB4): the two have one disposition in every observer.
    for (ci, st) in states.iter_mut().enumerate() {
        if st.elaborated.is_empty() {
            continue;
        }
        let outer =
            merge_non_contained_spans(st.members_set.iter().map(|m| (m.lo, m.hi)).collect());
        let mut at: BTreeMap<(u64, u64), Vec<Digest>> = BTreeMap::new();
        for m in &st.members_set {
            at.entry((m.lo, m.hi)).or_default().push(m.key);
        }
        for &(lo, hi, key) in &std::mem::take(&mut st.elaborated) {
            let idx = outer.partition_point(|&(olo, _)| olo <= lo);
            let Some(&(olo, ohi)) = idx.checked_sub(1).map(|i| &outer[i]) else { continue };
            if hi > ohi || (olo, ohi) == (lo, hi) {
                continue;
            }
            st.members_set.remove(&MemberUnit { lo, hi, key });
            st.members_set.insert(MemberUnit { lo: olo, hi: ohi, key });
            for &k in at.get(&(olo, ohi)).map_or(&[][..], Vec::as_slice) {
                if k != key {
                    ties.by_class.entry(k).or_default().insert(key);
                    ties.links.insert((key, k, candidates[ci].file_path.clone()));
                }
            }
        }
    }

    // Pass 3c: binary-search bucketed PP records per opening and assemble `MembersFact` per file.
    // MF1: inclusions of one opening with the same view merge into one entry (members,
    // barriers and skipped groups unioned); each distinct view keeps its own entry.
    let mut by_file: BTreeMap<Vec<u8>, BTreeMap<ViewKey, NamespaceOpening>> = BTreeMap::new();
    // FR11: a keyless unit no opening of this translation unit holds (written outside
    // every opening, or in a file that is not owned) has no span to record its partners
    // at: each partner gets an `unkeyed` entry at its own spans instead, which pins its
    // root.
    if !ties.by_keyless_unit.is_empty() {
        let local: HashSet<DeclId> =
            states.iter().flat_map(|s| s.keyless_ents.iter().map(|&(_, _, e)| e)).collect();
        for (r, partners) in &ties.by_keyless_unit {
            if local.contains(r) {
                continue;
            }
            let (name, cause) =
                ties.keyless_label.get(r).cloned().unwrap_or_else(|| {
                    (slip_digest::display_name(ast, *r), "no unit key".to_owned())
                });
            let cause =
                format!("{cause}; tied to it, and no opening of this translation unit holds it");
            for &k in partners {
                ties.unkeyed_by_class.entry(k).or_default().insert((name.clone(), cause.clone()));
            }
        }
    }
    let mut consumed_keys: HashSet<Digest> = HashSet::new();
    let mut consumed_text: HashSet<DeclId> = HashSet::new();
    let mut text_inside = vec![false; ties.unkeyed_at.len()];
    let mut text_done = vec![false; ties.unkeyed_at.len()];
    for (cand, mut st) in candidates.into_iter().zip(states) {
        let file = cand.file;
        let body_lo = cand.body_lo;
        let body_hi = cand.body_hi;
        if !cand.under_from {
            // MF2: a view outside `--from` records only its path (no members, no barriers).
            let key = (cand.open_offset, cand.ns_path.clone(), cand.in_included_root, cand.name);
            by_file.entry(cand.file_path).or_default().entry(key).or_insert(NamespaceOpening {
                macro_placements: Vec::new(),
                namespace_path: cand.ns_path,
                is_inline: cand.is_inline,
                owned_macro: cand.owned_macro,
                open_offset: cand.open_offset,
                body_lo,
                body_hi,
                close_offset: cand.close_offset,
                name: cand.name,
                members: Vec::new(),
                barriers: Vec::new(),
                has_skipped_group: false,
                in_included_root: cand.in_included_root,
                unkeyed: Vec::new(),
                unnamed: Vec::new(),
            });
            continue;
        }
        // FR10: friends first declared by a class are written by its text. A keyless
        // class's keyed friends are recorded at its spans (its `unkeyed` entry pins the
        // block, so they stay with it), and a keyed class's keyless friends are `unkeyed`
        // entries at its spans.
        // FR11: so are the keyed primary of a keyless specialisation (WJ1) and the
        // units that use a keyless unit by a name only their namespace finds (WJ2); a
        // content-keyed unit using one gets an `unkeyed` entry at its own spans.
        if !ties.by_keyless_unit.is_empty() || !ties.unkeyed_by_text.is_empty() {
            for &(lo, hi, ent) in &st.keyless_ents {
                for &key in ties.by_keyless_unit.get(&ent).into_iter().flatten() {
                    st.members_set.insert(MemberUnit { lo, hi, key });
                }
                if let Some(entries) = ties.unkeyed_by_text.get(&ent)
                    && lo < hi
                {
                    consumed_text.insert(ent);
                    st.barriers_set.insert(MemberBarrier {
                        lo,
                        hi,
                        kind: BarrierKind::Unrecognised,
                    });
                    for (name, cause) in entries {
                        st.unkeyed_set.insert(UnkeyedUnit {
                            lo,
                            hi,
                            name: name.clone(),
                            cause: cause.clone(),
                        });
                    }
                }
            }
        }
        // FR11 (WJ2): a use of a keyless unit that no declaration holds (a namespace's
        // own text): an `unkeyed` entry at the member span holding it (the innermost).
        if !ties.unkeyed_at.is_empty() {
            let incs: &[(u64, u64)] = pp_by_file.get(&file).map_or(&[], |p| p.incs.as_slice());
            for (i, (loc, name, cause)) in ties.unkeyed_at.iter().enumerate() {
                let Some(off) = map_into_inclusion(sm, *loc, cand.incl, incs, false) else {
                    continue;
                };
                if off < body_lo || off >= body_hi {
                    continue;
                }
                text_inside[i] = true;
                let span = st
                    .members_set
                    .iter()
                    .map(|m| (m.lo, m.hi))
                    .chain(st.keyless_ents.iter().map(|&(lo, hi, _)| (lo, hi)))
                    .filter(|&(lo, hi)| lo <= off && off < hi)
                    .min_by_key(|&(lo, hi)| hi - lo);
                if let Some((lo, hi)) = span {
                    text_done[i] = true;
                    st.barriers_set.insert(MemberBarrier {
                        lo,
                        hi,
                        kind: BarrierKind::Unrecognised,
                    });
                    st.unkeyed_set.insert(UnkeyedUnit {
                        lo,
                        hi,
                        name: name.clone(),
                        cause: cause.clone(),
                    });
                }
            }
        }
        // WB4: an entity first declared by a friend declaration in class `C` is written
        // by `C`'s text: record it as a member at each of `C`'s spans. SF-I1 (FR9): to a
        // fixed point, so a tie of a tied entity (a hidden friend's block-scope
        // declaration: `C` writes `f`, `f` writes `x`) is recorded at `C`'s spans too.
        if !ties.by_class.is_empty() {
            expand_ties(&mut st.members_set, &ties.by_class);
        }
        if !ties.unkeyed_by_class.is_empty() {
            for m in &st.members_set {
                if ties.unkeyed_by_class.contains_key(&m.key) {
                    consumed_keys.insert(m.key);
                }
                for (name, cause) in ties.unkeyed_by_class.get(&m.key).into_iter().flatten() {
                    st.barriers_set.insert(MemberBarrier {
                        lo: m.lo,
                        hi: m.hi,
                        kind: BarrierKind::Unrecognised,
                    });
                    if m.lo < m.hi {
                        st.unkeyed_set.insert(UnkeyedUnit {
                            lo: m.lo,
                            hi: m.hi,
                            name: name.clone(),
                            cause: cause.clone(),
                        });
                    }
                }
            }
        }
        // MF-I2 (FR9): two member spans of one opening that overlap without being equal
        // mean one unit's text lies inside another's: a wrap at the inner span would land
        // inside the outer declaration. Fail closed. SF-J3 (FR11): except members at an
        // `#include` or foreign-opening span of an opening holding a foreign opening.
        check_member_spans(&st.members_set, &st.barriers_set, &cand.file_path, &cand.ns_path)?;

        let macro_placements = classify_macro_members(unit, &cand, &mut st);

        // Collapse member spans into sorted non-contained intervals for O(log M) containment tests.
        let merged_members = merge_non_contained_spans(st.member_spans);

        let mut has_skipped_group = false;
        if let Some(file_pp) = pp_by_file.get(&file) {
            let single_reading =
                matches!(rd.instances(file), [r] if r.base == cand.incl && !r.opaque);
            // Conditionals inside `[body_lo, body_hi]` via binary search.
            let c_start =
                partition_point_counted(&file_pp.conds, |c| c.lo < body_lo, pp_barrier_checks);
            for c in &file_pp.conds[c_start..] {
                *pp_barrier_checks += 1;
                if c.lo > body_hi {
                    break;
                }
                if c.hi <= body_hi && !strictly_inside_sorted(&merged_members, c.lo, c.hi) {
                    st.barriers_set.insert(MemberBarrier {
                        lo: c.lo,
                        hi: c.hi,
                        kind: BarrierKind::Directive,
                    });
                    let whole_branch = c
                        .branch_span
                        .filter(|&(lo, hi)| c.closed && body_lo <= lo && lo < hi && hi <= body_hi);
                    if let Some((lo, hi)) = whole_branch {
                        st.barriers_set.insert(MemberBarrier {
                            lo,
                            hi,
                            kind: BarrierKind::ConditionalBranch,
                        });
                        if c.entry == cand.incl && c.is_taken {
                            st.barriers_set.insert(MemberBarrier {
                                lo,
                                hi,
                                kind: BarrierKind::ReadConditionalBranch,
                            });
                        }
                    }
                    if c.entry == cand.incl
                        && let Some((lo, hi)) = c.chain_span
                        && body_lo <= lo
                        && hi <= body_hi
                        && !strictly_inside_sorted(&merged_members, lo, lo)
                    {
                        st.barriers_set.insert(MemberBarrier {
                            lo,
                            hi,
                            kind: BarrierKind::ConditionalChain,
                        });
                    }
                    if c.is_skipped {
                        has_skipped_group = true;
                        // Only this reading can decide whether to retain its
                        // barrier. A branch row from another observer cannot.
                        if !(single_reading && whole_branch.is_some()) {
                            let (lo, hi) = c.branch_span.map_or((body_lo, body_hi), |(lo, hi)| {
                                let lo = lo.max(body_lo).min(body_hi);
                                (lo, hi.max(lo).min(body_hi))
                            });
                            st.barriers_set.insert(MemberBarrier {
                                lo,
                                hi,
                                kind: BarrierKind::SkippedGroup,
                            });
                        }
                    }
                }
            }

            // `#include` directives inside `[body_lo, body_hi]` via binary search.
            let i_start =
                partition_point_counted(&file_pp.incs, |&(lo, _)| lo < body_lo, pp_barrier_checks);
            for &(ilo, ihi) in &file_pp.incs[i_start..] {
                *pp_barrier_checks += 1;
                if ilo > body_hi {
                    break;
                }
                if ihi <= body_hi && !strictly_inside_sorted(&merged_members, ilo, ihi) {
                    st.barriers_set.insert(MemberBarrier {
                        lo: ilo,
                        hi: ihi,
                        kind: BarrierKind::Include,
                    });
                }
            }

            // `#define` and `#undef` directives inside `[body_lo, body_hi)` via binary search.
            let d_start = partition_point_counted(
                &file_pp.defs_undefs,
                |&lo| lo < body_lo,
                pp_barrier_checks,
            );
            for &dlo in &file_pp.defs_undefs[d_start..] {
                *pp_barrier_checks += 1;
                if dlo >= body_hi {
                    break;
                }
                if !strictly_inside_sorted(&merged_members, dlo, dlo) {
                    st.barriers_set.insert(MemberBarrier {
                        lo: dlo,
                        hi: dlo,
                        kind: BarrierKind::Directive,
                    });
                }
            }
        }

        if let Some(file_pp) = pp_by_file.get(&file) {
            let first = file_pp.wrap_directives.partition_point(|&(lo, _)| lo < body_lo);
            for &(lo, directive) in &file_pp.wrap_directives[first..] {
                if lo >= body_hi {
                    break;
                }
                if let Some((_, hi)) = loc_offset(sm, directive.directive.hi)
                    && hi <= body_hi
                    && !strictly_inside_sorted(&merged_members, lo, hi)
                    && let Some(cuts) = checked_cuts(unit, file, cand.decl, directive.directive)
                    && let Some((_, lo, hi)) = file_span_offsets(sm, cuts)
                    && body_lo <= lo
                    && hi <= body_hi
                {
                    st.barriers_set.insert(MemberBarrier { lo, hi, kind: directive.kind });
                }
            }
        }

        let key = (cand.open_offset, cand.ns_path.clone(), cand.in_included_root, cand.name);
        let path = cand.file_path.clone();
        match by_file.entry(cand.file_path).or_default().entry(key) {
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(NamespaceOpening {
                    macro_placements,
                    namespace_path: cand.ns_path,
                    is_inline: cand.is_inline,
                    owned_macro: cand.owned_macro,
                    open_offset: cand.open_offset,
                    body_lo,
                    body_hi,
                    close_offset: cand.close_offset,
                    name: cand.name,
                    members: st.members_set.into_iter().collect(),
                    barriers: st.barriers_set.into_iter().collect(),
                    has_skipped_group,
                    in_included_root: cand.in_included_root,
                    unkeyed: st.unkeyed_set.into_iter().collect(),
                    unnamed: {
                        unnamed_scopes_check(&st.unnamed_scopes, &path)?;
                        unnamed_list(st.unnamed_set, &path)?
                    },
                });
            }
            std::collections::btree_map::Entry::Occupied(mut o) => {
                let op = o.get_mut();
                let members: BTreeSet<MemberUnit> =
                    std::mem::take(&mut op.members).into_iter().chain(st.members_set).collect();
                let barriers: BTreeSet<MemberBarrier> =
                    std::mem::take(&mut op.barriers).into_iter().chain(st.barriers_set).collect();
                op.members = members.into_iter().collect();
                op.barriers = barriers.into_iter().collect();
                let mut placements: BTreeMap<_, _> = std::mem::take(&mut op.macro_placements)
                    .into_iter()
                    .map(|p| ((p.lo, p.hi), p))
                    .collect();
                for p in macro_placements {
                    placements
                        .entry((p.lo, p.hi))
                        .and_modify(|prior| {
                            prior.paste_before &= p.paste_before;
                            prior.paste_after &= p.paste_after;
                        })
                        .or_insert(p);
                }
                op.macro_placements = placements.into_values().collect();
                let unkeyed: BTreeSet<UnkeyedUnit> =
                    std::mem::take(&mut op.unkeyed).into_iter().chain(st.unkeyed_set).collect();
                op.unkeyed = unkeyed.into_iter().collect();
                unnamed_scopes_check(&st.unnamed_scopes, &path)?;
                let unnamed: BTreeSet<UnnamedUnit> =
                    std::mem::take(&mut op.unnamed).into_iter().chain(st.unnamed_set).collect();
                op.unnamed = unnamed_list(unnamed, &path)?;
                op.has_skipped_group |= has_skipped_group;
                op.owned_macro &= cand.owned_macro;
            }
        }
    }

    // WB4: friend-first entities of a class written outside every opening are outside too
    // (SF-I1, FR9: to a fixed point).
    if !ties.by_class.is_empty() {
        for keys_here in outside_by_file.values_mut() {
            let mut work: Vec<Digest> = keys_here.iter().copied().collect();
            while let Some(k) = work.pop() {
                for &t in ties.by_class.get(&k).into_iter().flatten() {
                    if keys_here.insert(t) {
                        work.push(t);
                    }
                }
            }
        }
    }

    // FR11: a tie to a keyless unit that nothing here could record fails closed: a
    // keyed partner written outside every opening (its text stays while its name would
    // move), a content-keyed holder in an owned file, a use in an opening's own text at
    // no member span (`spec/migrate.md` §4.4).
    for (k, entries) in &ties.unkeyed_by_class {
        if !consumed_keys.contains(k) && outside_by_file.values().any(|s| s.contains(k)) {
            let (name, _) = entries.iter().next().cloned().unwrap_or_default();
            return Err(format!(
                "unit_unknown: a unit under --from written outside every opening must stay \
                 with `{name}`, which has no unit key, and nothing records it at a span \
                 that keeps its name (`spec/migrate.md` §4.4)"
            ));
        }
    }
    for (h, entries) in &ties.unkeyed_by_text {
        if !consumed_text.contains(h)
            && file_cache
                .expansion_file(sm, ast.decls.get(*h).loc())
                .is_some_and(|(_, c)| c == FileClass::Owned)
        {
            let (name, _) = entries.iter().next().cloned().unwrap_or_default();
            return Err(format!(
                "unit_unknown: text with no unit key in an owned file uses `{name}`, which has \
                 no unit key, by a name only its namespace finds, and no member span of an \
                 opening holds it (`spec/migrate.md` §4.4)"
            ));
        }
    }
    for (i, (_, name, _)) in ties.unkeyed_at.iter().enumerate() {
        if text_inside[i] && !text_done[i] {
            return Err(format!(
                "unit_unknown: a use of `{name}` (under --from, no unit key) in an opening's \
                 own text is at no member span, so no unit can be tied to it \
                 (`spec/migrate.md` §4.4)"
            ));
        }
    }

    // SF-G2 (FR7): the completeness check. Every unit under `--from` declared by a
    // declaration written in an owned file is recorded in this translation unit, as a
    // member of some opening or in `outside`; otherwise nothing tells the fold where its
    // text is, and a mover would be requalified with its text left behind (or a stayer
    // moved with its opening). Fail closed (`spec/migrate.md` §2.2, kind 3).
    let mut recorded: HashSet<Digest> = HashSet::new();
    for views in by_file.values() {
        for op in views.values() {
            recorded.extend(op.members.iter().map(|m| m.key));
        }
    }
    for keys_here in outside_by_file.values() {
        recorded.extend(keys_here.iter().copied());
    }
    check_complete(ast, sm, keys, ns_cache, file_cache, &recorded)?;

    let mut out = BTreeMap::new();
    let files: BTreeSet<Vec<u8>> = by_file.keys().chain(outside_by_file.keys()).cloned().collect();
    for file in files {
        let openings: Vec<NamespaceOpening> =
            by_file.remove(&file).map(|m| m.into_values().collect()).unwrap_or_default();
        let outside: Vec<Digest> =
            outside_by_file.remove(&file).map(|s| s.into_iter().collect()).unwrap_or_default();
        if !openings.is_empty() || !outside.is_empty() {
            out.insert(file, MembersFact { openings, outside });
        }
    }
    Ok((out, roles))
}

/// The nested-name definition `d` is a component of, outermost first: `d` and each
/// lexical parent namespace with the same `full` extent (`kiln/spec/ast.md` §19.4:
/// `namespace a::b::c {` gives each component a row with the same `full`).
fn component_chain(ast: &Ast, d: DeclId) -> Vec<DeclId> {
    let mut chain = vec![d];
    let Some(full) = ast.decl_extents.get(d).map(|e| e.full) else { return chain };
    let mut cur = ast.decls.lexical_ctx(d);
    for _ in 0..256 {
        let Some(p) = cur else { break };
        if ast.decls.get(p).kind() != DeclKind::Namespace
            || ast.decl_extents.get(p).map(|e| e.full) != Some(full)
        {
            break;
        }
        chain.push(p);
        cur = ast.decls.lexical_ctx(p);
    }
    chain.reverse();
    chain
}

/// Sets each role row's `component` `(index, count)`: its place in its
/// nested-name definition's chain ([`component_chain`]) and the chain's length
/// among the rows written.
fn component_counts(ast: &Ast, roles: &mut [RoleCand]) {
    let mut count: HashMap<DeclId, u64> = HashMap::new();
    let mut place: Vec<(DeclId, u64)> = Vec::with_capacity(roles.len());
    for r in roles.iter() {
        let chain = component_chain(ast, r.decl);
        let top = chain[0];
        let index = chain.len() as u64 - 1;
        let c = count.entry(top).or_insert(0);
        *c = (*c).max(index + 1);
        place.push((top, index));
    }
    for (r, (top, index)) in roles.iter_mut().zip(place) {
        r.component = (index, count.get(&top).copied().unwrap_or(index + 1));
    }
}

/// The members facts of the owned files, by path, and the role rows written
/// for the readings writer.
pub(super) type Collected = (BTreeMap<Vec<u8>, MembersFact>, Vec<RoleCand>);

/// One role row before its path is interned (`OpeningRole`, WP-193 K3).
#[allow(clippy::struct_excessive_bools, reason = "independent facts of one role row")]
pub(super) struct RoleCand {
    pub(super) file: FileId,
    pub(super) inst: usize,
    pub(super) decl: DeclId,
    pub(super) open: u64,
    pub(super) path: Vec<Vec<u8>>,
    pub(super) name: Option<(u64, u64)>,
    pub(super) spelled: bool,
    pub(super) inline: bool,
    pub(super) in_included_root: bool,
    pub(super) under_from: bool,
    pub(super) complete: Option<RoleGap>,
    /// `(index, count)` ([`component_counts`]).
    pub(super) component: (u64, u64),
}

/// The candidate namespace declaration `d` becomes, or `None` with the reason in
/// `role.complete` (WP-193 K3: every way of declining an opening is a role row with
/// a reason, never a silent `continue`). Fills `role`'s fields from the same reads
/// the candidate is built from.
#[allow(clippy::too_many_arguments, clippy::too_many_lines, reason = "one opening's reads")]
fn opening_candidate(
    unit: &Unit<'_>,
    ast: &Ast,
    sm: &SourceManager,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    d: DeclId,
    under_from: bool,
    role: &mut RoleCand,
    foreign: &mut Vec<(DeclId, Span)>,
) -> Option<OpeningCandidate> {
    let ext = ast.decl_extents.get(d)?;
    let placed = role.inst != usize::MAX;
    // The name token's range in `file`'s reading, from Kiln's declaration extent (a
    // token range; a macro-written name at its invocation). An unnamed namespace has
    // none; a name in another file or inclusion is not in this reading.
    let name_in = |role: &mut RoleCand, file: FileId| -> bool {
        role.name = None;
        role.spelled = false;
        if !ext.name.lo.is_valid() {
            return true;
        }
        match file_span_offsets(sm, ext.name)
            .or_else(|| file_span_offsets_allow_empty(sm, ext.name))
        {
            Some((nf, lo, hi)) if nf == file && same_inclusion(sm, ext.name.lo, ext.full.lo) => {
                role.name = Some((lo, hi));
                role.spelled = !ext.name.lo.is_macro();
                true
            }
            _ => false,
        }
    };
    name_in(role, role.file);
    let decline = |role: &mut RoleCand, gap: RoleGap| {
        role.complete = Some(gap);
        None
    };
    if under_from && (spans_inclusions(sm, ext.full) || spans_inclusions(sm, ext.body)) {
        foreign.push((d, ext.full));
        return decline(role, RoleGap::SpansInclusions);
    }
    let Some((file, open_offset, close_offset)) = file_span_offsets(sm, ext.full) else {
        return decline(role, RoleGap::SpansInclusions);
    };
    if placed && file != role.file {
        return decline(role, RoleGap::SpansInclusions);
    }
    role.open = open_offset;
    let name_here = name_in(role, file);
    // MF2 / MF-G2 (FR7): an opening not under `--from` in an owned file is a view of
    // that text, whatever encloses it and wherever the encloser is written (an
    // includer, `namespace other { #include "x.h" }`; this file under `#ifdef` or
    // through a macro, `#ifdef O namespace other { #endif`; or a root `legacy`
    // present in one reading only). The same text may be under `--from` in another
    // reading, and an edit made for that reading would break this one; the fold
    // sees the two readings disagree. A view records no members.
    //
    // A file that is not owned has no reading row: the declaration is placed in no
    // owned instance (`placed` is false, and its role row is not written).
    if !file_cache.is_owned(file) {
        debug_assert!(!placed);
        return None;
    }
    let ns_path = role.path.clone();
    if ns_path.is_empty() {
        return decline(role, RoleGap::NoPath);
    }
    // SF-G1 (FR7): a namespace written inside a linkage specification or `export`
    // block of this file under `--from` is no opening of its own: the block is one
    // member of its enclosing opening, recorded with all its units at its span.
    if under_from && in_linkage_block(ast, sm, ns_cache, d, file) {
        return decline(role, RoleGap::LinkageBlock);
    }
    // W2: a nested namespace opening written wholly by a single macro invocation
    // (e.g. `DECL_IN_A(sfn)` expanding to `namespace a { void sfn(); }`) is NOT an
    // independent opening; Pass 3 of its enclosing opening records all of its units
    // at the invocation's file range as one macro-expanded member.
    let whole_macro_invocation = ext.full.lo.is_macro()
        && ext.full.hi.is_macro()
        && sm.expansion_loc(ext.full.lo) == sm.expansion_loc(ext.full.hi);
    let nested_in_same_file_ns = ast.decls.lexical_ctx(d).is_some_and(|p| {
        ast.decls.get(p).kind() == DeclKind::Namespace
            && ns_cache.under_from(ast, p)
            && ast
                .decl_extents
                .get(p)
                .and_then(|pe| file_span_offsets(sm, pe.full))
                .is_some_and(|(pf, _, _)| pf == file)
    });
    if whole_macro_invocation && nested_in_same_file_ns {
        return decline(role, RoleGap::WholeMacroNested);
    }
    let Some((body_file, brace_lo, brace_hi)) = file_span_offsets(sm, ext.body) else {
        return decline(role, RoleGap::BraceElsewhere);
    };
    if body_file != file || brace_hi <= brace_lo {
        return decline(role, RoleGap::BraceElsewhere);
    }
    let Some(file_path) = file_cache.path(file).map(<[u8]>::to_vec) else {
        return decline(role, RoleGap::NoPath);
    };

    // The body's interior: from the end of the `{` token to the start of the `}` token,
    // both Kiln's (`NamespaceDef::lbrace`/`rbrace` and `Unit::token_end`; a digraph
    // `<%`/`%>` is a brace too, WP-300). A brace that is no token of this file at the
    // body's bound (macro-written) leaves that bound at the body's range, which N3 at
    // the fold reads as macro-written braces.
    let def = ast.namespace_def(d);
    let at = |l: Loc| sm.offset_of(l).filter(|&(f, _)| f == file).map(|(_, o)| u64::from(o));
    let body_lo = def
        .map(|n| n.lbrace)
        .filter(|&l| !l.is_macro() && at(l) == Some(brace_lo))
        .and_then(|l| unit.token_end(l))
        .and_then(at)
        .filter(|&e| brace_lo < e && e <= brace_hi)
        .unwrap_or(brace_lo);
    let body_hi = def
        .and_then(|n| n.rbrace)
        .filter(|&l| !l.is_macro() && unit.token_end(l).and_then(at) == Some(brace_hi))
        .and_then(at)
        .filter(|&o| body_lo <= o && o < brace_hi)
        .unwrap_or(brace_hi);
    if !(open_offset <= body_lo && body_lo <= body_hi && body_hi <= close_offset) {
        return decline(role, RoleGap::Bounds);
    }
    // WP-193 K2: a name Kiln places in no single range of this reading is no
    // opening this reading can account for, so it records none here.
    if !name_here {
        return decline(role, RoleGap::NameElsewhere);
    }
    let name = role.name;

    // N2: check whether any enclosing lexical namespace under `--from` lies in a
    // different file (i.e. this file was `#include`d inside the root opening).
    // A view outside `--from` (MF2) is context-dependent by construction. SF-H2 (FR8):
    // the walk goes through linkage specifications and `export` blocks under `--from`,
    // as `written_in_from` does (`extern "C++" {` around the `#include`).
    let mut in_included_root = !under_from;
    let mut lex = ast.decls.lexical_ctx(d);
    for _ in 0..64 {
        let Some(parent) = lex else { break };
        let kind = ast.decls.get(parent).kind();
        if !matches!(kind, DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export)
            || !ns_cache.under_from(ast, parent)
        {
            break;
        }
        if let Some((pf, _)) = loc_offset(sm, ast.decls.get(parent).loc())
            && pf != file
        {
            in_included_root = true;
            break;
        }
        lex = ast.decls.lexical_ctx(parent);
    }
    role.in_included_root = in_included_root;

    let is_inline = role.inline;
    // N3 (FR9, `09` §9.3 row 1): the opening's macro-written tokens (its name, its
    // braces) are all spelled in owned files, as an owned `#define BEGIN_NS namespace
    // legacy {` writes them.
    let mut macro_tokens = 0u32;
    let mut owned_macro = true;
    for l in [ast.decls.get(d).loc(), ext.full.lo, ext.body.lo, ext.body.hi] {
        if !l.is_macro() {
            continue;
        }
        macro_tokens += 1;
        let sp = sm.spelling_loc(l);
        let owned = sp.is_valid() && sm.offset_of(sp).is_some_and(|(f, _)| file_cache.is_owned(f));
        owned_macro &= owned;
    }
    let owned_macro = owned_macro && macro_tokens > 0;
    let open_loc = if ext.full.lo.is_macro() { sm.expansion_loc(ext.full.lo) } else { ext.full.lo };
    let incl = sm.entry_bounds(open_loc).map_or(open_loc, |(lo, _)| lo);
    Some(OpeningCandidate {
        decl: d,
        file,
        incl,
        under_from,
        file_path,
        ns_path,
        is_inline,
        owned_macro,
        in_included_root,
        open_offset,
        body_lo,
        body_hi,
        close_offset,
        name,
    })
}

/// Whether `name` lies in the same inclusion as `full` (the name of a definition
/// whose keyword is in this reading): both map to one buffer range once out of
/// macro expansions.
fn same_inclusion(sm: &SourceManager, name: Loc, full: Loc) -> bool {
    let a = sm.entry_bounds(sm.expansion_loc(name)).map(|(lo, _)| lo);
    let b = sm.entry_bounds(sm.expansion_loc(full)).map(|(lo, _)| lo);
    a == b
}

/// True iff `d` is written outside every namespace under `--from`: its lexical scope
/// (through transparent linkage specifications) is the translation unit or a namespace
/// not under `--from`, never a class, a function or a namespace under `--from` (MF3).
fn written_outside_from(ast: &Ast, ns_cache: &mut NsCache<'_>, d: DeclId) -> bool {
    let mut cur = ast.decls.lexical_ctx(d).or_else(|| ast.decls.get(d).ctx());
    for _ in 0..64 {
        let Some(c) = cur else { return false };
        match ast.decls.get(c).kind() {
            DeclKind::TranslationUnit => return true,
            DeclKind::Namespace => return !ns_cache.under_from(ast, c),
            DeclKind::LinkageSpec | DeclKind::Export => {
                cur = ast.decls.lexical_ctx(c).or_else(|| ast.decls.get(c).ctx());
            }
            _ => return false,
        }
    }
    false
}

/// SF-G2 (FR7): every entity under `--from` that is its own namespace-scope unit
/// (`namespace_scope_unit(d) == keys.entity(d)`) and has a declaration written in an owned
/// file has its unit key in `recorded` (this translation unit's members and `outside`), or
/// the extract fails closed with `unit_unknown` naming it and the file.
fn check_complete(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    recorded: &HashSet<Digest>,
) -> Result<(), String> {
    let mut checked: HashSet<DeclId> = HashSet::new();
    for (d, ext) in ast.decl_extents.iter() {
        if !ext.full.lo.is_valid() {
            continue;
        }
        if matches!(
            ast.decls.get(d).kind(),
            DeclKind::Namespace
                | DeclKind::LinkageSpec
                | DeclKind::Export
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::StaticAssert
                | DeclKind::EnumConstant
                | DeclKind::UsingDirective
        ) || is_synthetic_or_invalid(ast, d)
            || matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _)))
            || !ns_cache.under_from(ast, d)
        {
            continue;
        }
        let Some((path, class)) = file_cache.expansion_file(sm, ext.full.lo) else { continue };
        if class != FileClass::Owned {
            continue;
        }
        let e = keys.entity(d);
        if !checked.insert(e) || namespace_scope_unit(ast, keys, d) != e {
            continue;
        }
        let Some(key) = unit_key(ast, sm, keys, file_cache, e) else { continue };
        if !recorded.contains(&key) {
            let name = slip_digest::display_name(ast, e);
            return Err(format!(
                "unit_unknown: unit {name} under --from is declared in owned file {} but is \
                 recorded as no member of any opening and not as outside one; its text \
                 could not be moved or kept (spec/migrate.md §2.2, kind 3)",
                String::from_utf8_lossy(&path)
            ));
        }
    }
    Ok(())
}

/// True iff `d` is written at namespace scope under `--from`: its lexical scope, through
/// linkage specifications and `export` blocks, is a namespace under `--from` (MF-G1).
fn written_in_from(ast: &Ast, ns_cache: &mut NsCache<'_>, d: DeclId) -> bool {
    let mut cur = lexical_parent(ast, d);
    for _ in 0..64 {
        let Some(c) = cur else { return false };
        match ast.decls.get(c).kind() {
            DeclKind::Namespace => return ns_cache.under_from(ast, c),
            DeclKind::LinkageSpec | DeclKind::Export => cur = lexical_parent(ast, c),
            _ => return false,
        }
    }
    false
}

/// True iff namespace `d` (in `file`) is written inside a linkage specification or
/// `export` block under `--from` whose text is in `file` (SF-G1): that block, not `d`, is
/// the member of the enclosing opening.
fn in_linkage_block(
    ast: &Ast,
    sm: &SourceManager,
    ns_cache: &mut NsCache<'_>,
    d: DeclId,
    file: FileId,
) -> bool {
    let mut cur = lexical_parent(ast, d);
    for _ in 0..256 {
        let Some(c) = cur else { return false };
        match ast.decls.get(c).kind() {
            DeclKind::TranslationUnit => return false,
            DeclKind::LinkageSpec | DeclKind::Export
                if ns_cache.under_from(ast, c)
                    && ast
                        .decl_extents
                        .get(c)
                        .and_then(|e| file_span_offsets(sm, e.full))
                        .is_some_and(|(f, _, _)| f == file) =>
            {
                return true;
            }
            _ => {}
        }
        cur = lexical_parent(ast, c);
    }
    false
}

/// The declaration `d` is written inside, when that is a class, an enumeration or a
/// function (not a namespace, a linkage specification or an `export` block): Kiln's
/// lexical context of `d`.
fn written_inside_declaration(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let p = lexical_parent(ast, d)?;
    let k = ast.decls.get(p).kind();
    let scope = matches!(
        k,
        DeclKind::TranslationUnit | DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
    );
    ((k.is_context() || k.is_function()) && !scope).then_some(p)
}

/// The parent of `d` in its lexical chain (its semantic parent when none is recorded).
fn lexical_parent(ast: &Ast, d: DeclId) -> Option<DeclId> {
    ast.decls.lexical_ctx(d).or_else(|| ast.decls.get(d).ctx())
}

/// True iff `span`'s two ends are valid and lie in different inclusions (buffer
/// ranges) once mapped out of macro expansions: the text is not within one inclusion of
/// one file (MF-F1).
fn spans_inclusions(sm: &SourceManager, span: Span) -> bool {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return false;
    }
    let lo = sm.expansion_loc(span.lo);
    let hi = sm.expansion_loc(span.hi);
    match (sm.entry_bounds(lo), sm.entry_bounds(hi)) {
        (Some((a, _)), Some((b, _))) => a != b,
        _ => false,
    }
}

/// The nearest lexical ancestor of foreign namespace `f` that is an opening under
/// `--from` of this translation unit (through foreign namespaces, linkage specifications
/// and namespaces that are no opening), if any (MF-F1).
fn enclosing_candidate(
    ast: &Ast,
    f: DeclId,
    cand_of_decl: &HashMap<DeclId, usize>,
) -> Option<usize> {
    let mut cur = lexical_parent(ast, f);
    for _ in 0..256 {
        let c = cur?;
        if let Some(&i) = cand_of_decl.get(&c) {
            return Some(i);
        }
        if ast.decls.get(c).kind() == DeclKind::TranslationUnit {
            return None;
        }
        cur = lexical_parent(ast, c);
    }
    None
}

/// True iff some lexical ancestor of opening `d` is a foreign namespace (MF-F1).
fn inside_foreign(ast: &Ast, d: DeclId, foreign: &HashSet<DeclId>) -> bool {
    let mut cur = lexical_parent(ast, d);
    for _ in 0..256 {
        let Some(c) = cur else { return false };
        if foreign.contains(&c) {
            return true;
        }
        if ast.decls.get(c).kind() == DeclKind::TranslationUnit {
            return false;
        }
        cur = lexical_parent(ast, c);
    }
    false
}

/// The foreign namespace a declaration is written in, if a foreign namespace comes before
/// any opening under `--from` in its lexical chain (MF-F1).
fn foreign_owner(
    ast: &Ast,
    d: DeclId,
    cand_of_decl: &HashMap<DeclId, usize>,
    foreign: &HashSet<DeclId>,
) -> Option<DeclId> {
    let mut cur = lexical_parent(ast, d);
    for _ in 0..256 {
        let c = cur?;
        if foreign.contains(&c) {
            return Some(c);
        }
        if cand_of_decl.contains_key(&c) || ast.decls.get(c).kind() == DeclKind::TranslationUnit {
            return None;
        }
        cur = lexical_parent(ast, c);
    }
    None
}

/// The offset in the inclusion based at `target` of `loc`, climbing `#include`s: the
/// offset itself when `loc` is in that inclusion, else the start (or, with `at_end`, the
/// end) of the `#include` directive through which it is reached (MF-F1).
fn map_into_inclusion(
    sm: &SourceManager,
    loc: Loc,
    target: Loc,
    incs: &[(u64, u64)],
    at_end: bool,
) -> Option<u64> {
    if !loc.is_valid() {
        return None;
    }
    let mut cur = sm.expansion_loc(loc);
    let mut via_include = false;
    for _ in 0..64 {
        let base = sm.entry_bounds(cur).map(|(lo, _)| lo)?;
        let (_, off) = sm.offset_of(cur)?;
        let off = u64::from(off);
        if base == target {
            if !via_include {
                return Some(off);
            }
            let idx = incs.partition_point(|&(ilo, _)| ilo <= off);
            if idx > 0 {
                let (ilo, ihi) = incs[idx - 1];
                if off <= ihi {
                    return Some(if at_end { ihi } else { ilo });
                }
            }
            return Some(off);
        }
        let inc = sm.include_loc(cur);
        if !inc.is_valid() {
            return None;
        }
        cur = sm.expansion_loc(inc);
        via_include = true;
    }
    None
}

/// Buckets all preprocessor records in `pp` by `FileId` in one O(N) pass,
/// retaining only files in `wanted_files`, then sorts each bucket by offset.
fn bucket_pp_records(
    sm: &SourceManager,
    pp: &PpRecord,
    wanted_files: &HashSet<FileId>,
) -> HashMap<FileId, FilePpRecords> {
    let mut by_file: HashMap<FileId, FilePpRecords> = HashMap::with_capacity(wanted_files.len());

    for wrap in directives(pp) {
        if let Some((file, lo)) = loc_offset(sm, wrap.directive.lo)
            && wanted_files.contains(&file)
        {
            by_file.entry(file).or_default().wrap_directives.push((lo, wrap));
        }
    }

    for (idx, cond) in pp.conds().iter().enumerate() {
        if let Some((cf, clo, chi)) = directive_offsets(sm, cond.hash, cond.end)
            && let Some((entry, _)) = sm.entry_bounds(cond.hash)
            && wanted_files.contains(&cf)
        {
            let is_skipped =
                matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated);
            let branch_span = pp.group(sm, CondIx::from_index(idx)).and_then(|span| {
                sm.same_entry_distance(span.lo, span.hi)?;
                let (gf, lo, hi) = file_span_offsets_allow_empty(sm, span)?;
                (gf == cf).then_some((lo, hi))
            });
            let closed = cond.next().is_some()
                && cond.opener().is_some_and(|opener| !pp.cond(opener).is_unterminated());
            let chain_span = if cond.kind() == CondKind::Endif {
                cond.opener().and_then(|id| {
                    let opener = pp.cond(id);
                    if opener.is_unterminated() {
                        return None;
                    }
                    let span = Span::new(opener.hash, cond.end);
                    sm.same_entry_distance(span.lo, span.hi)?;
                    let (file, lo, hi) = file_span_offsets_allow_empty(sm, span)?;
                    (file == cf && lo < hi).then_some((lo, hi))
                })
            } else {
                None
            };
            by_file.entry(cf).or_default().conds.push(CondRecord {
                lo: clo,
                hi: chi,
                entry,
                is_taken: cond.outcome() == CondOutcome::Taken,
                is_skipped,
                branch_span,
                chain_span,
                closed,
            });
        }
    }

    for inc in pp.incs() {
        if !inc.source.is_file() {
            continue;
        }
        if let Some((inf, ilo, ihi)) = directive_offsets(sm, inc.hash, inc.end)
            && wanted_files.contains(&inf)
        {
            by_file.entry(inf).or_default().incs.push((ilo, ihi));
        }
    }

    for def in pp.defs() {
        if !def.source.is_file() {
            continue;
        }
        if let Some((df, dlo)) = loc_offset(sm, def.hash)
            && wanted_files.contains(&df)
        {
            by_file.entry(df).or_default().defs_undefs.push(dlo);
        }
    }

    for undef in pp.undefs() {
        if !undef.source.is_file() {
            continue;
        }
        if let Some((uf, ulo)) = loc_offset(sm, undef.hash)
            && wanted_files.contains(&uf)
        {
            by_file.entry(uf).or_default().defs_undefs.push(ulo);
        }
    }

    for bucket in by_file.values_mut() {
        bucket.wrap_directives.sort_unstable_by_key(|&(lo, _)| lo);
        bucket.conds.sort_unstable_by_key(|c| (c.lo, c.hi));
        bucket.incs.sort_unstable();
        bucket.defs_undefs.sort_unstable();
        bucket.defs_undefs.dedup();
    }
    by_file
}

/// Binary search counting each predicate comparison into `steps` (WP-229).
fn partition_point_counted<T>(
    slice: &[T],
    mut pred: impl FnMut(&T) -> bool,
    steps: &mut u64,
) -> usize {
    slice.partition_point(|item| {
        *steps += 1;
        pred(item)
    })
}

/// Sorts spans by `(lo asc, hi desc)` and drops any span contained inside a
/// previous span, so both `lo` and `hi` are strictly increasing.
fn merge_non_contained_spans(mut spans: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    spans.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(spans.len());
    for (lo, hi) in spans {
        if let Some(&(_, last_hi)) = out.last()
            && hi <= last_hi
        {
            continue;
        }
        out.push((lo, hi));
    }
    out
}

/// The root of `i`'s group in the union-find `parent` ([`merge_macro_shared_spans`]).
fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// WP-221: the member spans of declarations that share the text of one macro invocation
/// (an end of each is written by it, [`OpeningState::note_macro_ends`]) become their
/// union, transitively: `#define D(E) template <> struct A<E> {}; template <> struct B<E>
/// {}` then `D(X);` writes `A<X>` at the invocation's range and `B<X>` from it to the `;`
/// after it, so the two spans overlap. They are one text that only moves or stays whole:
/// every member, barrier, keyless unit and `unkeyed` entry at one of the spans is recorded
/// at the union, where the fold refuses `macro_body` when its units disagree (W2). Every
/// span with an end in an invocation contains the invocation's range, so the spans of one
/// group overlap and the union adds no text no member of the group had. The classification
/// reads only Kiln's records (`DeclExtent::full`, `SourceManager::expansion_span`); an
/// overlap it does not explain still fails the extract closed ([`check_member_spans`]).
fn merge_macro_shared_spans(st: &mut OpeningState) {
    if st.macro_rows.is_empty() {
        return;
    }
    let mut ix: HashMap<(u64, u64), usize> = HashMap::new();
    let mut spans: Vec<(u64, u64)> = Vec::new();
    let mut parent: Vec<usize> = Vec::new();
    let mut by_inv: HashMap<Span, usize> = HashMap::new();
    for &(inv, span) in &st.macro_rows {
        let i = *ix.entry(span).or_insert_with(|| {
            spans.push(span);
            parent.push(parent.len());
            parent.len() - 1
        });
        match by_inv.get(&inv) {
            Some(&j) => {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                if a != b {
                    parent[a] = b;
                }
            }
            None => {
                by_inv.insert(inv, i);
            }
        }
    }
    let mut union: HashMap<usize, (u64, u64)> = HashMap::new();
    for (i, &(lo, hi)) in spans.iter().enumerate() {
        let r = find(&mut parent, i);
        let u = union.entry(r).or_insert((lo, hi));
        *u = (u.0.min(lo), u.1.max(hi));
    }
    let mut remap: HashMap<(u64, u64), (u64, u64)> = HashMap::new();
    for (i, &span) in spans.iter().enumerate() {
        let u = union[&find(&mut parent, i)];
        if u != span {
            remap.insert(span, u);
        }
    }
    st.macro_rows.clear();
    if remap.is_empty() {
        return;
    }
    let at = |lo: u64, hi: u64| remap.get(&(lo, hi)).copied().unwrap_or((lo, hi));
    st.members_set = std::mem::take(&mut st.members_set)
        .into_iter()
        .map(|m| {
            let (lo, hi) = at(m.lo, m.hi);
            MemberUnit { lo, hi, key: m.key }
        })
        .collect();
    st.barriers_set = std::mem::take(&mut st.barriers_set)
        .into_iter()
        .map(|b| {
            let (lo, hi) = at(b.lo, b.hi);
            MemberBarrier { lo, hi, kind: b.kind }
        })
        .collect();
    st.unkeyed_set = std::mem::take(&mut st.unkeyed_set)
        .into_iter()
        .map(|u| {
            let (lo, hi) = at(u.lo, u.hi);
            UnkeyedUnit { lo, hi, ..u }
        })
        .collect();
    st.unnamed_set = std::mem::take(&mut st.unnamed_set)
        .into_iter()
        .map(|u| {
            let (lo, hi) = at(u.lo, u.hi);
            UnnamedUnit { lo, hi, ..u }
        })
        .collect();
    for s in &mut st.member_spans {
        *s = at(s.0, s.1);
    }
    for e in &mut st.elaborated {
        (e.0, e.1) = at(e.0, e.1);
    }
    for e in &mut st.keyless_ents {
        (e.0, e.1) = at(e.0, e.1);
    }
    st.macro_lookup_spans =
        std::mem::take(&mut st.macro_lookup_spans).into_iter().map(|(lo, hi)| at(lo, hi)).collect();
}

/// SF-I1 (FR9): records every entity tied to a unit of `members` (`by_class`, WB4 and
/// MF-H1) at that unit's spans, to a fixed point: a tied entity's own ties are recorded
/// there as well. `O((M + T) log M)` for `M` members and `T` added rows.
fn expand_ties(members: &mut BTreeSet<MemberUnit>, by_class: &HashMap<Digest, BTreeSet<Digest>>) {
    let mut work: Vec<MemberUnit> =
        members.iter().filter(|m| by_class.contains_key(&m.key)).cloned().collect();
    while let Some(m) = work.pop() {
        for &key in by_class.get(&m.key).into_iter().flatten() {
            let row = MemberUnit { lo: m.lo, hi: m.hi, key };
            if members.insert(row.clone()) && by_class.contains_key(&key) {
                work.push(row);
            }
        }
    }
}

/// MF-I2 (FR9): fails the extract closed when two member spans of one opening overlap
/// without being equal (one unit recorded inside another's text, or two that cross).
/// `O(M)` over `members`, which is ordered by `(lo, hi, key)`.
///
/// SF-J3 (FR11): in an opening with a `foreign_opening` barrier, members recorded at an
/// `include` or `foreign_opening` barrier's span are left out of the rule (an `#include`
/// that closes the namespace and opens another records its units at the directive, inside
/// the foreign namespace's home span). They are never wrap targets: the fold flags the
/// root of an opening with a `foreign_opening` barrier (`nesting_split`), refuses
/// `include_split` at its bounds with its subtree's movers and writes no run in its
/// subtree (`slip_reduce::fold`, MF-F1), so no wrap lands at either span. Elsewhere an
/// `#include`'s span can be a run's bound, and the rule holds for it.
fn check_member_spans(
    members: &BTreeSet<MemberUnit>,
    barriers: &BTreeSet<MemberBarrier>,
    file: &[u8],
    ns_path: &[Vec<u8>],
) -> Result<(), String> {
    let exempt: HashSet<(u64, u64)> =
        if barriers.iter().any(|b| b.kind == BarrierKind::ForeignOpening) {
            barriers
                .iter()
                // N-K1 (FR12): `Include` is defence only, unreachable in practice: an
                // `#include` directive's span holds no other member written in this file
                // (its units are recorded at the directive itself), and the foreign
                // opening's span holding the directive is exempt already, so no member
                // overlaps the directive's span once the foreign span is left out
                // (re-check k's mutant KM8 dropping it is equivalent).
                .filter(|b| matches!(b.kind, BarrierKind::Include | BarrierKind::ForeignOpening))
                .map(|b| (b.lo, b.hi))
                .collect()
        } else {
            HashSet::new()
        };
    let mut last: Option<(u64, u64)> = None;
    let mut reach: Option<(u64, u64)> = None;
    for m in members {
        let span = (m.lo, m.hi);
        if last == Some(span) || exempt.contains(&span) {
            continue;
        }
        if let Some((rlo, rhi)) = reach
            && m.lo < rhi
        {
            let path: Vec<String> =
                ns_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
            return Err(format!(
                "unit_unknown: overlapping_members: in {} (namespace {}), the member spans \
                 {rlo}..{rhi} and {}..{} overlap without being equal: one unit's text lies \
                 inside another declaration, where no wrap may land (`spec/migrate.md` §2.2, \
                 kind 3)",
                String::from_utf8_lossy(file),
                path.join("::"),
                m.lo,
                m.hi
            ));
        }
        if reach.is_none_or(|(_, rhi)| m.hi > rhi) {
            reach = Some(span);
        }
        last = Some(span);
    }
    Ok(())
}

/// O(log M) test for whether `(lo, hi)` lies strictly inside some span
/// `(mlo, mhi)` (`mlo < lo && hi < mhi`) in a list built by
/// [`merge_non_contained_spans`].
fn strictly_inside_sorted(spans: &[(u64, u64)], lo: u64, hi: u64) -> bool {
    let idx = spans.partition_point(|&(mlo, _)| mlo < lo);
    idx > 0 && hi < spans[idx - 1].1
}

/// O(log M) test for whether `(lo, hi)` is contained in some span
/// `(mlo, mhi)` (`mlo <= lo && hi <= mhi`) in a list built by
/// [`merge_non_contained_spans`].
fn contained_in_sorted(spans: &[(u64, u64)], lo: u64, hi: u64) -> bool {
    let idx = spans.partition_point(|&(mlo, _)| mlo <= lo);
    idx > 0 && hi <= spans[idx - 1].1
}

/// One opening slot in a file's containment index (sorted by `(body_lo asc, body_hi desc)`).
struct FileOpeningSlot {
    cand_idx: usize,
    body_lo: u64,
    body_hi: u64,
    parent: Option<usize>,
}

/// Builds per-inclusion sorted opening containment indices with O(K) parent links
/// (WA1; keyed by the inclusion's base `Loc`, MF1). Views outside `--from` are left out.
fn build_file_opening_index(candidates: &[OpeningCandidate]) -> HashMap<Loc, Vec<FileOpeningSlot>> {
    let mut by_file: HashMap<Loc, Vec<FileOpeningSlot>> = HashMap::new();
    for (cand_idx, cand) in candidates.iter().enumerate() {
        if !cand.under_from {
            continue;
        }
        by_file.entry(cand.incl).or_default().push(FileOpeningSlot {
            cand_idx,
            body_lo: cand.body_lo,
            body_hi: cand.body_hi,
            parent: None,
        });
    }
    for slots in by_file.values_mut() {
        slots.sort_unstable_by(|a, b| {
            a.body_lo.cmp(&b.body_lo).then_with(|| b.body_hi.cmp(&a.body_hi))
        });
        let mut stack: Vec<usize> = Vec::new();
        for i in 0..slots.len() {
            let (lo, hi) = (slots[i].body_lo, slots[i].body_hi);
            while let Some(&top) = stack.last() {
                if slots[top].body_lo <= lo && hi <= slots[top].body_hi {
                    break;
                }
                stack.pop();
            }
            slots[i].parent = stack.last().copied();
            stack.push(i);
        }
    }
    by_file
}

/// O(log K + depth) lookup of the innermost opening in `slots` containing `[lo, hi]`.
fn innermost_opening(
    slots: &[FileOpeningSlot],
    lo: u64,
    hi: u64,
    steps: &mut u64,
) -> Option<usize> {
    let idx = partition_point_counted(slots, |s| s.body_lo <= lo, steps);
    if idx == 0 {
        return None;
    }
    let mut cur = Some(idx - 1);
    while let Some(i) = cur {
        *steps = steps.saturating_add(1);
        if hi <= slots[i].body_hi {
            return Some(slots[i].cand_idx);
        }
        cur = slots[i].parent;
    }
    None
}

/// Computes every ancestor `(cand_idx, ilo, ihi)` `#include` directive pulling `start_loc`
/// into a member-level opening (climbing `sm.include_loc` once per inclusion range, WA1 + W1).
fn compute_include_targets(
    sm: &SourceManager,
    start_loc: Loc,
    file_openings: &HashMap<Loc, Vec<FileOpeningSlot>>,
    pp_by_file: &HashMap<FileId, FilePpRecords>,
    steps: &mut u64,
) -> Vec<(usize, u64, u64)> {
    let mut out = Vec::new();
    let mut cur = start_loc;
    if !cur.is_valid() {
        return out;
    }
    for _ in 0..64 {
        *steps = steps.saturating_add(1);
        let inc = sm.include_loc(cur);
        if !inc.is_valid() {
            break;
        }
        let inc_exp = sm.expansion_loc(inc);
        let Some((inc_file, inc_off)) = sm.offset_of(inc_exp) else {
            break;
        };
        let inc_base = sm.entry_bounds(inc_exp).map_or(inc_exp, |(lo, _)| lo);
        if let Some(slots) = file_openings.get(&inc_base)
            && let Some(pp) = pp_by_file.get(&inc_file)
        {
            let off = u64::from(inc_off);
            let idx = partition_point_counted(&pp.incs, |&(ilo, _)| ilo <= off, steps);
            if idx > 0 {
                let (ilo, ihi) = pp.incs[idx - 1];
                if off <= ihi
                    && ilo < ihi
                    && let Some(cand_idx) = innermost_opening(slots, ilo, ihi, steps)
                {
                    out.push((cand_idx, ilo, ihi));
                }
            }
        }
        cur = inc_exp;
    }
    out
}

/// True iff `d` is an explicit instantiation declaration or definition (of a class,
/// function, or variable template, or of a member of a class template; WA1).
fn is_explicit_instantiation(ast: &Ast, d: DeclId) -> bool {
    let is_ei = |k: SpecKind| {
        matches!(
            k,
            SpecKind::ExplicitInstantiationDeclaration | SpecKind::ExplicitInstantiationDefinition
        )
    };
    ast.spec_info(d).is_some_and(|(_, si)| is_ei(si.kind))
        || ast.member_spec_info(d).is_some_and(|(_, mi)| is_ei(mi.kind))
}

/// Climbs `sm.include_loc` from `loc` until reaching `target_file`, then returns
/// the `(ilo, ihi)` byte range of the `#include` directive inside `[body_lo, body_hi]`
/// that pulled `loc` in (W1).
fn include_span_in_file(
    sm: &SourceManager,
    target_file: FileId,
    body_lo: u64,
    body_hi: u64,
    file_incs: &[(u64, u64)],
    loc: Loc,
) -> Option<(u64, u64)> {
    if file_incs.is_empty() {
        return None;
    }
    let off = include_offset_in_file(sm, target_file, loc)?;
    let idx = file_incs.partition_point(|&(ilo, _)| ilo <= off);
    let (ilo, ihi) = *file_incs.get(idx.checked_sub(1)?)?;
    (off <= ihi && body_lo <= ilo && ilo < ihi && ihi <= body_hi).then_some((ilo, ihi))
}

/// Where the `SourceManager` entered this text's inclusion in `target_file`.
pub(super) fn include_offset_in_file(
    sm: &SourceManager,
    target_file: FileId,
    loc: Loc,
) -> Option<u64> {
    let mut at = loc;
    for _ in 0..64 {
        at = sm.expansion_loc(sm.include_loc(at));
        let (file, offset) = sm.offset_of(at)?;
        if file == target_file {
            return Some(u64::from(offset));
        }
    }
    None
}

/// WP-232: indexes each namespace-scope anonymous union `CXXRecord` under `--from` to the
/// implicit unnamed `Var` object(s) Kiln creates for `static union { … };` (or `union { … };`
/// in an unnamed namespace). Keys are never matched by name: the link is strictly the `Var`'s
/// canonical `TypeView::Record(r)` pointing to the unnamed `CXXRecord`.
fn build_anon_union_objects(
    ast: &Ast,
    keys: &Keys<'_>,
    ns_cache: &mut NsCache<'_>,
) -> HashMap<DeclId, Vec<DeclId>> {
    let mut map: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
    for v in ast.decls.ids() {
        let node = ast.decls.get(v);
        if node.kind() != DeclKind::Var
            || node.has(DeclFlags::INVALID)
            || !node.name().is_empty()
            || !ns_cache.under_from(ast, v)
        {
            continue;
        }
        let ent = keys.entity(v);
        if ent != v || namespace_scope_unit(ast, keys, v) != ent {
            continue;
        }
        let Some(ty) = node.ty() else { continue };
        let TypeView::Record(rec) = ast.types.view(ast.types.canonical(ty).ty()) else {
            continue;
        };
        let rec_ent = keys.entity(rec);
        if ast.decls.get(rec_ent).name().is_empty() {
            map.entry(rec_ent).or_default().push(ent);
        }
    }
    map
}

/// An unnamed unit's raw key and flags ([`UnnamedUnit::flags`]), before its span, with
/// the file its unit id is scoped by when it is TU-local (`Keys::unit_id_and_file`).
type UnnamedKey = (Digest, u8, Option<Vec<u8>>);

/// Records the unnamed unit `ukey` at the member span `lo..hi` of `st`.
fn add_unnamed(st: &mut OpeningState, lo: u64, hi: u64, (key, flags, scope): UnnamedKey) {
    st.unnamed_set.insert(UnnamedUnit { lo, hi, key, flags });
    st.unnamed_scopes.extend(scope);
}

/// The extract fails closed when a TU-local unnamed unit of the opening in `path` has
/// its unit id scoped by another file (design 232r §3.1: the fold's
/// `local_unit_key(key, file)` would then not be the unit's id).
fn unnamed_scopes_check(scopes: &BTreeSet<Vec<u8>>, path: &[u8]) -> Result<(), String> {
    match scopes.iter().find(|f| f.as_slice() != path) {
        None => Ok(()),
        Some(f) => Err(format!(
            "unit_unknown: unnamed_scope: a TU-local unnamed unit of an opening in {} has its \
             unit id scoped by {} (design 232r §3.1)",
            String::from_utf8_lossy(path),
            String::from_utf8_lossy(f)
        )),
    }
}

/// An opening's `unnamed` list from its set: one entry per `(lo, hi, key)`. Two readings
/// that give one unit two sets of flags (a using-directive and not, TU-local and not)
/// cannot both be the unit, so the extract fails closed (design 232r §3.1).
fn unnamed_list(set: BTreeSet<UnnamedUnit>, path: &[u8]) -> Result<Vec<UnnamedUnit>, String> {
    let mut out: Vec<UnnamedUnit> = Vec::with_capacity(set.len());
    for u in set {
        if let Some(prev) = out.last()
            && (prev.lo, prev.hi, prev.key) == (u.lo, u.hi, u.key)
        {
            return Err(format!(
                "unit_unknown: unnamed_flags: in {}, the unnamed unit {} at {}..{} is read with \
                 flags {} and {} (design 232r §3.1)",
                String::from_utf8_lossy(path),
                u.key,
                u.lo,
                u.hi,
                prev.flags,
                u.flags
            ));
        }
        out.push(u);
    }
    Ok(out)
}

/// WP-232: an unnamed unit's [`UnnamedKey`] from its unit id and scope file (design 232r
/// §3.1): [`UnnamedUnit::TU_LOCAL`] exactly when `unit_id_of` scoped it by a file.
fn unnamed_key(raw: Digest, scoped: Option<Vec<u8>>, directive: u8) -> UnnamedKey {
    let tu_local = if scoped.is_some() { UnnamedUnit::TU_LOCAL } else { 0 };
    (raw, directive | tu_local, scoped)
}

/// WP-232: raw pre-image `KeyId`s and flags of any anonymous-union unnamed `Var`
/// object(s) written by `unit_ent`, with each object's entity and key kind, into
/// `units`. Keyless objects (`NoKey::Indeterminate` / `NotAUnit`) stay out of `units`
/// and go to `unkeyed`, with why (WP-254 T-B2: H-M fails closed on them, `h_unjudged`).
fn anon_union_object_units(
    keys: &mut Keys<'_>,
    anon_union_objects: &HashMap<DeclId, Vec<DeclId>>,
    unit_ent: DeclId,
    units: &mut Vec<(UnnamedKey, DeclId, KeyKind)>,
    unkeyed: &mut Vec<(DeclId, String)>,
) {
    let Some(objs) = anon_union_objects.get(&unit_ent) else {
        return;
    };
    for &obj in objs {
        let keyed = keys.key(obj).map_err(|e| format!("{e:?}")).and_then(|key| {
            let raw = keys.key_id(obj).map_err(|e| format!("{e:?}"))?;
            let (_, scoped) = keys.unit_id_and_file(obj).map_err(|e| format!("{e:?}"))?;
            Ok((unnamed_key(raw, scoped, 0), obj, key.kind))
        });
        match keyed {
            Ok(u) => units.push(u),
            Err(why) => {
                unkeyed.push((obj, format!("an anonymous union's object with no key: {why}")));
            }
        }
    }
}

/// WP-232: raw pre-image `KeyId` and flags of a namespace-scope content-keyed unit whose
/// bytes stay unchanged when its block or stayer run stays (`UsingDirective`,
/// `StaticAssert`, `FileScopeAsm`, `ConstevalBlock`). `UsingEnum` is intentionally omitted
/// here (out of scope per WP-232: its using-shadows require the policy binder). Returns
/// `Ok(None)` if no such unit (`Keys::keepable_unit_key`), never matching names, and
/// `Err` with why when it is one whose key cannot be formed (WP-254 T-B2: H-M fails
/// closed on it, `h_unjudged`). The using-directive flag is Kiln's declaration kind
/// (design 232r §3.1). Returns the unit's key kind too.
fn unnamed_content_unit(
    ast: &Ast,
    keys: &mut Keys<'_>,
    unit_ent: DeclId,
) -> Result<Option<(UnnamedKey, KeyKind)>, String> {
    let directive = match ast.decls.get(unit_ent).kind() {
        DeclKind::UsingDirective => UnnamedUnit::USING_DIRECTIVE,
        DeclKind::StaticAssert | DeclKind::FileScopeAsm | DeclKind::ConstevalBlock => 0,
        _ => return Ok(None),
    };
    let Some(ku) = keys.keepable_unit_key(unit_ent).map_err(|e| content_unkeyed(&e))? else {
        return Ok(None);
    };
    Ok(Some((unnamed_key(ku.id, ku.local_file, directive), ku.kind)))
}

/// Why a content-keyed unit has no key (`Keys::keepable_unit_key`'s `Err`).
fn content_unkeyed(e: &NoUnitId) -> String {
    format!("a content-keyed unit with no key: {e:?}")
}

/// The units of an opening's subtree ([`collect_subtree_units`]): the one enumeration
/// of "the units of an opening" (design 254r §3.2), for owned openings and rebuilt root
/// openings alike.
#[derive(Default)]
pub(super) struct SubtreeUnits {
    /// Keyed units: the unit id and the unit's entity.
    pub(super) keys: Vec<(Digest, DeclId)>,
    /// Units with no key, with why ([`unit_key_why`]).
    pub(super) keyless: Vec<(DeclId, Option<String>)>,
    /// WP-232 unnamed units (an anonymous union's object, a content-keyed unit): the
    /// key, the unit's entity and its key kind.
    pub(super) unnamed: Vec<(UnnamedKey, DeclId, KeyKind)>,
    /// Unnamed units whose key cannot be formed ([`MemberUnits::unnamed_unkeyed`]).
    pub(super) unnamed_unkeyed: Vec<(DeclId, String)>,
}

/// Whether [`collect_subtree_units`] writes a `using enum` as units: its using-shadows
/// (its enumerators) and its own content key (design 254r §3.2: the enumerator's one
/// differing argument).
///
/// Ledger row 73 (the policy binder's designators for a using-shadow): in an owned
/// block, a `using enum`'s shadows are omitted ([`writes_shadows`]: a refused block
/// would render a `stay legacy::<enumerator>` pin the binder cannot bind), and so is its
/// content key ([`unnamed_content_unit`], WP-232). A rebuilt root renders no pin and
/// moves nothing, and verify counts both as members of the namespace, so both are
/// written there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UsingEnumShadows {
    /// An owned opening's block (ledger row 73).
    Omitted,
    /// A rebuilt root opening.
    Written,
}

/// A `using enum`'s own content key (a unit verify counts under the namespace), for a
/// rebuilt root only ([`UsingEnumShadows::Written`]; [`unnamed_content_unit`] omits it in
/// an owned block, ledger row 73).
fn using_enum_content_unit(
    keys: &mut Keys<'_>,
    unit_ent: DeclId,
) -> Result<Option<(UnnamedKey, KeyKind)>, String> {
    let Some(ku) = keys.keepable_unit_key(unit_ent).map_err(|e| content_unkeyed(&e))? else {
        return Ok(None);
    };
    Ok(Some((unnamed_key(ku.id, ku.local_file, 0), ku.kind)))
}

/// What the text of one member declaration writes as units (design 254r2 §3): the
/// result of [`member_units`].
pub(super) struct MemberUnits {
    /// The member's namespace-scope unit ([`namespace_scope_unit`]).
    pub(super) unit: DeclId,
    /// The unit's key, or why it has none ([`unit_key_why`]).
    pub(super) key: Result<Digest, Option<String>>,
    /// WP-232 unnamed units: an anonymous union's objects (keyed unit), or the unit's
    /// content key (keyless unit), with each unit's entity and key kind.
    pub(super) unnamed: Vec<(UnnamedKey, DeclId, KeyKind)>,
    /// Unnamed units (as `unnamed`) whose key cannot be formed, with why. An owned
    /// block's walks do not read it (the unit's text moves with its block); H-M on a
    /// rebuilt root fails closed on it (WP-254 T-B2, `h_unjudged`).
    pub(super) unnamed_unkeyed: Vec<(DeclId, String)>,
    /// Keyed using-shadows the member writes ([`shadow_units`]).
    pub(super) shadows: Vec<(Digest, DeclId)>,
    /// Using-shadows with no key, with why.
    pub(super) shadow_keyless: Vec<(DeclId, Option<String>)>,
}

/// Design 254r2 §3 (class B): the one derivation of the unit keys the text of member
/// declaration `m` (of kind `kind`) writes: its namespace-scope unit and that unit's key,
/// an anonymous union's objects or the unit's content key, and a using-declaration's
/// using-shadows (a `using enum`'s too where `using_enum` says so, ledger row 73). Every
/// traversal of an opening's members calls this; each keeps only where the text is (a
/// span, an `#include` line, a foreign home), its barriers and `elaborated`.
fn member_units(
    (ast, sm, keys, file_cache): (&Ast, &SourceManager, &mut Keys<'_>, &mut FileCache<'_>),
    (ties, path): (&mut FriendTies, &[u8]),
    anon_union_objects: &HashMap<DeclId, Vec<DeclId>>,
    m: DeclId,
    kind: DeclKind,
    using_enum: UsingEnumShadows,
) -> MemberUnits {
    let unit = namespace_scope_unit(ast, keys, m);
    let key = unit_key_why(ast, sm, keys, file_cache, unit);
    let (mut unnamed, mut unnamed_unkeyed) = (Vec::new(), Vec::new());
    match &key {
        Ok(_) => anon_union_object_units(
            keys,
            anon_union_objects,
            unit,
            &mut unnamed,
            &mut unnamed_unkeyed,
        ),
        Err(None) => {
            let content = match unnamed_content_unit(ast, keys, unit) {
                Ok(None)
                    if using_enum == UsingEnumShadows::Written && kind == DeclKind::UsingEnum =>
                {
                    using_enum_content_unit(keys, unit)
                }
                other => other,
            };
            match content {
                Ok(Some(u)) => unnamed.push((u.0, unit, u.1)),
                Ok(None) => {}
                Err(why) => unnamed_unkeyed.push((unit, why)),
            }
        }
        Err(Some(_)) => {}
    }
    // WP-220 fix round 4: a using-declaration's shadows too; a `using enum`'s only where
    // the caller says so (ledger row 73).
    let tie = match writes_shadows(kind, unit == m, key.as_ref().ok().copied()) {
        Some(k) => Some(Some(k)),
        None if using_enum == UsingEnumShadows::Written
            && kind == DeclKind::UsingEnum
            && unit == m =>
        {
            Some(None)
        }
        None => None,
    };
    let (mut shadows, mut shadow_keyless) = (Vec::new(), Vec::new());
    if let Some(tie) = tie {
        shadow_units(
            (ast, sm, keys, file_cache),
            ties,
            path,
            (m, tie),
            &mut shadows,
            &mut shadow_keyless,
        );
    }
    MemberUnits { unit, key, unnamed, unnamed_unkeyed, shadows, shadow_keyless }
}

/// Recursively collects the namespace-scope unit keys of all declarations inside
/// namespace (or transparent linkage-spec) `container` (W1 & W2 & MF-B), and (FR10) the
/// units with no key there, with why ([`unit_key_why`]), plus (WP-232) any keyed
/// unnamed/content-keyed units, into `sub`. Design 254r §3.2: the one enumerator of the
/// units of an opening; a rebuilt root opening's units come from here too
/// ([`rebuilt_root_units`]).
fn collect_subtree_units(
    (ast, sm, keys, file_cache): (&Ast, &SourceManager, &mut Keys<'_>, &mut FileCache<'_>),
    (ties, path): (&mut FriendTies, &[u8]),
    anon_union_objects: &HashMap<DeclId, Vec<DeclId>>,
    container: DeclId,
    using_enum: UsingEnumShadows,
    sub: &mut SubtreeUnits,
) {
    let mut stack = vec![container];
    while let Some(cur) = stack.pop() {
        for m in ast.decls.members(cur) {
            if is_synthetic_or_invalid(ast, m) {
                continue;
            }
            match ast.decls.get(m).kind() {
                DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                    stack.push(m);
                }
                kind => {
                    let mu = member_units(
                        (ast, sm, keys, file_cache),
                        (ties, path),
                        anon_union_objects,
                        m,
                        kind,
                        using_enum,
                    );
                    match mu.key {
                        Ok(key) => sub.keys.push((key, mu.unit)),
                        Err(why) => sub.keyless.push((mu.unit, why)),
                    }
                    sub.unnamed.extend(mu.unnamed);
                    sub.unnamed_unkeyed.extend(mu.unnamed_unkeyed);
                    sub.keys.extend(mu.shadows);
                    sub.keyless.extend(mu.shadow_keyless);
                }
            }
        }
    }
}

/// One unit of a rebuilt root opening (design 254r §3.2), keyed as the ownership fact
/// records it: the raw pre-image key, its kind, and the file a TU-local key is scoped by;
/// with the root opening whose subtree first gave it (H-M names that opening, WP-254
/// T-B2).
pub(super) struct RebuiltUnit {
    pub(super) root: DeclId,
    pub(super) entity: DeclId,
    pub(super) raw: Digest,
    pub(super) kind: KeyKind,
    pub(super) local_file: Option<Vec<u8>>,
}

/// A unit of a rebuilt root opening that [`rebuilt_root_units`] gives no key, with why
/// (WP-254 T-B2): an indeterminate key, or an unnamed unit (an anonymous union's object,
/// a content-keyed unit) or a using-shadow whose key cannot be formed. The fact records
/// none of them; H-M fails closed on each (`h_unjudged`, `spec/migrate.md` H-M).
pub(super) struct UnjudgedUnit {
    pub(super) root: DeclId,
    pub(super) entity: DeclId,
    pub(super) cause: String,
}

/// The result of [`rebuilt_root_units`]: the units, and the units it cannot key.
#[derive(Default)]
pub(super) struct RebuiltRootUnits {
    pub(super) units: Vec<RebuiltUnit>,
    pub(super) unjudged: Vec<UnjudgedUnit>,
}

/// Design 254r §3.2 (one enumerator): the units of every root `--from` opening of class
/// `RebuiltRoot` ([`super::ownership::Bindings::opening_class`], design 254r2 §2.3), from
/// [`collect_subtree_units`] over the opening, with `using enum` shadows written
/// ([`UsingEnumShadows::Written`]). Nothing here judges a key: every key the enumerator
/// returns is the caller's to mark `rebuilt_opening`, and H-M's to check against the
/// stay set (WP-254 T-B2: both iterate this, so there is one derivation of a rebuilt
/// root's units). A unit it cannot key is in `unjudged`, never dropped; one that is no
/// unit keyed by name and has no content key ([`unit_key_why`]'s `Err(None)`) is text,
/// not a unit.
pub(super) fn rebuilt_root_units(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    bindings: &mut super::ownership::Bindings<'_>,
) -> RebuiltRootUnits {
    let mut roots: Vec<DeclId> = Vec::new();
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace
            || is_synthetic_or_invalid(ast, d)
            || !ns_cache.is_from_root(ast, d)
        {
            continue;
        }
        if bindings.opening_class(ast, sm, d, ns_cache, file_cache)
            == super::ownership::OpeningClass::RebuiltRoot
        {
            roots.push(d);
        }
    }
    if roots.is_empty() {
        return RebuiltRootUnits::default();
    }
    let anon_union_objects = build_anon_union_objects(ast, keys, ns_cache);
    let mut ties = FriendTies::default();
    let mut subs: Vec<(DeclId, SubtreeUnits)> = Vec::with_capacity(roots.len());
    for root in roots {
        let mut sub = SubtreeUnits::default();
        collect_subtree_units(
            (ast, sm, keys, file_cache),
            (&mut ties, &[]),
            &anon_union_objects,
            root,
            UsingEnumShadows::Written,
            &mut sub,
        );
        subs.push((root, sub));
    }
    let mut seen: HashSet<DeclId> = HashSet::new();
    let mut out = RebuiltRootUnits::default();
    for (root, sub) in &mut subs {
        let root = *root;
        for (_, entity) in std::mem::take(&mut sub.keys) {
            if !seen.insert(entity) {
                continue;
            }
            let keyed = keys.key(entity).map_err(|e| format!("{e:?}")).and_then(|key| {
                let (_, local_file) =
                    keys.unit_id_and_file(entity).map_err(|e| format!("{e:?}"))?;
                Ok((key, local_file))
            });
            match keyed {
                Ok((key, local_file)) => out.units.push(RebuiltUnit {
                    root,
                    entity,
                    raw: key.id(),
                    kind: key.kind,
                    local_file,
                }),
                Err(why) => out.unjudged.push(UnjudgedUnit {
                    root,
                    entity,
                    cause: format!("a unit whose key cannot be formed: {why}"),
                }),
            }
        }
        for (entity, why) in std::mem::take(&mut sub.keyless) {
            if let Some(cause) = why
                && seen.insert(entity)
            {
                out.unjudged.push(UnjudgedUnit { root, entity, cause });
            }
        }
        for (entity, cause) in std::mem::take(&mut sub.unnamed_unkeyed) {
            if seen.insert(entity) {
                out.unjudged.push(UnjudgedUnit { root, entity, cause });
            }
        }
    }
    for (root, sub) in subs {
        for ((raw, _, scope), entity, kind) in sub.unnamed {
            if seen.insert(entity) {
                out.units.push(RebuiltUnit { root, entity, raw, kind, local_file: scope });
            }
        }
    }
    out
}

/// The key a namespace-scope using-declaration `m` of kind `kind` ties its using-shadows
/// to ([`shadow_units`]): its own key, when it has one and is its own unit (`own`).
///
/// Closing commit (review 220e N1): a `using enum`'s using-shadows (its enumerators in
/// `legacy`) are NOT written. Writing them (tied to its first keyed shadow) kept them
/// with a staying `using enum` (E1), but a block the fold refuses then renders a pin for
/// each, `stay legacy::<enumerator>`, which the policy binder cannot bind ("names no
/// entity": `relocate_refusals` `open1`, `open3`, `sf_d1` using-enum cases). Blocked on
/// the binder (ledger row 73's designators, or a Kiln designator for a using-shadow);
/// `stay_set_holds_a_kept_using_enum_and_its_shadows` is ignored until then.
fn writes_shadows(kind: DeclKind, own: bool, key: Option<Digest>) -> Option<Digest> {
    match kind {
        DeclKind::Using if own => key,
        _ => None,
    }
}

/// WP-220 fix round 4 (design 220r2 §4; contract E1 of `spec/migrate.md` §5.2, every
/// keyed unit whose text stays is in `kept`). Bug class: a stayer for which some writer
/// decides no line is needed. A namespace-scope using-declaration's using-shadows
/// (Kiln's `using_named`) are units of their own whose text is the using-declaration's:
/// each keyed one goes to `out` (a row at the using-declaration's span), tied to the
/// using-declaration by an S7 link (the fold's S7 is an "iff", so `stay` of either keeps
/// both); one with an indeterminate key goes to `keyless` (the block is pinned). The
/// closing commit calls it on the foreign-home path (3b, MF-F1) too, which wrote no
/// shadow rows.
///
/// Closing commit (review 220e MF2): no `by_class` tie in either direction. Every path
/// that records the using-declaration's row (direct, W1, subtree, foreign home) calls
/// this at the same span in the same step, so a `by_class` entry (consumed only by this
/// extract's `expand_ties` and its outside-of-every-opening fixed point) could add no row
/// that is not already there: both directions were equivalent mutants, and are gone.
fn shadow_units(
    (ast, sm, keys, file_cache): (&Ast, &SourceManager, &mut Keys<'_>, &mut FileCache<'_>),
    ties: &mut FriendTies,
    path: &[u8],
    (using, using_key): (DeclId, Option<Digest>),
    out: &mut Vec<(Digest, DeclId)>,
    keyless: &mut Vec<(DeclId, Option<String>)>,
) {
    for n in ast.using_named(using) {
        match unit_key_why(ast, sm, keys, file_cache, n.shadow) {
            Ok(sk) => {
                out.push((sk, n.shadow));
                if let Some(using_key) = using_key
                    && sk != using_key
                {
                    ties.links.insert((sk, using_key, path.to_vec()));
                }
            }
            Err(Some(why)) => keyless.push((n.shadow, Some(why))),
            Err(None) => {}
        }
    }
}

fn loc_offset(sm: &SourceManager, loc: Loc) -> Option<(FileId, u64)> {
    if !loc.is_valid() {
        return None;
    }
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let (file, off) = sm.offset_of(exp)?;
    Some((file, u64::from(off)))
}

fn directive_offsets(sm: &SourceManager, hash: Loc, end: Loc) -> Option<(FileId, u64, u64)> {
    let (f1, lo) = loc_offset(sm, hash)?;
    let (f2, hi) = loc_offset(sm, end)?;
    (f1 == f2 && lo <= hi).then_some((f1, lo, hi))
}

pub(super) fn file_span_offsets(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    if let Some((f, lo, hi)) = sm.editable_file_range(span)
        && lo < hi
    {
        return Some((f, u64::from(lo), u64::from(hi)));
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let hi_loc = if span.hi.is_macro() { sm.expansion_span(span.hi).hi } else { span.hi };
    let (f1, lo) = sm.offset_of(lo_loc)?;
    let (f2, hi) = sm.offset_of(hi_loc)?;
    (f1 == f2 && lo < hi).then_some((f1, u64::from(lo), u64::from(hi)))
}

fn file_span_offsets_allow_empty(sm: &SourceManager, span: Span) -> Option<(FileId, u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    let (f1, lo) = loc_offset(sm, span.lo)?;
    let (f2, hi) = loc_offset(sm, span.hi)?;
    (f1 == f2 && lo <= hi).then_some((f1, lo, hi))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use slip_kiln::kiln::ast::ids::DeclId;
    use slip_model::Digest;
    use slip_model::migrate::{BarrierKind, MemberBarrier, MemberUnit, UnkeyedUnit, UnnamedUnit};

    use super::{
        OpeningState, check_member_spans, merge_macro_shared_spans, unnamed_list,
        unnamed_scopes_check,
    };
    use slip_kiln::kiln::source::{Loc, Span};

    fn set(spans: &[(u64, u64, u8)]) -> BTreeSet<MemberUnit> {
        spans.iter().map(|&(lo, hi, k)| MemberUnit { lo, hi, key: Digest([k; 32]) }).collect()
    }

    fn uset(spans: &[(u64, u64, u8, u8)]) -> BTreeSet<UnnamedUnit> {
        spans
            .iter()
            .map(|&(lo, hi, k, flags)| UnnamedUnit { lo, hi, key: Digest([k; 32]), flags })
            .collect()
    }

    /// Design 232r §3.1: one unit read with two sets of flags fails the extract closed;
    /// one entry per `(lo, hi, key)` otherwise.
    #[test]
    fn unnamed_scope_must_be_the_openings_file() {
        let scopes: BTreeSet<Vec<u8>> = [b"/t/a.h".to_vec()].into_iter().collect();
        assert!(unnamed_scopes_check(&scopes, b"/t/a.h").is_ok());
        assert!(unnamed_scopes_check(&BTreeSet::new(), b"/t/b.h").is_ok());
        let err = unnamed_scopes_check(&scopes, b"/t/b.h").unwrap_err();
        assert!(err.starts_with("unit_unknown: unnamed_scope:"), "{err}");
    }

    #[test]
    fn unnamed_list_one_entry_per_unit() {
        let ok =
            unnamed_list(uset(&[(0, 10, 9, 1), (0, 10, 10, 0), (20, 30, 9, 2)]), b"x.h").unwrap();
        assert_eq!(ok.len(), 3);
        let err = unnamed_list(uset(&[(0, 10, 9, 0), (0, 10, 9, 2)]), b"x.h").unwrap_err();
        assert!(err.starts_with("unit_unknown: unnamed_flags:"), "{err}");
    }

    /// WP-221: the spans that hold one invocation's text are one group, linked
    /// transitively and in any order of the rows. Invocation `X` writes `s1` and the start
    /// of `s3`, `Y` the end of `s3` and `s2`: all three are recorded at their union, with
    /// their units, and a span no invocation holds is left alone.
    #[test]
    fn macro_shared_spans_group_transitively_in_any_order() {
        let inv = |a: u32, b: u32| Span::new(Loc::from_raw(a), Loc::from_raw(b));
        let (x, y) = (inv(1, 2), inv(3, 4));
        let (s1, s2, s3) = ((0, 10), (20, 30), (5, 25));
        let rows = [(x, s1), (x, s3), (y, s3), (y, s2)];
        let mut orders: Vec<Vec<usize>> = vec![vec![]];
        for _ in 0..rows.len() {
            let mut next = Vec::new();
            for o in &orders {
                for i in (0..rows.len()).filter(|i| !o.contains(i)) {
                    let mut n = o.clone();
                    n.push(i);
                    next.push(n);
                }
            }
            orders = next;
        }
        assert_eq!(orders.len(), 24);
        for order in orders {
            let mut st = OpeningState {
                members_set: set(&[(0, 10, 1), (20, 30, 2), (5, 25, 3), (40, 50, 4)]),
                member_spans: vec![s1, s2, s3, (40, 50)],
                ..OpeningState::default()
            };
            st.macro_rows = order.iter().map(|&i| rows[i]).collect();
            merge_macro_shared_spans(&mut st);
            assert_eq!(
                st.members_set,
                set(&[(0, 30, 1), (0, 30, 2), (0, 30, 3), (40, 50, 4)]),
                "{order:?}"
            );
            assert_eq!(st.member_spans, vec![(0, 30), (0, 30), (0, 30), (40, 50)], "{order:?}");
            assert!(st.macro_rows.is_empty());
        }
    }

    /// WP-221 fix round 1 (its review's finding 1, mutant MR2): everything recorded at a
    /// span of a group moves to the group's union, not only the members: the barriers
    /// (`macro_expansion` for a keyless unit the macro writes, `unrecognised`), the
    /// `unkeyed` entries, the keyless units and the elaborated declarations. Rows at a span
    /// no invocation holds are left alone.
    #[test]
    fn macro_shared_spans_move_every_row_to_the_union() {
        let inv = Span::new(Loc::from_raw(1), Loc::from_raw(2));
        let (s1, s2, other) = ((0, 10), (0, 12), (20, 30));
        let barrier = |(lo, hi): (u64, u64), kind| MemberBarrier { lo, hi, kind };
        let unkeyed = |(lo, hi): (u64, u64), name: &str| UnkeyedUnit {
            lo,
            hi,
            name: name.to_owned(),
            cause: "indeterminate: x".to_owned(),
        };
        let (ka, kb) = (Digest([1; 32]), Digest([2; 32]));
        let (d7, d8) = (DeclId::try_new(7).unwrap(), DeclId::try_new(8).unwrap());
        let mut st = OpeningState {
            members_set: set(&[(0, 10, 1), (0, 12, 2), (20, 30, 3)]),
            unnamed_set: uset(&[(0, 10, 9, 1), (20, 30, 10, 2)]),
            unnamed_scopes: BTreeSet::new(),
            barriers_set: [
                barrier(s1, BarrierKind::MacroExpansion),
                barrier(s2, BarrierKind::Unrecognised),
                barrier(other, BarrierKind::Unrecognised),
            ]
            .into_iter()
            .collect(),
            unkeyed_set: [unkeyed(s1, "u1"), unkeyed(other, "u2")].into_iter().collect(),
            keyless_ents: vec![(0, 10, d7), (20, 30, d8)],
            elaborated: vec![(0, 12, ka), (20, 30, kb)],
            member_spans: vec![s1, s2, other],
            macro_rows: vec![(inv, s1), (inv, s2)],
            macro_lookup_spans: [s1, other].into(),
        };
        merge_macro_shared_spans(&mut st);
        let u = (0, 12);
        assert_eq!(st.members_set, set(&[(0, 12, 1), (0, 12, 2), (20, 30, 3)]));
        assert_eq!(st.unnamed_set, uset(&[(0, 12, 9, 1), (20, 30, 10, 2)]), "flags kept");
        let want: BTreeSet<MemberBarrier> = [
            barrier(u, BarrierKind::MacroExpansion),
            barrier(u, BarrierKind::Unrecognised),
            barrier(other, BarrierKind::Unrecognised),
        ]
        .into_iter()
        .collect();
        assert_eq!(st.barriers_set, want, "a barrier at a grouped span sits at the union");
        let want: BTreeSet<UnkeyedUnit> = [unkeyed(u, "u1"), unkeyed(other, "u2")].into();
        assert_eq!(st.unkeyed_set, want);
        assert_eq!(st.keyless_ents, vec![(0, 12, d7), (20, 30, d8)]);
        assert_eq!(st.elaborated, vec![(0, 12, ka), (20, 30, kb)]);
        assert_eq!(st.member_spans, vec![u, u, other]);
        assert_eq!(st.macro_lookup_spans, [u, other].into());
    }

    /// MF-I2 (FR9): the guard behind the elaborated-type-specifier fix. Equal spans (one
    /// declaration of several units, a tie recorded at its writer's span) and disjoint
    /// or abutting spans pass; a span inside another, or two crossing, fail closed with
    /// the cause named.
    #[test]
    fn member_spans_overlapping_without_being_equal_fail_closed() {
        let ns = [b"legacy".to_vec()];
        for ok in [
            vec![(0, 10, 1), (0, 10, 2), (10, 20, 3)],
            vec![(0, 10, 1), (11, 12, 2), (11, 12, 3), (30, 40, 4)],
            vec![],
        ] {
            assert!(
                check_member_spans(&set(&ok), &BTreeSet::new(), b"/x.h", &ns).is_ok(),
                "{ok:?}"
            );
        }
        for bad in [
            vec![(0, 10, 1), (5, 8, 2)],
            vec![(0, 10, 1), (0, 10, 2), (5, 12, 3)],
            vec![(0, 10, 1), (2, 4, 2), (12, 14, 3)],
            vec![(0, 10, 1), (0, 4, 2)],
        ] {
            let e = check_member_spans(&set(&bad), &BTreeSet::new(), b"/x.h", &ns).unwrap_err();
            assert!(
                e.starts_with("unit_unknown: overlapping_members: in /x.h (namespace legacy), the member spans "),
                "{bad:?}: {e}"
            );
        }
    }

    /// SF-J3 (FR11): with a `foreign_opening` barrier in the opening, members at its span
    /// are exempt (re-check g's `zzg_q1c_inc_close_open`: `Y` at the foreign home 40..95,
    /// `w` at the `#include` 76..95, which then overlaps nothing that is checked);
    /// without one, or for a span at no such barrier, the rule holds. N-K1 (FR12): this
    /// does not cover the `Include` half of the exemption, which no tree reaches (see
    /// `check_member_spans`).
    #[test]
    fn member_spans_at_a_foreign_openings_span_are_exempt() {
        let ns = [b"legacy".to_vec()];
        let b = |v: &[(u64, u64, BarrierKind)]| -> BTreeSet<MemberBarrier> {
            v.iter().map(|&(lo, hi, kind)| MemberBarrier { lo, hi, kind }).collect()
        };
        let members = set(&[(40, 95, 1), (76, 95, 2)]);
        let foreign = b(&[(40, 95, BarrierKind::ForeignOpening), (76, 95, BarrierKind::Include)]);
        assert!(check_member_spans(&members, &foreign, b"/x.h", &ns).is_ok());
        // An `#include` alone (no foreign opening): its span can bound a run.
        let inc = b(&[(76, 95, BarrierKind::Include)]);
        assert!(check_member_spans(&members, &inc, b"/x.h", &ns).is_err());
        // Members at no such span are still checked against each other.
        let inner = set(&[(40, 95, 1), (50, 60, 2), (55, 58, 3)]);
        assert!(check_member_spans(&inner, &foreign, b"/x.h", &ns).is_err());
    }
}
