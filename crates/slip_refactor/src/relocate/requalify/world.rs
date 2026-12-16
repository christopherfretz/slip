//! The placement world π (`spec/migrate.md` §11.2; design 195-K §2.2; WP-248).
//!
//! π gives every lexical namespace-scope declaration of the unit its side after
//! the plan: `M` when its root opening is renamed by `plan_blocks` and it is in
//! no run the plan wraps (the root's [`RootSegments`], WP-300), `S` when it is
//! in such a run or under the root otherwise, `Out` when it is not under the
//! root. Any other declaration takes the side of the namespace-scope declaration
//! that holds it lexically (a member of a class, a local, a hidden friend: its
//! carrier).
//!
//! **RQ-25** (design 253r3 §5). π is lexical; lookup finds a name in the views
//! of its namespace where its entity is introduced. The side of a *found*
//! declaration is θ ([`World::found_side`]): its π when it is written in an
//! opening of its own namespace, else the θ of the declaration it redeclares
//! (Kiln `Ast::prev`), else its π. θ composes π with three facts Kiln records
//! for every declaration (`lexical_ctx`, `prev`, `enclosing_namespace`); it
//! runs no lookup.
//!
//! **RQ-1.** π is read from the plan's claims (a `replace` at the root opening's
//! name token), never from the stay set. The stay set gives σ; H (placement
//! honesty) is σ = π for every member of every owned root opening the plan
//! renames or keeps, and a unit that breaks it is a broken basis
//! ([`World::h_violations`]; the map fails, [`super::census_unit`]).

use std::collections::{HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::Nns;
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DeclIdentityMoveError, NamespaceRename,
};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_kiln::sites::{Located, Sites};
use slip_model::edits::{Stance, tiers};
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::Ownership;

use super::super::blocks::{
    MigrateClaimBuilder, RootSegments, opening_anchor, opening_file_span, opening_start,
};
use super::super::members::{file_span_offsets, include_offset_in_file};
use super::super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key};

/// Bound on every walk up a context chain.
const MAX_CTX: usize = 1024;

/// The side of a declaration after the plan (π), or of a unit in the stay set (σ).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// Under the root, in an opening the plan renames: it moves to `--to`.
    M,
    /// Under the root, in an opening the plan does not rename: it stays.
    S,
    /// Not under the root.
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

/// What the plan claims at a root opening's name token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Planned {
    /// A `replace`: the opening is renamed (π = `M`).
    Renamed { file: FileId, lo: u64 },
    /// A `keep` and no `replace`: the opening keeps its name (π = `S`).
    Kept,
    /// Neither (a refusal, an uneditable name, a read-only file): π = `S`, and H
    /// is not checked at it (a refused block is not applied this round).
    Other,
}

/// An opening the plan refuses at its anchor (WP-253, §11.3), a root or a nested
/// one: its file's canonical path and the opening's offset there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RefusedRoot {
    /// The canonical path of the file the opening starts in.
    pub path: Vec<u8>,
    /// The offset of the opening's first byte (`opening_start`).
    pub offset: u64,
}

/// One break of H: a unit placed by the plan on one side and by the stay set on
/// the other (`spec/migrate.md` §11.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HViolation {
    /// The unit's display name (the name a `stay` names it by is not needed: this is
    /// a broken basis, not a refusal).
    pub unit: String,
    /// The member declaration of the root opening that carries it.
    pub decl: DeclId,
    /// The unit's entity (the declaration its key is computed from).
    pub entity: DeclId,
    /// π of the declaration.
    pub pi: Side,
    /// σ of its unit.
    pub sigma: Side,
}

/// Transient placement blockers that prevented [`World::identity_move`] from
/// constructing a selective [`DeclIdentityMove`] for this round.
#[derive(Debug, Default)]
pub(super) struct IdentityMoveBlockers {
    /// Entities with written declarations on both `S` and `M`.
    pub(super) entities: HashSet<DeclId>,
    /// Refused openings holding a primary/originating template whose
    /// specialization moved (`SpecializationWithoutTemplate`).
    pub(super) openings: HashSet<DeclId>,
}

impl IdentityMoveBlockers {
    pub(super) fn is_empty(&self) -> bool {
        self.entities.is_empty() && self.openings.is_empty()
    }
}

/// The placement world of one unit under one plan.
pub struct World<'u> {
    ast: &'u Ast,
    /// Every root opening (a `Namespace` declaration whose path is `rule.from`) of
    /// the unit, with what the plan claims at its name token.
    roots: HashMap<DeclId, Planned>,
    /// The openings under the root (root openings and nested ones) at whose anchor
    /// the plan writes a `refuse` (WP-253): their blocks are not applied this
    /// round, so π read in them is not the round's answer. π itself is unchanged.
    refused: HashSet<DeclId>,
    /// The renamed root openings whose runs the plan wraps (WP-300), with their
    /// segments: a declaration in an `S` segment stays.
    wrapped: HashMap<DeclId, RootSegments>,
    sm: &'u SourceManager,
    /// Memo of [`World::side`].
    memo: HashMap<DeclId, Side>,
    /// Memo of [`World::found_side`].
    found_memo: HashMap<DeclId, Option<Side>>,
}

impl std::fmt::Debug for World<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World").field("roots", &self.roots.len()).finish_non_exhaustive()
    }
}

impl<'u> World<'u> {
    /// Builds π for `unit` from the claims `builder` holds (`plan_blocks`' output
    /// for this unit, `spec/migrate.md` §11.2).
    ///
    /// # Errors
    ///
    /// When the plan records segments for a root opening it does not rename, or
    /// malformed ones (not a tiling of the body), or holds an insertion claim in no
    /// renamed root's segments: a wrap π cannot place (WP-300). Likewise when the
    /// plan holds a `replace` anywhere but at the tier-0 name token of a root
    /// opening (a macro body or argument, a macro invocation).
    pub fn build(
        unit: &Unit<'u>,
        rule: &MigrateRule,
        ownership: &Ownership,
        builder: &MigrateClaimBuilder,
    ) -> Result<World<'u>, String> {
        let ast = unit.ast();
        let old_ident = rule.from.last().ok_or("migrate rule `from` is empty")?.as_slice();
        let sites = Sites::new(unit, ownership);
        let mut ns_cache = NsCache::new(rule);
        let mut roots = HashMap::new();
        let mut placed = HashSet::new();
        let refuse_sites: HashSet<(FileId, u64, u64)> = builder.refuse_sites().collect();
        let mut refused = HashSet::new();
        for d in ast.decls.ids() {
            if ast.decls.get(d).kind() != DeclKind::Namespace {
                continue;
            }
            let path = ns_cache.path_with_anon(ast, d);
            if !path.starts_with(&rule.from) {
                continue;
            }
            // The plan's own anchor for a refusal at this opening (`opening_anchor`,
            // the one `plan_blocks` writes a block refusal at, a root's or a nested
            // opening's alike).
            if !refuse_sites.is_empty()
                && let Some(ext) = ast.decl_extents.get(d)
                && let Some((open_file, open_offset)) = opening_start(unit.sm(), ext.full)
            {
                let close = opening_file_span(unit.sm(), ext.full).map(|(_, _, hi)| hi);
                let (file, lo, hi, _, _) =
                    opening_anchor(unit, ext.full.lo, open_file, open_offset, close);
                if refuse_sites.contains(&(file, lo, hi)) {
                    refused.insert(d);
                }
            }
            // A nested opening: refused or not, π is its root's.
            if path.len() != rule.from.len() {
                continue;
            }
            let planned = match ast.decl_extents.get(d) {
                Some(ext) => match sites.name_token(ext.name, old_ident) {
                    Located::At { file, lo, hi, tier: tiers::T0, macro_site: None } => {
                        let stances = builder.stances_at(file, lo, hi);
                        if stances.contains(&Stance::Replace) {
                            placed.insert((file, lo, hi));
                            Planned::Renamed { file, lo }
                        } else if stances.contains(&Stance::Keep) {
                            Planned::Kept
                        } else {
                            Planned::Other
                        }
                    }
                    // Not a tier-0 file token: on `main` the plan never renames such an
                    // opening (it is refused, `macro_body` or `crossing`, §9), so π is
                    // `S`; a `replace` written for it is caught below.
                    Located::At { .. } | Located::Refused { .. } => Planned::Other,
                },
                None => Planned::Other,
            };
            roots.insert(d, planned);
        }
        // Every `replace` must rename a root opening at its tier-0 name token, the
        // only rename π reads; any other (a macro body or argument, a macro
        // invocation, an opening without an extent, any future anchor) is a rename π
        // cannot place yet: fail closed (WP-248 FR1 F8, FR2 R1).
        if let Some((file, lo, hi)) = builder.replace_sites().find(|s| !placed.contains(s)) {
            return Err(format!(
                "requalify world: the plan holds a `replace` at {}+{lo}..{hi} that renames no \
                 root opening at a tier-0 name token; π of what it renames is not read",
                unit.sm().file_name(file)
            ));
        }
        // WP-300: the segments of a root renamed with wraps; every insertion (a wrap
        // half) lies in one of them.
        let mut wrapped = HashMap::new();
        for root in builder.segment_roots() {
            let segs = builder.root_segments(root).expect("a listed root has segments");
            if segs.first_cut.is_none()
                && !matches!(roots.get(&root), Some(Planned::Renamed { .. }))
            {
                return Err(
                    "requalify world: the plan records wrap segments for a root opening it \
                     does not rename"
                        .to_owned(),
                );
            }
            validate_segments(segs)?;
            wrapped.insert(root, segs.clone());
        }
        if let Some((file, at)) = builder.insertion_sites().find(|&(file, at)| {
            !wrapped.values().any(|s| s.file == file && s.body_lo <= at && at <= s.body_hi)
        }) {
            return Err(format!(
                "requalify world: the plan holds an insertion at {}+{at} in no renamed root's \
                 segments; π of that wrap is not read",
                unit.sm().file_name(file)
            ));
        }
        Ok(World {
            ast,
            roots,
            refused,
            wrapped,
            sm: unit.sm(),
            memo: HashMap::new(),
            found_memo: HashMap::new(),
        })
    }

    /// The openings the plan refuses (WP-253): the root openings
    /// (`m4.rq.round.refused_roots`) and the nested ones
    /// (`m4.rq.round.refused_nested`), each sorted, each once.
    pub(in crate::relocate) fn refused_openings(
        &self,
        unit: &Unit<'_>,
        file_cache: &mut FileCache<'_>,
    ) -> (Vec<RefusedRoot>, Vec<RefusedRoot>) {
        let mut roots = Vec::new();
        let mut nested = Vec::new();
        for &d in &self.refused {
            let Some(ext) = self.ast.decl_extents.get(d) else { continue };
            let Some((file, offset)) = opening_start(unit.sm(), ext.full) else { continue };
            let Some(path) = file_cache.path(file) else { continue };
            let r = RefusedRoot { path: path.to_vec(), offset };
            if self.roots.contains_key(&d) { roots.push(r) } else { nested.push(r) }
        }
        for v in [&mut roots, &mut nested] {
            v.sort_unstable();
            v.dedup();
        }
        (roots, nested)
    }

    /// The refused opening that holds `d`, if any (WP-253, §11.3
    /// `contested_refused`, coordinator's ruling 3): the first refused opening
    /// on the lexical chain from the one that holds `d` up to its root, the
    /// root included. The chain runs through linkage and `export` blocks
    /// between openings, as [`World::root_of`] does (WP-253 F2).
    pub(super) fn refused_opening_of(&self, d: DeclId) -> Option<DeclId> {
        if self.refused.is_empty() {
            return None;
        }
        let ast = self.ast;
        let mut cur = self.opening_of(d);
        for _ in 0..MAX_CTX {
            let x = cur?;
            if self.refused.contains(&x) {
                return Some(x);
            }
            if self.roots.contains_key(&x) || ast.decls.get(x).kind() == DeclKind::TranslationUnit {
                return None;
            }
            cur = ast.decls.lexical_ctx(x);
        }
        None
    }

    /// Whether `d` lies under an opening the plan refuses (WP-253).
    pub(in crate::relocate) fn in_refused(&self, d: DeclId) -> bool {
        self.refused_opening_of(d).is_some()
    }

    /// π of the root opening `d` (`None` if `d` is no root opening).
    fn root_side(&self, d: DeclId) -> Option<Side> {
        self.roots
            .get(&d)
            .map(|p| if matches!(p, Planned::Renamed { .. }) { Side::M } else { Side::S })
    }

    /// [`Self::opening_sides`] for a root opening `d` (WP-361): π of the opening,
    /// and, when the plan renames it with wraps, every side a segment of it takes
    /// (a wrapped run reopens the root on `S`). `None` if `d` is no root opening.
    pub(super) fn root_opening_sides(&self, d: DeclId) -> Option<(bool, bool)> {
        let side = self.root_side(d)?;
        let own = (side == Side::S, side == Side::M);
        Some(self.wrapped.get(&d).map_or(own, |segs| {
            segs.segments
                .iter()
                .fold(own, |(s, m), seg| (s || seg.side == Side::S, m || seg.side == Side::M))
        }))
    }

    /// Whether an opening of this view is partitioned by a macro root cut.
    pub(super) fn has_macro_cut_for(&self, view: DeclId) -> bool {
        self.ast.redecls_of(self.ast.primary_context(view)).any(|opening| {
            self.root_of(opening)
                .and_then(|root| self.wrapped.get(&root))
                .is_some_and(|segments| segments.first_cut.is_some())
        })
    }

    /// Kiln WP-5210's prefix rule is valid only when every source opening
    /// this reader sees moves whole. WP-5220 is needed for a partial move.
    pub(super) fn whole_namespace_renamed(&self) -> bool {
        !self.roots.is_empty()
            && self.roots.values().all(|p| matches!(p, Planned::Renamed { .. }))
            && !self.has_wrapped_openings()
            && !self.has_refused_openings()
    }

    /// Encode the planned sides of written entities. A nonempty error
    /// identifies all entities placed on both sides and any refused openings
    /// holding a primary template whose specialization moves. No other failure
    /// justifies delaying a pin.
    pub(super) fn identity_move<'a>(
        &mut self,
        rename: NamespaceRename<'a>,
    ) -> Result<DeclIdentityMove<'a>, IdentityMoveBlockers>
    where
        'u: 'a,
    {
        let ast = self.ast;
        let mut placements = HashMap::new();
        let mut conflicts = HashSet::new();
        for decl in ast.decls.ids() {
            if is_synthetic_or_invalid(ast, decl)
                || ast.decl_extents.get(decl).is_none()
                || !ast
                    .semantic_parent(decl)
                    .is_some_and(|parent| ast.decls.get(parent).kind() == DeclKind::Namespace)
                || ast.in_anonymous_namespace(decl)
                || matches!(
                    ast.decls.get(decl).kind(),
                    DeclKind::Namespace
                        | DeclKind::UsingDirective
                        | DeclKind::StaticAssert
                        | DeclKind::Empty
                        | DeclKind::LinkageSpec
                        | DeclKind::Export
                )
                || ast
                    .spec_info(decl)
                    .is_some_and(|(_, spec)| spec.kind != SpecKind::ExplicitSpecialization)
                || self.root_of(decl).is_none()
            {
                continue;
            }
            let entity = ast.entity_key(ast.described_template(decl).unwrap_or(decl));
            let side = self.compute_side(decl);
            if side == Side::Out {
                return Err(IdentityMoveBlockers::default());
            }
            if placements.insert(entity, side).is_some_and(|old| old != side) {
                conflicts.insert(entity);
            }
        }
        let mut moved = Vec::new();
        let mut retained = Vec::new();
        let mut using_scopes = HashSet::new();
        for (&entity, &side) in &placements {
            if side == Side::M && !conflicts.contains(&entity) {
                moved.push(entity);
                if ast.decls.get(entity).kind() == DeclKind::Using
                    && let Some(q) = ast.using_qualifier(entity)
                    && let Nns::Namespace { ns, .. } = ast.types.nns_view(q)
                {
                    using_scopes.insert(ast.primary_context(ns));
                }
            } else if ast.partial_spec_info(entity).is_some() || ast.spec_info(entity).is_some() {
                retained.push(entity);
            }
        }
        // A shadow's identity includes the namespace of its written
        // qualifier. Selecting it selects the entire subtree, so require
        // a nested namespace with every opening and segment moving.
        for ns in using_scopes {
            if self.root_of(ns).is_some_and(|root| root != ns)
                && ast
                    .redecls_of(ns)
                    .all(|d| !self.in_refused(d) && self.opening_sides(d) == (false, true))
            {
                moved.push(ns);
            }
        }
        moved.sort_unstable();
        retained.sort_unstable();
        if !conflicts.is_empty() {
            let Some(openings) = self.missing_template_openings(rename, &moved, &retained) else {
                return Err(IdentityMoveBlockers::default());
            };
            return Err(IdentityMoveBlockers { entities: conflicts, openings });
        }
        if moved.is_empty() {
            return Err(IdentityMoveBlockers::default());
        }
        match DeclIdentityMove::new(ast, self.sm, rename, &moved, &retained) {
            Ok(plan) => Ok(plan),
            Err(DeclIdentityMoveError::SpecializationWithoutTemplate(_)) => {
                match self.missing_template_openings(rename, &moved, &retained) {
                    Some(openings) if !openings.is_empty() => {
                        Err(IdentityMoveBlockers { entities: HashSet::new(), openings })
                    }
                    _ => Err(IdentityMoveBlockers::default()),
                }
            }
            Err(_) => Err(IdentityMoveBlockers::default()),
        }
    }

    /// Ask Kiln for every moving specialization whose placement owner stays
    /// behind, require that every written declaration of each named owner in
    /// the source namespace sits in a refused opening, and return those
    /// refused openings. Returns `None` if Kiln refuses the query or any named
    /// owner is stayed outside a refused opening.
    fn missing_template_openings(
        &self,
        rename: NamespaceRename<'_>,
        moved: &[DeclId],
        retained: &[DeclId],
    ) -> Option<HashSet<DeclId>> {
        if moved.is_empty() {
            return Some(HashSet::new());
        }
        let ast = self.ast;
        let missing =
            DeclIdentityMove::specializations_without_template(ast, rename, moved, retained)
                .ok()?;
        let mut openings = HashSet::new();
        for (_spec, owner) in missing {
            let mut saw_redecl = false;
            for redecl in ast.redecls_of(owner) {
                if is_synthetic_or_invalid(ast, redecl) || self.root_of(redecl).is_none() {
                    continue;
                }
                saw_redecl = true;
                openings.insert(self.refused_opening_of(redecl)?);
            }
            if !saw_redecl {
                return None;
            }
        }
        Some(openings)
    }

    /// The physical anchor range of a refused opening (same anchor `plan_blocks`
    /// writes its refusal at).
    pub(super) fn opening_anchor_range(
        &self,
        unit: &Unit<'_>,
        opening: DeclId,
    ) -> Option<(FileId, u64, u64)> {
        let extent = self.ast.decl_extents.get(opening)?;
        let (open_file, open_offset) = opening_start(self.sm, extent.full)?;
        let close = opening_file_span(self.sm, extent.full).map(|(_, _, hi)| hi);
        let (file, lo, hi, _, _) =
            opening_anchor(unit, extent.full.lo, open_file, open_offset, close);
        Some((file, lo, hi))
    }

    pub(super) fn has_wrapped_openings(&self) -> bool {
        !self.wrapped.is_empty()
    }

    pub(super) fn has_refused_openings(&self) -> bool {
        !self.refused.is_empty()
    }

    /// The block claim that prevents a split session, when there is exactly
    /// one refused root and its physical anchor is known.
    pub(super) fn split_blocker(&self, unit: &Unit<'_>) -> Option<(FileId, u64, u64)> {
        let root = *self.refused.iter().next()?;
        if self.refused.len() != 1 || !self.roots.contains_key(&root) {
            return None;
        }
        self.opening_anchor_range(unit, root)
    }

    /// Every opening the plan renames, along with its W1 runs when it wraps.
    /// A refused opening leaves the planned partition unknown.
    pub(super) fn retained_openings(&self) -> Option<Vec<(DeclId, Option<&RootSegments>)>> {
        if self.has_refused_openings() {
            return None;
        }
        let openings: Vec<_> = self
            .roots
            .iter()
            .filter(|&(&root, &placement)| {
                matches!(placement, Planned::Renamed { .. }) || self.wrapped.contains_key(&root)
            })
            .map(|(&root, _)| (root, self.wrapped.get(&root)))
            .collect();
        (!openings.is_empty()).then_some(openings)
    }

    /// Selected lexical root openings for Kiln's in-place declarator query.
    /// The query projects whole openings. A wrapped root that contains an
    /// opening of the owning namespace requires a different projection.
    pub(super) fn in_place_openings(&self, owner: DeclId) -> Option<Vec<DeclId>> {
        let mut openings = Vec::new();
        for opening in self.ast.redecls_of(self.ast.primary_context(owner)) {
            let Some(root) = self.root_of(opening) else { continue };
            if self.wrapped.contains_key(&root) || self.in_refused(opening) {
                return None;
            }
            if self.root_side(root) != Some(Side::M) {
                continue;
            }
            openings.push(root);
        }
        openings.sort_unstable();
        openings.dedup();
        Some(openings)
    }

    /// Whether the block plan renames this exact opening at Kiln's certified edit site.
    pub(super) fn renames_at(&self, opening: DeclId, at: Loc) -> bool {
        let Some(Planned::Renamed { file, lo }) = self.roots.get(&opening) else {
            return false;
        };
        self.sm.offset_of(at).is_some_and(|(f, offset)| f == *file && u64::from(offset) == *lo)
    }

    /// π of declaration `d`: the side of the namespace-scope declaration that holds
    /// it lexically. A namespace opening's side is its own; any other declaration's
    /// is that of the opening its lexical context chain (through classes,
    /// functions, enumerations, linkage and `export` blocks) first reaches; then the
    /// root opening on that opening's chain decides. A chain that reaches the
    /// translation unit first, or no root opening, is `Out`.
    pub fn side(&mut self, d: DeclId) -> Side {
        if let Some(&s) = self.memo.get(&d) {
            return s;
        }
        let s = self.compute_side(d);
        self.memo.insert(d, s);
        s
    }

    /// The sides on which the image declares the namespace a namespace opening `d`
    /// opens, as `(S, M)` (WP-300 with U1): π of the opening, and, under a root renamed
    /// with wraps, every side a segment of the root takes inside the opening's text. A
    /// nested opening placed `M` that holds a wrapped run is also opened on `S` by the
    /// wrap's halves (`namespace <from> { namespace <chain> {`), which have no
    /// declaration of their own. Read from the plan's segments and Kiln's extent of the
    /// opening only; an extent Kiln does not give in the root's file answers both
    /// sides (fail closed: a pick between them is then ambiguous). `Out`: neither.
    pub fn opening_sides(&mut self, d: DeclId) -> (bool, bool) {
        let side = self.side(d);
        let own = (side == Side::S, side == Side::M);
        let Some(segs) = self.root_of(d).filter(|&r| r != d).and_then(|r| self.wrapped.get(&r))
        else {
            return own;
        };
        if segs.first_cut.as_ref().is_some_and(|cut| cut.openings.contains(&d)) {
            return (true, true);
        }
        if side == Side::Out {
            return own;
        }
        let span =
            self.ast.decl_extents.get(d).and_then(|ext| file_span_offsets(self.sm, ext.full));
        let Some((_, lo, hi)) = span.filter(|&(f, _, _)| f == segs.file) else {
            return (true, true);
        };
        segs.segments
            .iter()
            .filter(|s| s.lo < hi && lo < s.hi)
            .fold(own, |(s, m), seg| (s || seg.side == Side::S, m || seg.side == Side::M))
    }

    /// θ of found declaration `d` (design 253r3 §5.2, RQ-25): the side lookup
    /// finds its entity on. A namespace, a namespace alias, a using-directive or
    /// a using-shadow is never redeclared outside its namespace: its π. Any
    /// other declaration: [`found_side_chain`] over [`in_own_opening`], Kiln's
    /// `Ast::prev` and π. `None` when the chain passes its bound (the component
    /// is `unseen`, `placement`). Memoised.
    pub fn found_side(&mut self, d: DeclId) -> Option<Side> {
        if let Some(&s) = self.found_memo.get(&d) {
            return s;
        }
        let ast = self.ast;
        let s = match ast.decls.get(d).kind() {
            DeclKind::Namespace
            | DeclKind::NamespaceAlias
            | DeclKind::UsingDirective
            | DeclKind::UsingShadow
            | DeclKind::ConstructorUsingShadow => Some(self.side(d)),
            _ => {
                let this = &*self;
                found_side_chain(
                    d,
                    |x| {
                        in_own_opening(
                            x,
                            |y| ast.decls.lexical_ctx(y),
                            |y| ast.is_transparent(y),
                            |y| {
                                matches!(
                                    ast.decls.get(y).kind(),
                                    DeclKind::Namespace | DeclKind::TranslationUnit
                                )
                            },
                            |y| ast.enclosing_namespace(y),
                        )
                    },
                    |x| ast.prev(x),
                    |x| this.compute_side(x),
                )
            }
        };
        self.found_memo.insert(d, s);
        s
    }

    fn compute_side(&self, d: DeclId) -> Side {
        let Some(r) = self.root_of(d) else { return Side::Out };
        let Some(side) = self.root_side(r) else { return Side::Out };
        match self.wrapped.get(&r) {
            Some(segs) if d != r => self.segment_side(segs, d),
            _ => side,
        }
    }

    /// The side of `d` under a root renamed with wraps (WP-300): that of the segment
    /// holding its carrier, the declaration on its lexical chain written directly in a
    /// namespace opening (a nested opening is its own carrier), at the span its
    /// member row is recorded at (`members.rs`'s `file_span_offsets`). A using-shadow
    /// is written by its using-declaration (Kiln's `shadow_using`), whose span its
    /// unit shares (`members.rs`'s `shadow_units`). Included declarations use
    /// the directive that placed them in this opening. A carrier across a
    /// segment boundary is `Out`, which H reports.
    fn segment_side(&self, segs: &RootSegments, d: DeclId) -> Side {
        let ast = self.ast;
        // Kiln lists implicit variable-template instances among an
        // opening's members. The written pattern locates their segment.
        // Likewise every instance with no text of its own (no `decl_extents`
        // row) for which Kiln records the declaration it was instantiated from
        // (`Ast::instantiated_from`), wherever Kiln lists it: a static data
        // member's out-of-line definition instantiated for a specialisation
        // (listed in that definition's opening), the members of a class
        // template specialisation, a nested class's static member, a hidden
        // friend (WP-389).
        let mut carrier = if ast.decls.get(d).kind() == DeclKind::Var
            && let Some((_, spec)) = ast.spec_info(d)
            && spec.kind == SpecKind::ImplicitInstantiation
        {
            spec.from
        } else if ast.decl_extents.get(d).is_none()
            && let Some(pattern) = ast.instantiated_from(d)
        {
            pattern
        } else {
            ast.shadow_using(d).unwrap_or(d)
        };
        for _ in 0..MAX_CTX {
            let Some(lex) = self.text_ctx(carrier) else { return Side::M };
            if ast.decls.get(carrier).kind() == DeclKind::Namespace
                || ast.decls.get(lex).kind() == DeclKind::Namespace
            {
                break;
            }
            carrier = lex;
        }
        if segs.first_cut.as_ref().is_some_and(|cut| cut.openings.contains(&carrier)) {
            return Side::S;
        }
        let Some(ext) = ast.decl_extents.get(carrier) else { return Side::M };
        let span = if ast.decls.get(carrier).kind() == DeclKind::Namespace {
            opening_start(self.sm, ext.full).map(|(f, lo)| (f, lo, lo))
        } else {
            file_span_offsets(self.sm, ext.full)
        };
        let Some((file, mut lo, mut hi)) = span else { return Side::M };
        if file != segs.file {
            let Some(at) = include_offset_in_file(self.sm, segs.file, ext.full.lo) else {
                return Side::M;
            };
            (lo, hi) = (at, at);
        }
        if hi <= segs.body_lo || segs.body_hi <= lo {
            return Side::M;
        }
        segs.segments
            .iter()
            .find(|s| s.lo <= lo && hi <= s.hi && (lo < s.hi || s.lo == s.hi))
            .map_or(Side::Out, |s| s.side)
    }

    /// The next declaration up the chain π walks from `x`: for a closure type whose
    /// lambda-expression Kiln records in the text of a declaration other than the
    /// closure's context (`Ast::closure_owner`, Kiln spec/ast.md §5.9: a default
    /// argument's parameter, a default template argument's template parameter, a
    /// default member initializer's field, a variable's initializer), that
    /// declaration. Such a closure belongs to namespace or class scope
    /// ([expr.prim.lambda.closure]/2) while its text, and every name written in it,
    /// is the declaration's. Any other declaration: Kiln's lexical context.
    fn text_ctx(&self, x: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        match ast.closure_owner(x) {
            Some(o) if o != ast.closure_owner_default(ast.first(x)) => Some(o),
            _ => ast.decls.lexical_ctx(x),
        }
    }

    /// The root opening whose plan places `d`: the one on the lexical chain of the
    /// opening that holds `d` (`d` itself for an opening), or `None` (`Out`).
    pub(super) fn root_of(&self, d: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        // The root opening on the lexical chain of the opening that holds `d`.
        let mut cur = self.opening_of(d);
        for _ in 0..MAX_CTX {
            let x = cur?;
            if self.roots.contains_key(&x) {
                return Some(x);
            }
            if ast.decls.get(x).kind() == DeclKind::TranslationUnit {
                return None;
            }
            cur = ast.decls.lexical_ctx(x);
        }
        None
    }

    /// The opening that holds `d` lexically (`d` itself for an opening), past
    /// linkage and `export` blocks, classes, functions and enumerations; `None` when
    /// the chain reaches the translation unit first.
    fn opening_of(&self, d: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        if ast.decls.get(d).kind() == DeclKind::Namespace {
            return Some(d);
        }
        let mut cur = d;
        for _ in 0..MAX_CTX {
            let lex = self.text_ctx(cur)?;
            match ast.decls.get(lex).kind() {
                DeclKind::Namespace => return Some(lex),
                DeclKind::TranslationUnit => return None,
                // A linkage or `export` block, a class (a member, a friend's
                // carrier), a function (a local), an enumeration, the declaration
                // whose text holds a closure: go on up.
                _ => cur = lex,
            }
        }
        None
    }

    /// The breaks of H (`spec/migrate.md` §11.2): for every root opening in an
    /// owned file that the plan renames or keeps, every member of its subtree
    /// (nested openings, linkage and `export` blocks included; the units of
    /// `collect_block_movers`) whose unit's σ differs from the member's π. σ is
    /// read from the basis (`is_stay`), recorded as consulted.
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
        let mut roots: Vec<DeclId> =
            self.roots.iter().filter(|&(_, &p)| p != Planned::Other).map(|(&d, _)| d).collect();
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
                    let pi = self.side(member);
                    if pi != sigma {
                        out.push(HViolation {
                            unit: slip_digest::display_name(ast, unit_ent),
                            decl: member,
                            entity: unit_ent,
                            pi,
                            sigma,
                        });
                    }
                }
            }
        }
        Ok(out)
    }
}

/// Whether `segs` tiles `[body_lo, body_hi)` with non-empty segments in order (an
/// empty body: one empty segment).
fn validate_segments(segs: &RootSegments) -> Result<(), String> {
    let bad = |what: &str| Err(format!("requalify world: wrap segments {what}"));
    let Some(first) = segs.segments.first() else { return bad("are empty") };
    if first.lo != segs.body_lo {
        return bad("do not start at the root's body");
    }
    let mut cursor = segs.body_lo;
    for s in &segs.segments {
        if s.lo != cursor || (s.hi <= s.lo && segs.body_lo != segs.body_hi) {
            return bad("are not contiguous");
        }
        cursor = s.hi;
    }
    if cursor != segs.body_hi {
        return bad("do not end at the root's body end");
    }
    Ok(())
}

/// θ's chain rule (design 253r3 §5.2) over three hand-buildable facts: when `d`
/// is written in an opening of its own namespace (`in_context`), its π;
/// else, when it redeclares an earlier declaration (`prev`), θ of that one;
/// else its π. `None` past [`MAX_CTX`] links.
pub(super) fn found_side_chain(
    d: DeclId,
    mut in_context: impl FnMut(DeclId) -> bool,
    mut prev: impl FnMut(DeclId) -> Option<DeclId>,
    mut pi: impl FnMut(DeclId) -> Side,
) -> Option<Side> {
    let mut cur = d;
    for _ in 0..MAX_CTX {
        if in_context(cur) {
            return Some(pi(cur));
        }
        match prev(cur) {
            Some(p) => cur = p,
            None => return Some(pi(cur)),
        }
    }
    None
}

/// Whether `d` is written in an opening of its own namespace (design 253r3
/// §5.2, `in_context`): the first lexical context of `d` that is not
/// transparent (`transparent`: a linkage specification, an `export` block, an
/// unscoped enumeration) is a namespace opening or the translation unit
/// (`opening`) whose namespace is `d`'s (`enclosing_namespace` of both: the
/// primary context, so a reopened namespace's opening counts; comparing the
/// contexts themselves would not).
pub(super) fn in_own_opening(
    d: DeclId,
    lexical_ctx: impl Fn(DeclId) -> Option<DeclId>,
    transparent: impl Fn(DeclId) -> bool,
    opening: impl Fn(DeclId) -> bool,
    enclosing_namespace: impl Fn(DeclId) -> DeclId,
) -> bool {
    let mut l = lexical_ctx(d);
    for _ in 0..MAX_CTX {
        let Some(x) = l else { return false };
        if transparent(x) {
            l = lexical_ctx(x);
            continue;
        }
        return opening(x) && enclosing_namespace(x) == enclosing_namespace(d);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;
    use slip_kiln::{ParseOptions, tree::Tree};
    use slip_model::edits::{Reason, tiers};

    #[test]
    fn wp218_split_session_requires_a_single_refused_root() {
        let scratch = Scratch::in_test_root_or_temp("wp218-blockers").unwrap();
        let tree = Tree::new(
            &scratch,
            "roots",
            &[("a.cpp", b"namespace legacy { int a; }\nnamespace legacy { int b; }\n")],
        )
        .unwrap();
        let observer = tree.observer("a.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let (_, ran) = tree
            .parse(&observer, &options, |unit| {
                let file = unit.main_file().unwrap();
                let input = &unit.inputs()[0];
                let own = Ownership {
                    owned: vec![input.path.clone()],
                    readonly: vec![],
                    rebuilt: vec![],
                };
                let mut builder = MigrateClaimBuilder::new();
                let roots: Vec<_> = unit.ast().namespace_defs().collect();
                assert_eq!(roots.len(), 2);
                for (i, root) in roots.into_iter().enumerate() {
                    let extent = unit.ast().decl_extents.get(root.decl).unwrap();
                    let (open_file, offset) = opening_start(unit.sm(), extent.full).unwrap();
                    let close = opening_file_span(unit.sm(), extent.full).map(|(_, _, hi)| hi);
                    let (at, lo, hi, _, _) =
                        opening_anchor(unit, extent.full.lo, open_file, offset, close);
                    assert_eq!(at, file);
                    builder
                        .push_refuse(
                            file,
                            lo,
                            hi,
                            Reason::StayNotHonoured,
                            vec![],
                            vec![],
                            tiers::T0,
                            None,
                            &|id| (id == file).then(|| input.clone()),
                        )
                        .unwrap();
                    let world = World::build(unit, &rule, &own, &builder).unwrap();
                    assert_eq!(world.split_blocker(unit), (i == 0).then_some((file, lo, hi)));
                }
            })
            .unwrap();
        ran.unwrap();
    }

    /// WP-455 (F2 MA/MB): a moving explicit specialization whose staying
    /// primary template sits outside any refused opening must return an empty
    /// blocker set (no retry), both on the `SpecializationWithoutTemplate`
    /// path (even when another staying primary sits in a refused opening) and
    /// on the placement-conflict path.
    #[test]
    fn wp455_missing_template_outside_refused_opening_rejects_blocker_set() {
        let scratch = Scratch::in_test_root_or_temp("wp455-missing-template").unwrap();
        let ro = b"#pragma once\nnamespace legacy { template <class T> struct B; int shared(); }\n";
        let main_a = b"#include \"dep/ro.h\"\n\
            namespace legacy { template <class T> struct A; }\n\
            namespace legacy {\n\
              template <> struct A<int> { static int v() { return 1; } };\n\
              template <> struct B<int> { static int v() { return 2; } };\n\
            }\n";
        let main_b = b"#include \"dep/ro.h\"\n\
            namespace legacy {\n\
              int shared() { return 1; }\n\
              template <> struct B<int> { static int v() { return 2; } };\n\
            }\n";
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let rename = NamespaceRename { from: &["legacy"], to: &["acme"] };

        for (tag, source, refuse_first_in_main) in
            [("ma", main_a.as_slice(), true), ("mb", main_b.as_slice(), false)]
        {
            let tree = Tree::new(&scratch, tag, &[("dep/ro.h", ro), ("a.cpp", source)]).unwrap();
            let observer = tree.observer("a.cpp", "c++20", &[]);
            let mut options = ParseOptions::default();
            options.pp_record = true;
            options.written = true;
            let (_, ran) = tree
                .parse(&observer, &options, |unit| {
                    let main_file = unit.main_file().unwrap();
                    let inputs = unit.inputs();
                    let main_ref = inputs.iter().find(|f| f.path.ends_with(b"a.cpp")).unwrap();
                    let ro_ref = inputs.iter().find(|f| f.path.ends_with(b"dep/ro.h")).unwrap();
                    let own = Ownership {
                        owned: vec![main_ref.path.clone()],
                        readonly: vec![ro_ref.path.clone()],
                        rebuilt: vec![],
                    };
                    let mut builder = MigrateClaimBuilder::new();
                    let main_roots: Vec<_> = unit
                        .ast()
                        .namespace_defs()
                        .filter(|d| {
                            unit.ast()
                                .decl_extents
                                .get(d.decl)
                                .and_then(|e| opening_start(unit.sm(), e.full))
                                .is_some_and(|(f, _)| f == main_file)
                        })
                        .collect();
                    let rename_idx = usize::from(refuse_first_in_main);
                    if refuse_first_in_main {
                        let ext = unit.ast().decl_extents.get(main_roots[0].decl).unwrap();
                        let (of, off) = opening_start(unit.sm(), ext.full).unwrap();
                        let close = opening_file_span(unit.sm(), ext.full).map(|(_, _, hi)| hi);
                        let (at, lo, hi, _, _) = opening_anchor(unit, ext.full.lo, of, off, close);
                        builder
                            .push_refuse(
                                at,
                                lo,
                                hi,
                                Reason::StayNotHonoured,
                                vec![],
                                vec![],
                                tiers::T0,
                                None,
                                &|id| (id == main_file).then(|| main_ref.clone()),
                            )
                            .unwrap();
                    }
                    let rename_ext =
                        unit.ast().decl_extents.get(main_roots[rename_idx].decl).unwrap();
                    let (rf, rlo) = unit.sm().offset_of(rename_ext.name.lo).unwrap();
                    let (_, rhi) = unit.sm().offset_of(rename_ext.name.hi).unwrap();
                    builder
                        .push_replace(
                            rf,
                            u64::from(rlo),
                            u64::from(rhi),
                            vec![slip_model::Piece::Literal(b"acme".to_vec())],
                            vec![],
                            tiers::T0,
                            None,
                            &|id| (id == main_file).then(|| main_ref.clone()),
                        )
                        .unwrap();
                    let mut world = World::build(unit, &rule, &own, &builder).unwrap();
                    let blockers = world.identity_move(rename).unwrap_err();
                    assert!(
                        blockers.is_empty(),
                        "{tag}: primary outside refused opening must yield empty blockers: {blockers:?}"
                    );
                })
                .unwrap();
            ran.unwrap();
        }
    }

    /// WP-455 (F1): `World::identity_move` asks Kiln's
    /// `DeclIdentityMove::specializations_without_template` for every moving
    /// specialization's staying owner, maps all named owners to their refused
    /// openings (both on the `SpecializationWithoutTemplate` arm and on the
    /// conflict branch), and returns empty blockers when any named owner sits
    /// outside a refused opening.
    #[test]
    fn wp455_specializations_without_template_reports_all_refused_owner_openings() {
        let scratch = Scratch::in_test_root_or_temp("wp455-two-owners").unwrap();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let rename = NamespaceRename { from: &["legacy"], to: &["acme"] };
        let src = b"\
namespace legacy { template<class T> struct A {}; }
namespace legacy { template<class T> struct B {}; }
namespace legacy { int shared(); }
namespace legacy { template<> struct A<int> {}; template<> struct B<int> {}; int shared() { return 1; } }
";
        let tree = Tree::new(&scratch, "two", &[("m.cpp", src)]).unwrap();
        let obs = tree.observer("m.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        for (refuse_b, keep_shared) in [(true, false), (false, false), (true, true)] {
            let (_, ran) = tree
                .parse(&obs, &options, |unit| {
                    let file = unit.main_file().unwrap();
                    let input = &unit.inputs()[0];
                    let own = Ownership {
                        owned: vec![input.path.clone()],
                        readonly: vec![],
                        rebuilt: vec![],
                    };
                    let mut builder = MigrateClaimBuilder::new();
                    let roots: Vec<_> = unit
                        .ast()
                        .namespace_defs()
                        .filter(|op| op.parent == unit.ast().tu)
                        .collect();
                    assert_eq!(roots.len(), 4);
                    let refuse = |builder: &mut MigrateClaimBuilder, decl| {
                        let ext = unit.ast().decl_extents.get(decl).unwrap();
                        let (of, off) = opening_start(unit.sm(), ext.full).unwrap();
                        let close = opening_file_span(unit.sm(), ext.full).map(|(_, _, hi)| hi);
                        let (at, lo, hi, _, _) = opening_anchor(unit, ext.full.lo, of, off, close);
                        builder
                            .push_refuse(
                                at,
                                lo,
                                hi,
                                Reason::StayNotHonoured,
                                vec![],
                                vec![],
                                tiers::T0,
                                None,
                                &|id| (id == file).then(|| input.clone()),
                            )
                            .unwrap();
                    };
                    let rename_opening = |builder: &mut MigrateClaimBuilder, decl| {
                        let ext = unit.ast().decl_extents.get(decl).unwrap();
                        let (rf, rlo) = unit.sm().offset_of(ext.name.lo).unwrap();
                        let (_, rhi) = unit.sm().offset_of(ext.name.hi).unwrap();
                        builder
                            .push_replace(
                                rf,
                                u64::from(rlo),
                                u64::from(rhi),
                                vec![slip_model::Piece::Literal(b"acme".to_vec())],
                                vec![],
                                tiers::T0,
                                None,
                                &|id| (id == file).then(|| input.clone()),
                            )
                            .unwrap();
                    };
                    refuse(&mut builder, roots[0].decl);
                    if refuse_b {
                        refuse(&mut builder, roots[1].decl);
                    }
                    if !keep_shared {
                        rename_opening(&mut builder, roots[2].decl);
                    }
                    rename_opening(&mut builder, roots[3].decl);
                    let mut world = World::build(unit, &rule, &own, &builder).unwrap();
                    let blockers = world.identity_move(rename).unwrap_err();
                    if refuse_b {
                        let want: HashSet<_> = [roots[0].decl, roots[1].decl].into_iter().collect();
                        assert_eq!(blockers.openings, want);
                        assert_eq!(!blockers.entities.is_empty(), keep_shared);
                    } else {
                        assert!(blockers.is_empty(), "owner outside refused opening: {blockers:?}");
                    }
                })
                .unwrap();
            ran.unwrap();
        }
    }

    /// WP-455 (F2 ME/MG): `using_scopes` in `World::identity_move` must never
    /// move a nested namespace with a refused opening (ME) and must never move
    /// the root namespace itself even when a wrapped root has a moving header
    /// (MG).
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "exercises both refused nested opening (ME) and wrapped root (MG) using-qualifiers"
    )]
    fn wp455_using_qualifier_never_selects_refused_or_root_namespace() {
        use super::super::super::blocks::{RootSegment, RootSegments};

        let scratch = Scratch::in_test_root_or_temp("wp455-using-scopes").unwrap();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let rename = NamespaceRename { from: &["legacy"], to: &["acme"] };

        // ME: nested `detail` opening inside a renamed root is refused; its
        // `using detail::g;` must not add `detail` to `moved`.
        let tree_e = Tree::new(
            &scratch,
            "me",
            &[(
                "e.cpp",
                b"namespace legacy {\n  namespace detail { int g(int x) { return x; } }\n  using detail::g;\n}\n",
            )],
        )
        .unwrap();
        let obs_e = tree_e.observer("e.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        let (_, ran_e) = tree_e
            .parse(&obs_e, &options, |unit| {
                let file = unit.main_file().unwrap();
                let input = &unit.inputs()[0];
                let own = Ownership {
                    owned: vec![input.path.clone()],
                    readonly: vec![],
                    rebuilt: vec![],
                };
                let mut builder = MigrateClaimBuilder::new();
                let defs: Vec<_> = unit.ast().namespace_defs().collect();
                let root = defs[0].decl;
                let detail = defs[1].decl;
                let root_ext = unit.ast().decl_extents.get(root).unwrap();
                let (rf, rlo) = unit.sm().offset_of(root_ext.name.lo).unwrap();
                let (_, rhi) = unit.sm().offset_of(root_ext.name.hi).unwrap();
                builder
                    .push_replace(
                        rf,
                        u64::from(rlo),
                        u64::from(rhi),
                        vec![slip_model::Piece::Literal(b"acme".to_vec())],
                        vec![],
                        tiers::T0,
                        None,
                        &|id| (id == file).then(|| input.clone()),
                    )
                    .unwrap();
                let detail_ext = unit.ast().decl_extents.get(detail).unwrap();
                let (df, doff) = opening_start(unit.sm(), detail_ext.full).unwrap();
                let dclose = opening_file_span(unit.sm(), detail_ext.full).map(|(_, _, hi)| hi);
                let (dat, dlo, dhi, _, _) =
                    opening_anchor(unit, detail_ext.full.lo, df, doff, dclose);
                builder
                    .push_refuse(
                        dat,
                        dlo,
                        dhi,
                        Reason::MacroBody,
                        vec![],
                        vec![],
                        tiers::T0,
                        None,
                        &|id| (id == file).then(|| input.clone()),
                    )
                    .unwrap();
                let mut world = World::build(unit, &rule, &own, &builder).unwrap();
                let plan = world.identity_move(rename).unwrap();
                let unmoved =
                    DeclIdentityMove::new(unit.ast(), unit.sm(), rename, &[], &[]).unwrap();
                assert_eq!(
                    plan.entity_key(detail).unwrap(),
                    unmoved.entity_key(detail).unwrap(),
                    "refused nested namespace must not be added to moved"
                );
            })
            .unwrap();
        ran_e.unwrap();

        // MG: wrapped root opening has `opening_sides(root) == (false, true)`
        // and contains a staying member alongside `using legacy::moved_fn;`.
        // Selecting the root namespace itself would illegally move `stayed`.
        let tree_g = Tree::new(
            &scratch,
            "mg",
            &[(
                "g.cpp",
                b"namespace legacy {\n  int stayed() { return 1; }\n  int moved_fn() { return 2; }\n  namespace sub { using legacy::moved_fn; }\n}\n",
            )],
        )
        .unwrap();
        let obs_g = tree_g.observer("g.cpp", "c++20", &[]);
        let (_, ran_g) = tree_g
            .parse(&obs_g, &options, |unit| {
                let file = unit.main_file().unwrap();
                let input = &unit.inputs()[0];
                let own = Ownership {
                    owned: vec![input.path.clone()],
                    readonly: vec![],
                    rebuilt: vec![],
                };
                let mut builder = MigrateClaimBuilder::new();
                let ast = unit.ast();
                let root = ast.namespace_defs().next().unwrap().decl;
                let root_ext = ast.decl_extents.get(root).unwrap();
                let (rf, rlo) = unit.sm().offset_of(root_ext.name.lo).unwrap();
                let (_, rhi) = unit.sm().offset_of(root_ext.name.hi).unwrap();
                builder
                    .push_replace(
                        rf,
                        u64::from(rlo),
                        u64::from(rhi),
                        vec![slip_model::Piece::Literal(b"acme".to_vec())],
                        vec![],
                        tiers::T0,
                        None,
                        &|id| (id == file).then(|| input.clone()),
                    )
                    .unwrap();
                let stayed = ast.decls.members(root).next().unwrap();
                let stayed_ext = ast.decl_extents.get(stayed).unwrap().full;
                let (_, body_lo, body_hi) = opening_file_span(unit.sm(), root_ext.full).unwrap();
                let (_, slo) = unit.sm().offset_of(stayed_ext.lo).unwrap();
                let (_, shi) = unit.sm().offset_of(stayed_ext.hi).unwrap();
                let (slo, shi) = (u64::from(slo), u64::from(shi));
                builder.set_root_segments(
                    root,
                    RootSegments {
                        file,
                        body_lo,
                        body_hi,
                        segments: vec![
                            RootSegment { lo: body_lo, hi: slo, side: Side::M },
                            RootSegment { lo: slo, hi: shi, side: Side::S },
                            RootSegment { lo: shi, hi: body_hi, side: Side::M },
                        ],
                        wraps: vec![],
                        first_cut: None,
                    },
                );
                let mut world = World::build(unit, &rule, &own, &builder).unwrap();
                let plan = world.identity_move(rename).unwrap();
                let unmoved = DeclIdentityMove::new(ast, unit.sm(), rename, &[], &[]).unwrap();
                assert_eq!(
                    plan.entity_key(stayed).unwrap(),
                    unmoved.entity_key(stayed).unwrap(),
                    "root namespace must never enter moved and sweep staying members"
                );
            })
            .unwrap();
        ran_g.unwrap();
    }
}
