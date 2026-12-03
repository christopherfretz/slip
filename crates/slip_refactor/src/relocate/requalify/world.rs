//! The placement world π (`spec/migrate.md` §11.2; design 195-K §2.2;
//! design 195-Ka §2.5, §6; WP-248 + WP-194 FR6 / K6a).
//!
//! π gives every lexical namespace-scope declaration of the unit its side after
//! the plan: `M` when it sits in an `M` segment of its root opening, `S` when it
//! sits in an `S` segment (a kept opening, an M4-first leading run, an M4-last
//! trailing run, or an M3 wrapped stayer run) or in an unplanned/refused/read-only
//! opening, and `Out` when it is not under the root. Any other declaration takes
//! the side of the namespace-scope declaration that holds it lexically (a member
//! of a class, a local, a hidden friend: its carrier).
//!
//! **RQ-1 / K6a.** π is read ONLY from the ONE writer's [`RootSegments`]
//! recorded on [`MigrateClaimBuilder::segments`], never from the stay set. The
//! stay set gives σ; H (placement honesty) is σ = π for every member of every
//! owned root opening the plan renames or keeps (including nested openings,
//! linkage and `export` blocks), and a member that straddles a segment boundary
//! or breaks σ = π fails the map ([`World::h_violations`]).

use std::collections::{HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::source::{FileId, Loc, SourceManager, Span};
use slip_kiln::sites::{Located, Sites};
use slip_model::edits::{Stance, tiers};
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::Ownership;

use super::super::blocks::{MigrateClaimBuilder, RootSegments, opening_start};
use super::super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key};

/// Bound on every walk up a context chain.
const MAX_CTX: usize = 1024;

/// Bound on every walk up an inclusion chain.
const MAX_INCLUDE_DEPTH: usize = 64;

/// The side of a declaration after the plan (π), or of a unit in the stay set (σ).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// Under the root, in an `M` segment of a planned opening: it moves to `--to`.
    M,
    /// Under the root, in an `S` segment (kept opening or wrap run) or an unplanned opening: it stays.
    S,
    /// Not under the root (or straddling a segment boundary in an H violation).
    Out,
}

impl Side {
    /// The lower-case name used in counters and reports.
    pub fn name(self) -> &'static str {
        match self {
            Side::M => "m",
            Side::S => "s",
            Side::Out => "out",
        }
    }
}

/// What the plan records for a root opening (`MigrateClaimBuilder::segments`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Planned {
    /// Ordered, disjoint segments covering `[body_lo, body_hi)` from the ONE writer.
    Segments(RootSegments),
    /// Unplanned / refused / read-only root: π is `S`, and H is not checked at it
    /// (a refused block is not applied this round).
    Other,
}

/// One break of H: a unit placed by the plan on one side and by the stay set on
/// the other, or straddling a segment boundary (`spec/migrate.md` §11.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HViolation {
    /// The unit's display name (the name a `stay` names it by is not needed: this is
    /// a broken basis, not a refusal).
    pub unit: String,
    /// The member declaration of the root opening that carries it.
    pub decl: DeclId,
    /// The unit's entity (the declaration its key is computed from).
    pub entity: DeclId,
    /// π of the declaration (`Side::Out` when the member straddles a segment boundary).
    pub pi: Side,
    /// σ of its unit.
    pub sigma: Side,
}

/// The placement world of one unit under one plan.
pub struct World<'u> {
    ast: &'u Ast,
    sm: &'u SourceManager,
    /// Every root opening (a `Namespace` declaration whose path is `rule.from`) of
    /// the unit, with the segments the ONE writer recorded for it.
    roots: HashMap<DeclId, Planned>,
    /// Memo of [`World::side_checked`] (`Err(())` when a declaration straddles a
    /// segment boundary).
    memo: HashMap<DeclId, Result<Side, ()>>,
}

impl std::fmt::Debug for World<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World").field("roots", &self.roots.len()).finish_non_exhaustive()
    }
}

impl<'u> World<'u> {
    /// Builds π for `unit` from the ONE writer's [`RootSegments`] recorded on
    /// `builder` (`spec/migrate.md` §11.2; Design 195-Ka §2.5, §6).
    ///
    /// # Errors
    ///
    /// Fails closed when:
    /// - any recorded [`RootSegments`] is malformed (empty, unsorted, overlapping,
    ///   or does not cover `[body_lo, body_hi)`);
    /// - `builder` holds an insertion claim whose `(file, at)` falls in no root
    ///   opening with recorded [`RootSegments`];
    /// - `builder` holds a `replace` anywhere but at the tier-0 name token of a
    ///   root opening with recorded [`RootSegments`].
    pub fn build(
        unit: &Unit<'u>,
        rule: &MigrateRule,
        ownership: &Ownership,
        builder: &MigrateClaimBuilder,
    ) -> Result<World<'u>, String> {
        let ast = unit.ast();
        let sm = unit.sm();
        let old_ident = rule.from.last().ok_or("migrate rule `from` is empty")?.as_slice();
        let sites = Sites::new(unit, ownership);
        let mut ns_cache = NsCache::new(rule);
        let mut roots = HashMap::new();
        let mut placed = HashSet::new();

        for d in ast.decls.ids() {
            if ast.decls.get(d).kind() != DeclKind::Namespace
                || ns_cache.path_with_anon(ast, d) != rule.from
            {
                continue;
            }
            let planned = if let Some(segs) = builder.root_segments(d) {
                validate_segments(segs)?;
                if let Some(ext) = ast.decl_extents.get(d)
                    && let Located::At { file, lo, hi, tier: tiers::T0, macro_site: None } =
                        sites.name_token(ext.name, old_ident)
                {
                    let stances = builder.stances_at(file, lo, hi);
                    if stances.contains(&Stance::Replace) {
                        placed.insert((file, lo, hi));
                    }
                }
                Planned::Segments(segs.clone())
            } else {
                Planned::Other
            };
            roots.insert(d, planned);
        }

        // Every insertion claim (a wrap) MUST be accounted for by a planned root's
        // `RootSegments` (Design 195-Ka §11 `rq_world_insertion_without_segments_fails_build`).
        for (file, at) in builder.insertion_sites() {
            let covered = roots.values().any(|p| {
                matches!(
                    p,
                    Planned::Segments(segs)
                        if segs.file == file && segs.body_lo <= at && at <= segs.body_hi
                )
            });
            if !covered {
                return Err(format!(
                    "requalify world: the plan holds an insertion claim at {}+{at} with no \
                     root segments covering it; π of that wrap cannot be read",
                    sm.file_name(file)
                ));
            }
        }

        // Every `replace` must rename a planned root opening at its tier-0 name token,
        // the only rename π reads; any other (a macro body or argument, a macro
        // invocation, an opening without segments, any future anchor) is a rename π
        // cannot place yet: fail closed (WP-248 FR1 F8, FR2 R1).
        if let Some((file, lo, hi)) = builder.replace_sites().find(|s| !placed.contains(s)) {
            return Err(format!(
                "requalify world: the plan holds a `replace` at {}+{lo}..{hi} that renames no \
                 root opening at a tier-0 name token; π of what it renames is not read",
                sm.file_name(file)
            ));
        }

        Ok(World { ast, sm, roots, memo: HashMap::new() })
    }

    /// π of declaration `d`: the side of the namespace-scope declaration that holds
    /// it lexically, read from the enclosing root opening's [`RootSegments`].
    /// Returns [`Side::Out`] when not under the root (or when the declaration
    /// straddles a segment boundary, which [`World::h_violations`] flags).
    pub fn side(&mut self, d: DeclId) -> Side {
        self.side_checked(d).unwrap_or(Side::Out)
    }

    /// Like [`World::side`], but distinguishes a segment-straddling declaration
    /// (`Err(())`) from `Ok(Side::Out)` so [`World::h_violations`] always reports it.
    fn side_checked(&mut self, d: DeclId) -> Result<Side, ()> {
        if let Some(&s) = self.memo.get(&d) {
            return s;
        }
        let s = self.compute_side(d);
        self.memo.insert(d, s);
        s
    }

    fn compute_side(&self, d: DeclId) -> Result<Side, ()> {
        let ast = self.ast;
        let is_ns = ast.decls.get(d).kind() == DeclKind::Namespace;

        // Walk `lexical_ctx` to find:
        // - `carrier`: for non-namespace decls, the innermost declaration directly inside
        //   a namespace, linkage spec, or export block (so class members, locals, and
        //   hidden friends take their carrier's span);
        // - `opening`: the innermost enclosing `DeclKind::Namespace` (or `d` itself).
        let mut carrier = d;
        let mut opening = None;
        if is_ns {
            opening = Some(d);
        } else {
            let mut cur = d;
            let mut found_carrier = false;
            for _ in 0..MAX_CTX {
                let Some(lex) = ast.decls.lexical_ctx(cur) else { return Ok(Side::Out) };
                match ast.decls.get(lex).kind() {
                    DeclKind::Namespace => {
                        if !found_carrier {
                            carrier = cur;
                        }
                        opening = Some(lex);
                        break;
                    }
                    DeclKind::LinkageSpec | DeclKind::Export => {
                        if !found_carrier {
                            carrier = cur;
                            found_carrier = true;
                        }
                        cur = lex;
                    }
                    DeclKind::TranslationUnit => return Ok(Side::Out),
                    // Class (member, hidden friend's carrier), function (local), enum: go up.
                    _ => cur = lex,
                }
            }
        }

        // Find the root opening on `opening`'s lexical chain.
        let mut root = None;
        let mut cur = opening;
        for _ in 0..MAX_CTX {
            let Some(x) = cur else { return Ok(Side::Out) };
            if self.roots.contains_key(&x) {
                root = Some(x);
                break;
            }
            if ast.decls.get(x).kind() == DeclKind::TranslationUnit {
                return Ok(Side::Out);
            }
            cur = ast.decls.lexical_ctx(x);
        }
        let Some(root) = root else { return Ok(Side::Out) };

        let Planned::Segments(segs) = &self.roots[&root] else {
            return Ok(Side::S);
        };

        // Fast path: a single-segment root (`AllMovers` or `AllStayers`) has one side
        // everywhere, EXCEPT we still verify spans don't fall outside `[body_lo, body_hi]`
        // for straddle safety if multiple segments exist.
        let first_side = segs.segments.first().map_or(Side::S, |s| s.side);
        if is_ns {
            if d == root {
                return Ok(first_side);
            }
            // Nested namespace opening inside `root`: if it shares the root's header
            // (`namespace legacy::sub {`), its opening offset is `< body_lo` -> `first_side`.
            let Some(ext) = ast.decl_extents.get(d) else {
                return Ok(first_side);
            };
            let Some(off) = loc_in_file(self.sm, ext.full.lo, segs.file) else {
                return Ok(first_side);
            };
            if off < segs.body_lo {
                return Ok(first_side);
            }
            return segment_for_span(segs, off, off);
        }

        let Some(ext) = ast.decl_extents.get(carrier) else {
            return Ok(first_side);
        };
        let Some((m_lo, m_hi)) = span_in_file(self.sm, ext.full, segs.file) else {
            // Unmappable synthetic extent: if the root has only one segment, take its
            // side; if multi-segment, fail closed as straddling.
            return if segs.segments.len() == 1 { Ok(first_side) } else { Err(()) };
        };
        segment_for_span(segs, m_lo, m_hi)
    }

    /// The breaks of H (`spec/migrate.md` §11.2; Design 195-Ka §2.5): for every root
    /// opening in an owned file that the plan renames or keeps (`Planned::Segments`),
    /// every member of its subtree (nested openings, linkage and `export` blocks
    /// included; the units of `collect_block_movers`) whose unit's σ differs from
    /// the member's π, or whose extent straddles a segment boundary. σ is read from
    /// the basis (`is_stay`), recorded as consulted.
    ///
    /// # Errors
    ///
    /// A basis part that fails to load.
    pub(in crate::relocate) fn h_violations<L: BasisPartLoader>(
        &mut self,
        unit: &Unit<'_>,
        keys: &mut Keys<'_>,
        basis: &mut BasisLookup<'_, L>,
        file_cache: &mut FileCache<'_>,
    ) -> Result<Vec<HViolation>, String> {
        let ast = self.ast;
        let sm = unit.sm();
        let mut roots: Vec<DeclId> = self
            .roots
            .iter()
            .filter(|&(_, p)| matches!(p, Planned::Segments(_)))
            .map(|(&d, _)| d)
            .collect();
        roots.sort_unstable();
        let mut out = Vec::new();
        for root in roots {
            let Some(ext) = ast.decl_extents.get(root) else { continue };
            let Some((open_file, _)) = opening_start(sm, ext.full) else { continue };
            if !file_cache.is_owned(open_file) {
                continue;
            }
            let mut stack = vec![root];
            while let Some(container) = stack.pop() {
                for member in ast.decls.members(container) {
                    if is_synthetic_or_invalid(ast, member) {
                        continue;
                    }
                    match ast.decls.get(member).kind() {
                        DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                            stack.push(member);
                            continue;
                        }
                        DeclKind::UsingDirective
                        | DeclKind::UsingShadow
                        | DeclKind::StaticAssert
                        | DeclKind::AccessSpec
                        | DeclKind::Empty => continue,
                        _ => {}
                    }
                    let unit_ent = namespace_scope_unit(ast, keys, member);
                    let Some(k) = unit_key(ast, sm, keys, file_cache, unit_ent) else {
                        continue;
                    };
                    let sigma = if basis.is_stay(&k)? { Side::S } else { Side::M };
                    match self.side_checked(member) {
                        Ok(pi) if pi == sigma => {}
                        Ok(pi) => out.push(HViolation {
                            unit: slip_digest::display_name(ast, unit_ent),
                            decl: member,
                            entity: unit_ent,
                            pi,
                            sigma,
                        }),
                        Err(()) => out.push(HViolation {
                            unit: slip_digest::display_name(ast, unit_ent),
                            decl: member,
                            entity: unit_ent,
                            pi: Side::Out,
                            sigma,
                        }),
                    }
                }
            }
        }
        Ok(out)
    }
}

/// Validates that `segs` is non-empty, sorted, disjoint, and covers
/// `[segs.body_lo, segs.body_hi)`.
fn validate_segments(segs: &RootSegments) -> Result<(), String> {
    if segs.segments.is_empty() {
        return Err("requalify world: root segments must not be empty".to_owned());
    }
    if segs.body_lo == segs.body_hi {
        if segs.segments.len() == 1
            && segs.segments[0].lo == segs.body_lo
            && segs.segments[0].hi == segs.body_hi
        {
            return Ok(());
        }
        return Err("requalify world: malformed segments for empty root body".to_owned());
    }
    let mut cursor = segs.body_lo;
    for seg in &segs.segments {
        if seg.lo != cursor || seg.hi <= seg.lo {
            return Err(format!(
                "requalify world: non-contiguous or empty root segment {}..{} (expected start {cursor})",
                seg.lo, seg.hi
            ));
        }
        cursor = seg.hi;
    }
    if cursor != segs.body_hi {
        return Err(format!(
            "requalify world: root segments end at {cursor}, expected body_hi {}",
            segs.body_hi
        ));
    }
    Ok(())
}

/// Finds the unique segment in `segs` containing `[m_lo, m_hi)` (or point
/// `m_lo == m_hi`). Returns `Err(())` if the span straddles a segment boundary
/// or falls outside `[body_lo, body_hi)`.
fn segment_for_span(segs: &RootSegments, m_lo: u64, m_hi: u64) -> Result<Side, ()> {
    for seg in &segs.segments {
        if m_lo < m_hi {
            if seg.lo <= m_lo && m_hi <= seg.hi {
                return Ok(seg.side);
            }
        } else if seg.lo <= m_lo && (m_lo < seg.hi || (seg.lo == seg.hi && m_lo == seg.lo)) {
            return Ok(seg.side);
        }
    }
    Err(())
}

/// Maps `loc` into `target_file` by taking its expansion location and walking
/// `SourceManager::include_loc` up through any enclosing `#include`s.
fn loc_in_file(sm: &SourceManager, loc: Loc, target_file: FileId) -> Option<u64> {
    if !loc.is_valid() {
        return None;
    }
    let mut cur = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    for _ in 0..MAX_INCLUDE_DEPTH {
        let (f, off) = sm.offset_of(cur)?;
        if f == target_file {
            return Some(u64::from(off));
        }
        let inc = sm.include_loc(cur);
        if !inc.is_valid() {
            return None;
        }
        cur = sm.expansion_loc(inc);
    }
    None
}

/// Maps `span` into byte range `(lo, hi)` in `target_file` (handling direct
/// file ranges, macro-expanded spans, and members pulled in by `#include`).
fn span_in_file(sm: &SourceManager, span: Span, target_file: FileId) -> Option<(u64, u64)> {
    if !span.lo.is_valid() || !span.hi.is_valid() {
        return None;
    }
    if let Some((f, lo, hi)) = sm.editable_file_range(span)
        && f == target_file
        && lo <= hi
    {
        return Some((u64::from(lo), u64::from(hi)));
    }
    let lo_loc = if span.lo.is_macro() { sm.expansion_span(span.lo).lo } else { span.lo };
    let hi_loc = if span.hi.is_macro() { sm.expansion_span(span.hi).hi } else { span.hi };
    if let (Some((f1, lo)), Some((f2, hi))) = (sm.offset_of(lo_loc), sm.offset_of(hi_loc))
        && f1 == target_file
        && f2 == target_file
        && lo <= hi
    {
        return Some((u64::from(lo), u64::from(hi)));
    }
    // Member inside an `#include` within `target_file`: walk `include_loc` to the
    // `#include` site in `target_file`.
    let lo = loc_in_file(sm, lo_loc, target_file)?;
    let hi = loc_in_file(sm, hi_loc, target_file)?;
    (lo <= hi).then_some((lo, hi))
}
