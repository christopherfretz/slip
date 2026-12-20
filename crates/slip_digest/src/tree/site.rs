//! Rule S of `spec/verify.md` §4.5: a declared change is a site, and a
//! specialisation of the pattern that holds it is compared holed at it
//! (`docs/design/08-transform-api-v1.md` §9.2 "Templated entities", "The
//! place", "Hash by position"; WP-291).
//!
//! [`site_sides`] gives, for each derived `definition` unit asked for, what
//! one image says of it: its specialisation's entity and definition trees,
//! the flat side of the walk of the same image, and the declared sites the
//! definition tree holds, each located by its exact written extent (Kiln's
//! contract: a node of an instantiated body, rebuilt or shared, has the
//! written extent of the pattern node it was made from; Kiln `spec/ast.md`
//! §21.2 "Instantiated expressions", "Lambdas"). Nothing here pairs an
//! instance node with a pattern node: each tree is searched by extent on
//! its own. [`site_place`] decides condition 4 on one image from Kiln's
//! dependence bits and written extents, and [`site_verdict`] is the
//! verdict of conditions 2 and 3 through [`super::edit_verdict`].

use std::collections::BTreeMap;

use slip_kiln::Tokens;
use slip_kiln::kiln::ast::decl::ParamData;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::ids::{DeclId, ExprId, LambdaId};
use slip_kiln::kiln::parse::{ExprExtents, StmtExtents};
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::keys::RuleTable;

use super::build::TreeContext;
use super::extents::pattern_origin;
use super::locate::locate_in_tree;
use super::merkle::{ByteRange, EntityTree, Hole, TreeError};
use super::verdict::{FlatSide, FlatUnits, Image, Mispair, Refusal, Side, Verdict, edit_verdict};
use crate::{Detail, Input, Options, ReadOnly};

/// One declared site in one image's coordinates: an in-force `changed`
/// entry's place (`spec/edits.md` §6.2), the bytes `[lo, hi)` of the file
/// whose subject path is `file`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclaredSite {
    pub file: Vec<u8>,
    pub lo: u32,
    pub hi: u32,
    /// Absolute envelope of the replacements in this pre-image place.
    /// On the post-image the place itself is mapped from the pre-image.
    pub write: (u32, u32),
    /// Another replacement carries this place. It has no post-image site.
    pub carried: bool,
}

/// What one image says of one derived `definition` unit for Rule S.
#[derive(Clone, Debug)]
pub struct SiteSide {
    /// The specialisation's entity tree (its declaration: no site).
    pub entity: EntityTree,
    /// The specialisation's definition tree (its body).
    pub definition: Option<EntityTree>,
    /// The flat side of the specialisation's unit, its definition's inside.
    pub flat: FlatSide,
    /// The declared sites the definition tree holds: the index of each in
    /// the sites given, and its place relative to the tree's base.
    pub held: Vec<(usize, ByteRange)>,
    /// Every place is a smallest written node containing its atomic write.
    minimal: bool,
    /// The display name of the pattern the specialisation is
    /// instantiated from ([`crate::display_name`]): for a person.
    pub template: String,
    /// [`PlaceRefusal::PackQuery`] when the definition's written extent
    /// holds a `sizeof...` or a pack index expression (by Kiln's kind and
    /// written extent, the pattern's own or an instance's). Also refuses
    /// lambdas combined with packs anywhere in this definition.
    pub body: Result<(), PlaceRefusal>,
}

/// Why an image gives no [`SiteSide`] for a key: the finding keeps its
/// place (today's finding).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoSide {
    /// The walk wrote no resolved `definition` unit of this key.
    NotDefinition,
    /// The unit's entity is not instantiated from a pattern.
    NotSpecialisation,
    /// The entity has no definition tree.
    NoTree,
    /// The definition tree holds no declared site.
    NoSite,
    /// A maximal place is carried by another write.
    CarriedPlace,
}

impl NoSide {
    /// Its name in a reason.
    pub fn name(self) -> &'static str {
        match self {
            NoSide::NotDefinition => "not_definition",
            NoSide::NotSpecialisation => "not_specialisation",
            NoSide::NoTree => "no_tree",
            NoSide::NoSite => "no_site",
            NoSide::CarriedPlace => "carried_place",
        }
    }
}

/// Why a site's place refuses condition 4 on one image (`unaligned`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlaceRefusal {
    /// No expression has the site's exact written extent: Kiln gives the
    /// site no expression node (a statement, a list of them, a written
    /// type, part of a token run), or its file is not in the image.
    NoNode,
    /// The site holds an instantiation-dependent expression.
    Dependent,
    /// The site sits under an instantiation-dependent expression before
    /// its full-expression.
    UnderDependent,
    /// The site is in a pack expansion, a fold, or a lambda that one
    /// expands or whose body expands one (Kiln has not stated extents for
    /// lambdas and packs together).
    Pack,
    /// The site is in a generic lambda, or one that captures a pack.
    GenericLambda,
    /// The specialisation's pattern body holds a `sizeof...` or a pack
    /// index: Kiln gives the instantiated forms of those a written extent
    /// that is only a prefix of the pattern's, so no instance extent of
    /// that body is trusted (`unaligned`; Kiln gaps D1 and D2 of WP-291).
    PackQuery,
}

impl PlaceRefusal {
    /// Its name in a reason.
    pub fn name(self) -> &'static str {
        match self {
            PlaceRefusal::NoNode => "no_node",
            PlaceRefusal::Dependent => "dependent",
            PlaceRefusal::UnderDependent => "under_dependent",
            PlaceRefusal::Pack => "pack",
            PlaceRefusal::GenericLambda => "generic_lambda",
            PlaceRefusal::PackQuery => "pack_query",
        }
    }
}

/// Whether an expression kind expands or names a pack.
fn packish(k: ExprKind) -> bool {
    matches!(
        k,
        ExprKind::PackExpansionExpr
            | ExprKind::CXXFoldExpr
            | ExprKind::SizeOfPackExpr
            | ExprKind::PackIndexingExpr
            | ExprKind::SubstNonTypeTemplateParmPackExpr
            | ExprKind::FunctionParmPackExpr
    )
}

/// The file of `input` whose subject path is `path`.
fn file_of(input: &Input<'_>, path: &[u8]) -> Option<FileId> {
    input.sm.file_ids().find(|&f| (input.subject_path)(f) == path)
}

/// Condition 4 of Rule S on one image (`08` §9.2 "Templated entities",
/// "The place"), from Kiln's facts only: the expressions whose written
/// extent is exactly the site's (one or several: a pattern node and the
/// specialisations' rebuilt ones), every expression whose written extent
/// lies inside it, and every expression whose written extent encloses it.
///
/// - Some expression must have the site's exact extent, and none of them
///   or of the expressions inside it may be instantiation-dependent.
/// - The site's full-expression ends at the body of the innermost lambda
///   whose body holds the site (a lambda's body is a function body); every
///   enclosing expression inside that body must be neither
///   instantiation-dependent nor a pack expansion; without such a lambda,
///   every enclosing expression.
/// - Around a lambda that holds the site: no enclosing expression expands
///   a pack, no lambda body on the way holds a pack expansion, and no such
///   lambda is generic or captures a pack (lambdas and packs together are
///   not yet stated by Kiln: `unaligned`).
///
/// An enclosing expression is found by its extent: that over-approximates
/// the ancestors (an expression from a macro may span more), which only
/// refuses more.
///
/// # Errors
///
/// The first refusal of condition 4.
pub fn site_place(
    input: &Input<'_>,
    tokens: Tokens<'_>,
    site: &DeclaredSite,
) -> Result<(), PlaceRefusal> {
    let ast = input.ast;
    let Some(file) = file_of(input, &site.file) else {
        return Err(PlaceRefusal::NoNode);
    };
    let ee = ExprExtents::new(ast, input.sm, tokens.interner(), tokens.lex_options());
    let se = StmtExtents::new(ast, input.sm, tokens.interner(), tokens.lex_options());
    let (lo, hi) = (site.lo, site.hi);
    let mut exact = false;
    // Enclosing expressions: (lo, hi, id).
    let mut around: Vec<(u32, u32, ExprId)> = Vec::new();
    // Pack expressions anywhere in the file, by extent, for the lambda test.
    let mut packs: Vec<(u32, u32)> = Vec::new();
    for i in 1..=ast.exprs.len() {
        let Some(e) = u32::try_from(i).ok().and_then(ExprId::try_new) else {
            continue;
        };
        let Some((in_file, start, end)) = ee.written_range(e) else {
            continue;
        };
        if in_file != file {
            continue;
        }
        let node = ast.exprs.get(e);
        if packish(node.kind()) {
            packs.push((start, end));
        }
        if start == lo && end == hi {
            exact = true;
            if node.is_instantiation_dependent() || packish(node.kind()) {
                return Err(PlaceRefusal::Dependent);
            }
        } else if lo <= start && end <= hi {
            if node.is_instantiation_dependent() || packish(node.kind()) {
                return Err(PlaceRefusal::Dependent);
            }
        } else if start <= lo && hi <= end {
            around.push((start, end, e));
        }
    }
    if !exact {
        return Err(PlaceRefusal::NoNode);
    }
    // The lambdas whose body holds the site, by their body's extent.
    let mut bodies: Vec<(u32, u32)> = Vec::new();
    for &(_, _, e) in &around {
        let node = ast.exprs.get(e);
        if node.kind() != ExprKind::LambdaExpr {
            continue;
        }
        let Some(lambda) =
            LambdaId::try_new(node.a()).filter(|l| l.index() as usize <= ast.exprs.lambdas.len())
        else {
            return Err(PlaceRefusal::NoNode);
        };
        let data = ast.exprs.lambdas.get(lambda);
        // A lambda of a discarded branch leaves a record with no body at
        // its written `[` (Kiln `spec/ast.md` §21.2): it holds nothing.
        let Some(body) = data.body else {
            continue;
        };
        let Some((in_file, start, end)) = se.written_range(body) else {
            return Err(PlaceRefusal::NoNode);
        };
        if in_file != file || !(start <= lo && hi <= end) {
            // The site is in the lambda's captures or parameters: the
            // lambda is an ordinary enclosing expression.
            continue;
        }
        let generic = data.call_op.is_none_or(|op| ast.described_template(op).is_some());
        if generic || data.captures.iter().any(|c| c.ellipsis.is_valid()) {
            return Err(PlaceRefusal::GenericLambda);
        }
        if packs.iter().any(|&(pa, pb)| start <= pa && pb <= end) {
            return Err(PlaceRefusal::Pack);
        }
        bodies.push((start, end));
    }
    // The innermost body holding the site bounds its full-expression.
    let inner = bodies.iter().copied().min_by_key(|&(a, b)| b - a);
    for &(a, b, e) in &around {
        let n = ast.exprs.get(e);
        let inside = inner.is_none_or(|(ia, ib)| ia <= a && b <= ib);
        if inside {
            if packish(n.kind()) {
                return Err(PlaceRefusal::Pack);
            }
            if n.is_instantiation_dependent() {
                return Err(PlaceRefusal::UnderDependent);
            }
        } else if packish(n.kind()) {
            return Err(PlaceRefusal::Pack);
        }
    }
    Ok(())
}

/// Kiln has not guaranteed rebuilt extents for pack queries or for
/// lambdas combined with packs. Index these by written position, including
/// shapes in siblings of the declared expression.
#[derive(Default)]
struct PackHazards {
    queries: Vec<(FileId, u32)>,
    captures_or_parameters: Vec<(FileId, u32)>,
    nested: Vec<(FileId, u32)>,
}

impl PackHazards {
    fn collect(input: &Input<'_>, tokens: Tokens<'_>) -> Self {
        let ast = input.ast;
        let ee = ExprExtents::new(ast, input.sm, tokens.interner(), tokens.lex_options());
        let mut hazards = Self::default();
        let mut ranges = Vec::new();
        // A pack can occur solely in a type, with no expression for the
        // expansion. Kiln still records the name and the declaration it
        // denotes in the pattern, including in an uninstantiated sibling.
        let pack_param = |d| ast.decls.param(d).is_some_and(|p| p.flags & ParamData::PACK != 0);
        for (_, r) in ast.written_refs.iter() {
            if let Some(d) = r.entity
                && (ast.template_parm(d).is_some_and(|p| p.pack) || pack_param(d))
                && let Some((file, lo)) = input.sm.offset_of(input.sm.expansion_loc(r.range.lo))
            {
                ranges.push((file, lo, lo.saturating_add(1), false));
            }
        }
        for e in
            (1..=ast.exprs.len()).filter_map(|i| u32::try_from(i).ok().and_then(ExprId::try_new))
        {
            let node = ast.exprs.get(e);
            let lambda = node.kind() == ExprKind::LambdaExpr;
            if !lambda && !packish(node.kind()) {
                continue;
            }
            let Some((file, lo, hi)) = ee.written_range(e) else { continue };
            if matches!(node.kind(), ExprKind::SizeOfPackExpr | ExprKind::PackIndexingExpr) {
                hazards.queries.push((file, lo));
            }
            if lambda {
                let data = ast.exprs.lambdas.get(LambdaId::try_new(node.a()).expect("lambda id"));
                let own_pack = data
                    .call_op
                    .and_then(|op| ast.described_template(op))
                    .and_then(|t| ast.template_info(t))
                    .is_some_and(|info| {
                        let list = ast.templates.param_list(info.params);
                        ast.lists
                            .iter::<DeclId>(list.params)
                            .any(|p| ast.template_parm(p).is_some_and(|tp| tp.pack))
                    });
                // A non-generic call operator may use the enclosing
                // template's pack, even if its body never names it.
                let parameter_pack = data
                    .call_op
                    .and_then(|op| ast.decls.function(op))
                    .is_some_and(|f| ast.lists.iter::<DeclId>(f.params).any(pack_param));
                if own_pack || parameter_pack || data.captures.iter().any(|c| c.ellipsis.is_valid())
                {
                    hazards.captures_or_parameters.push((file, lo));
                }
            }
            ranges.push((file, lo, hi, lambda));
        }
        // Sweep in start order. Overlap in either direction covers both
        // a fold around a lambda and a pack expression inside a lambda.
        // A macro's imprecise overlap can only refuse more.
        ranges.sort_unstable();
        let mut ends = [None; 2];
        for (file, lo, hi, lambda) in ranges {
            if ends[usize::from(!lambda)].is_some_and(|(f, end)| f == file && lo < end) {
                hazards.nested.push((file, lo));
            }
            let end = &mut ends[usize::from(lambda)];
            *end = (*end).max(Some((file, hi)));
        }
        hazards.queries.sort_unstable();
        hazards.captures_or_parameters.sort_unstable();
        hazards
    }

    fn check(&self, file: FileId, lo: u32, hi: u32) -> Result<(), PlaceRefusal> {
        let holds = |starts: &[(FileId, u32)]| {
            let i = starts.partition_point(|&q| q < (file, lo));
            starts.get(i).is_some_and(|&(f, offset)| f == file && offset < hi)
        };
        if holds(&self.queries) {
            Err(PlaceRefusal::PackQuery)
        } else if holds(&self.captures_or_parameters) {
            Err(PlaceRefusal::GenericLambda)
        } else if holds(&self.nested) {
            Err(PlaceRefusal::Pack)
        } else {
            Ok(())
        }
    }
}

/// A key's entity and owner key, from the walk's units.
struct Wanted {
    entity: DeclId,
    owner: Digest,
    direct: bool,
}

/// The post-image's map to the pre-image for [`site_sides`]: an offset in
/// a file of the post-image (by subject path) to the pre-image's, and the
/// pre side's tree bases (entity, definition) by key.
pub type PostToPre<'a> = (&'a dyn Fn(&[u8], u32) -> u32, &'a BTreeMap<Digest, (u32, u32)>);

/// For each key of `keys` (ascending), what `input` says of it for Rule S:
/// the walk of `input` with no rule (the comparison's), the flat side of
/// the unit's entity, and its trees, with the sites of `sites` (in this
/// image's coordinates) that the definition tree holds.
///
/// `post_to_pre`, on the post-image only: an absolute offset in a file of
/// the post-image (by subject path) mapped to the pre-image through the
/// edit set's offset map, with the pre side's tree bases by key; local
/// declarations' places are then the pre-image's (`08` §9.2 rule 4).
pub fn site_sides(
    input: &Input<'_>,
    tokens: Tokens<'_>,
    keys: &[Digest],
    sites: &[DeclaredSite],
    post_to_pre: Option<PostToPre<'_>>,
) -> Vec<(Digest, Result<SiteSide, NoSide>)> {
    debug_assert!(keys.is_sorted(), "keys ascending");
    let rules = RuleTable::empty();
    let options = Options {
        rules: &rules,
        read_only: ReadOnly::EVERY_FILE,
        existing: &[],
        existing_local: &[],
        existing_openings: &[],
        detail: Detail::None,
        names: false,
        rule_use: false,
        reach_net: false,
        owned_lists: false,
        tokens: &[],
    };
    let image = super::verdict::image_id(input);
    let (flat, wanted) = crate::walk::run_with(input, &options, |_, written, _| {
        let mut wanted: BTreeMap<Digest, Wanted> = BTreeMap::new();
        for u in written {
            let definition = u.operands.is_none()
                && u.resolved()
                    .is_some_and(|r| matches!(r.property, crate::demand::Property::Definition));
            if keys.binary_search(&u.key).is_err() {
                continue;
            }
            let Some(entity) = u.entity else { continue };
            if definition && let Some(owner) = u.owner() {
                wanted.insert(u.key, Wanted { entity, owner, direct: false });
            } else if u.part.is_none() && u.class != slip_model::digests::GroupClass::Derived {
                wanted.insert(u.key, Wanted { entity, owner: u.key, direct: true });
            }
        }
        (FlatUnits::from_written(written, image), wanted)
    });
    let hazards = PackHazards::collect(input, tokens);
    let mut ctx = TreeContext::new(input, tokens, &rules);
    keys.iter()
        .map(|&key| {
            let side = (|| {
                let w = wanted.get(&key).ok_or(NoSide::NotDefinition)?;
                let e = crate::query::entity(input.ast, w.entity);
                if !w.direct && pattern_origin(input.ast, e) == e {
                    return Err(NoSide::NotSpecialisation);
                }
                let (entity, definition) = match post_to_pre {
                    None => (ctx.entity_tree(e), ctx.definition_tree(e)),
                    Some((map, bases)) => {
                        let (pre_entity, pre_definition) =
                            bases.get(&key).copied().unwrap_or_default();
                        let (ent_base, def_base) = ctx.bases(e);
                        let mapped = |base: (Option<FileId>, u32), pre: u32| {
                            let path = base.0.map(|f| (input.subject_path)(f)).unwrap_or_default();
                            move |rel: u32| {
                                map(&path, base.1.saturating_add(rel)).saturating_sub(pre)
                            }
                        };
                        let ent_map = mapped(ent_base, pre_entity);
                        let entity = ctx.entity_tree_mapped(e, &ent_map);
                        let definition = match def_base {
                            Some(b) => {
                                let def_map = mapped(b, pre_definition);
                                ctx.definition_tree_mapped(e, &def_map)
                            }
                            None => None,
                        };
                        (entity, definition)
                    }
                };
                // A direct holder is compared at its entity tree. If it has a
                // separate definition, edit_verdict still checks it flat.
                let definition =
                    if w.direct { None } else { Some(definition.ok_or(NoSide::NoTree)?) };
                let tree = definition.as_ref().unwrap_or(&entity);
                let held = held_sites(input, tree, sites);
                if held.is_empty() {
                    return Err(NoSide::NoSite);
                }
                if held.iter().any(|&(i, _)| sites[i].carried) {
                    return Err(NoSide::CarriedPlace);
                }
                let template = crate::display_name(input.ast, pattern_origin(input.ast, e));
                let body = match (tree.base_file, tree.root.bounds) {
                    (Some(f), Some((lo, hi))) => {
                        let (lo, hi) = (
                            tree.base_offset.saturating_add(lo),
                            tree.base_offset.saturating_add(hi),
                        );
                        hazards.check(f, lo, hi)
                    }
                    _ => Err(PlaceRefusal::NoNode),
                };
                let flat = flat.entity(w.owner);
                let minimal =
                    held.iter().all(|&(i, place)| minimal_place(tree, place, sites[i].write));
                Ok(SiteSide { entity, definition, flat, held, minimal, template, body })
            })();
            (key, side)
        })
        .collect()
}

/// The sites of `sites` that `tree` holds: in its base file and inside its
/// root's bounds, as places relative to its base.
fn held_sites(
    input: &Input<'_>,
    tree: &EntityTree,
    sites: &[DeclaredSite],
) -> Vec<(usize, ByteRange)> {
    let Some(base) = tree.base_file else {
        return Vec::new();
    };
    let path = (input.subject_path)(base);
    let Some((blo, bhi)) = tree.root.bounds else {
        return Vec::new();
    };
    let mut held: Vec<_> = sites
        .iter()
        .enumerate()
        .filter(|(_, s)| s.file == path && s.lo >= tree.base_offset && s.lo < s.hi)
        .map(|(i, s)| (i, ByteRange::new(s.lo - tree.base_offset, s.hi - s.lo)))
        .filter(|(_, r)| blo <= r.offset && r.end() <= bhi)
        .collect();
    // Only an enclosing site in this particular tree can hide an inner
    // one. Keep equal ranges separate so alignment can refuse ties.
    held.sort_unstable_by_key(|(_, r)| (r.offset, std::cmp::Reverse(r.end())));
    let mut outer: Option<ByteRange> = None;
    held.retain(|&(_, r)| {
        if outer.is_some_and(|o| r != o && r.end() <= o.end()) {
            return false;
        }
        outer = Some(r);
        true
    });
    held.sort_unstable_by_key(|&(i, _)| i);
    held
}

/// A larger exact node can conceal a new binding in a neighbouring
/// call even if no other bytes inside it changed. Test the write against
/// the same tree that will be holed. Equal extents retain locate's
/// outermost tie rule. An implicit node or synthetic list is no hole.
fn minimal_place(tree: &EntityTree, place: ByteRange, (lo, hi): (u32, u32)) -> bool {
    let Some(offset) = lo.checked_sub(tree.base_offset) else { return false };
    if lo >= hi || offset < place.offset || hi - tree.base_offset > place.end() {
        return false;
    }
    let write = ByteRange::new(offset, hi - lo);
    if write == place {
        return true;
    }
    let mut stack = vec![&tree.root];
    while let Some(n) = stack.pop() {
        if !super::locate::node_covers(n.extent, n.bounds, write) {
            continue;
        }
        if n.flags.written()
            && !n.flags.synthetic_list()
            && let Some(e) = n.extent
            && e.range() != place
            && place.offset <= e.offset
            && e.end() <= place.end()
            && e.offset <= write.offset
            && write.end() <= e.end()
        {
            return false;
        }
        stack.extend(&n.children);
    }
    true
}

/// Conditions 2 and 3 of Rule S for one key: both sides hold the same
/// sites, each located in the definition tree as one written node of its
/// exact extent (never a run of a list), and [`super::edit_verdict`] of
/// the entity sides (no site; compared whole) with their definition sides
/// (holed at the sites) is [`Verdict::Aligned`]. The verdict refuses when
/// either side's flat unit, a derived unit under it, or its definition's,
/// is indeterminate (condition 3).
pub fn site_verdict(pre: &SiteSide, post: &SiteSide) -> Verdict {
    let sites = |s: &SiteSide| s.held.iter().map(|&(i, _)| i).collect::<Vec<_>>();
    if pre.definition.is_some() != post.definition.is_some()
        || !pre.minimal
        || !post.minimal
        || sites(pre) != sites(post)
    {
        return Verdict::Refused(Refusal::Tree(TreeError::Unaligned));
    }
    for s in [pre, post] {
        for &(_, place) in &s.held {
            match locate_in_tree(s.definition.as_ref().unwrap_or(&s.entity), place) {
                Ok(Hole::Node { .. }) => {}
                Ok(Hole::ListRun { .. }) => {
                    return Verdict::Refused(Refusal::Tree(TreeError::Unaligned));
                }
                Err(e) => return Verdict::Refused(Refusal::Tree(e)),
            }
        }
    }
    let places = |s: &SiteSide| s.held.iter().map(|&(_, r)| r).collect::<Vec<_>>();
    let (pre_places, post_places) = (places(pre), places(post));
    let definition = |s: &SiteSide| s.definition.is_some();
    let pre_def = pre.definition.as_ref().zip(pre.flat.definition()).map(|(tree, flat)| Side {
        image: Image::Tree(tree),
        places: &pre_places,
        flat,
        definition: None,
    });
    let post_def = post.definition.as_ref().zip(post.flat.definition()).map(|(tree, flat)| Side {
        image: Image::Tree(tree),
        places: &post_places,
        flat,
        definition: None,
    });
    if definition(pre) && (pre_def.is_none() || post_def.is_none()) {
        return Verdict::Refused(Refusal::Mispaired(Mispair::Definition));
    }
    let pre_side = Side {
        image: Image::Tree(&pre.entity),
        places: if definition(pre) { &[] } else { &pre_places },
        flat: &pre.flat,
        definition: pre_def.as_ref(),
    };
    let post_side = Side {
        image: Image::Tree(&post.entity),
        places: if definition(post) { &[] } else { &post_places },
        flat: &post.flat,
        definition: post_def.as_ref(),
    };
    edit_verdict(&pre_side, &post_side)
}
