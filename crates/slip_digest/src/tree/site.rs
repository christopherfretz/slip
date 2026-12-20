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

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Tokens;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::ids::{DeclId, ExprId, LambdaId};
use slip_kiln::kiln::ast::types::TypeView;
use slip_kiln::kiln::parse::{ExprExtents, StmtExtents};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::keys::RuleTable;

use super::build::{TreeContext, children_bounds_of};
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
}

/// What one image says of one derived `definition` unit for Rule S.
#[derive(Clone, Debug)]
pub struct SiteSide {
    /// The specialisation's entity tree (its declaration: no site).
    pub entity: EntityTree,
    /// The specialisation's definition tree (its body).
    pub definition: EntityTree,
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
    /// Condition 4 over the whole definition, including siblings of the site.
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
}

impl NoSide {
    /// Its name in a reason.
    pub fn name(self) -> &'static str {
        match self {
            NoSide::NotDefinition => "not_definition",
            NoSide::NotSpecialisation => "not_specialisation",
            NoSide::NoTree => "no_tree",
            NoSide::NoSite => "no_site",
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
    /// A pack is declared or named in the definition, or cannot be placed.
    Pack,
    /// The site is inside the body of a generic lambda.
    GenericLambda,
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
        }
    }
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
///   enclosing expression inside that body must be independent. Without
///   such a lambda this applies to every enclosing expression.
/// - No generic lambda body holds the site. The separate definition-wide
///   pack check is recorded in [`SiteSide::body`].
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
        if start == lo && end == hi {
            exact = true;
            if node.is_instantiation_dependent() {
                return Err(PlaceRefusal::Dependent);
            }
        } else if lo <= start && end <= hi {
            if node.is_instantiation_dependent() {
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
        if generic {
            return Err(PlaceRefusal::GenericLambda);
        }
        bodies.push((start, end));
    }
    // The innermost body holding the site bounds its full-expression.
    let inner = bodies.iter().copied().min_by_key(|&(a, b)| b - a);
    for &(a, b, e) in &around {
        let n = ast.exprs.get(e);
        let inside = inner.is_none_or(|(ia, ib)| ia <= a && b <= ib);
        if inside && n.is_instantiation_dependent() {
            return Err(PlaceRefusal::UnderDependent);
        }
    }
    Ok(())
}

/// Kiln's pack model, including packs named only in types.
fn is_pack(ast: &Ast, d: DeclId) -> bool {
    ast.template_parm(d).is_some_and(|p| p.pack)
        || ast
            .decls
            .get(d)
            .ty()
            .is_some_and(|t| matches!(ast.types.view(t.ty()), TypeView::PackExpansion { .. }))
}

/// The two tables are read once per image. A declaration is a point,
/// a written reference a range. An unplaceable pack prevents a proof
/// for every definition on this image.
struct PackPositions(Vec<(FileId, u32, u32)>);

impl PackPositions {
    fn collect(
        ast: &Ast,
        sm: &SourceManager,
        position: impl Fn(Loc) -> Option<(FileId, u32)>,
    ) -> Option<Self> {
        let mut rows = Vec::new();
        let mut entries = BTreeSet::new();
        // M1. Unnamed declarations also have a start.
        for d in ast.decls.ids().filter(|&d| is_pack(ast, d)) {
            let loc = ast.decl_extent(d).map_or_else(|| ast.decls.get(d).loc(), |e| e.own.lo);
            let loc = sm.expansion_loc(loc);
            let (file, at) = position(loc)?;
            rows.push((file, at, at));
            Self::include_points(sm, loc, &mut entries, &mut rows)?;
        }
        // M2. A macro name is positioned at its expansion.
        for (_, r) in ast.written_refs.iter() {
            if r.entity.is_some_and(|d| is_pack(ast, d)) {
                let start = sm.expansion_loc(r.range.lo);
                let end = sm.expansion_loc(r.range.hi);
                let (file, lo) = position(start)?;
                let (end_file, hi) = position(end)?;
                if file != end_file || hi < lo || sm.loc_in_range_of(start, hi)? != end {
                    return None;
                }
                rows.push((file, lo, hi));
                Self::include_points(sm, start, &mut entries, &mut rows)?;
            }
        }
        rows.sort_unstable();
        Some(Self(rows))
    }

    /// An included row also occurs at the directive in each ancestor.
    /// Distinguish inclusions of the same buffer by their entry locations.
    /// An earlier visit already recorded the rest of this exact chain.
    fn include_points(
        sm: &SourceManager,
        mut loc: Loc,
        entries: &mut BTreeSet<Loc>,
        rows: &mut Vec<(FileId, u32, u32)>,
    ) -> Option<()> {
        loop {
            let entry = sm.loc_in_range_of(loc, 0)?;
            if !entries.insert(entry) {
                return Some(());
            }
            let parent = sm.expansion_loc(sm.include_loc(loc));
            if !parent.is_valid() {
                // Only the buffer's own range is a root. An inclusion
                // range without its entering location cannot be placed.
                let (file, _) = sm.offset_of(loc)?;
                return (entry == sm.loc(file, 0)).then_some(());
            }
            let (file, at) = sm.offset_of(parent)?;
            rows.push((file, at, at));
            loc = parent;
        }
    }

    fn pack_free(packs: Option<&Self>, file: FileId, lo: u32, hi: u32) -> bool {
        let Some(Self(rows)) = packs else { return false };
        let start = rows.partition_point(|&(f, a, _)| (f, a) < (file, lo));
        !rows[start..]
            .iter()
            .take_while(|&&(f, a, _)| f == file && a < hi)
            .any(|&(_, _, b)| b <= hi)
    }
}

/// A key's entity and owner key, from the walk's units.
struct Wanted {
    entity: DeclId,
    owner: Digest,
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
            if !definition || keys.binary_search(&u.key).is_err() {
                continue;
            }
            if let (Some(entity), Some(owner)) = (u.entity, u.owner()) {
                wanted.insert(u.key, Wanted { entity, owner });
            }
        }
        (FlatUnits::from_written(written, image), wanted)
    });
    let packs = PackPositions::collect(input.ast, input.sm, |loc| input.sm.offset_of(loc));
    let mut ctx = TreeContext::new(input, tokens, &rules);
    keys.iter()
        .map(|&key| {
            let side = (|| {
                let w = wanted.get(&key).ok_or(NoSide::NotDefinition)?;
                let e = crate::query::entity(input.ast, w.entity);
                if pattern_origin(input.ast, e) == e {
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
                let definition = definition.ok_or(NoSide::NoTree)?;
                let held = held_sites(input, &definition, sites);
                if held.is_empty() {
                    return Err(NoSide::NoSite);
                }
                let template = crate::display_name(input.ast, pattern_origin(input.ast, e));
                // The root itself can span the whole template declaration.
                // Only its children enter the definition being holed.
                let bounds = children_bounds_of(&definition.root.children);
                let body = match (definition.base_file, bounds) {
                    (Some(f), Some((lo, hi))) => {
                        let (lo, hi) = (
                            definition.base_offset.saturating_add(lo),
                            definition.base_offset.saturating_add(hi),
                        );
                        if PackPositions::pack_free(packs.as_ref(), f, lo, hi) {
                            Ok(())
                        } else {
                            Err(PlaceRefusal::Pack)
                        }
                    }
                    _ => Err(PlaceRefusal::NoNode),
                };
                let flat = flat.entity(w.owner);
                let minimal = held
                    .iter()
                    .all(|&(i, place)| minimal_place(&definition, place, sites[i].write));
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
    sites
        .iter()
        .enumerate()
        .filter(|(_, s)| s.file == path && s.lo >= tree.base_offset && s.lo < s.hi)
        .map(|(i, s)| (i, ByteRange::new(s.lo - tree.base_offset, s.hi - s.lo)))
        .filter(|(_, r)| blo <= r.offset && r.end() <= bhi)
        .collect()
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
    if !pre.minimal || !post.minimal || sites(pre) != sites(post) {
        return Verdict::Refused(Refusal::Tree(TreeError::Unaligned));
    }
    for s in [pre, post] {
        for &(_, place) in &s.held {
            match locate_in_tree(&s.definition, place) {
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
    let (Some(pre_def_flat), Some(post_def_flat)) = (pre.flat.definition(), post.flat.definition())
    else {
        return Verdict::Refused(Refusal::Mispaired(Mispair::Definition));
    };
    let pre_def = Side {
        image: Image::Tree(&pre.definition),
        places: &pre_places,
        flat: pre_def_flat,
        definition: None,
    };
    let post_def = Side {
        image: Image::Tree(&post.definition),
        places: &post_places,
        flat: post_def_flat,
        definition: None,
    };
    let pre_side = Side {
        image: Image::Tree(&pre.entity),
        places: &[],
        flat: &pre.flat,
        definition: Some(&pre_def),
    };
    let post_side = Side {
        image: Image::Tree(&post.entity),
        places: &[],
        flat: &post.flat,
        definition: Some(&post_def),
    };
    edit_verdict(&pre_side, &post_side)
}

#[cfg(test)]
mod tests {
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    use super::PackPositions;

    #[test]
    fn wp291_a_missing_include_point_is_not_a_root() {
        use slip_kiln::kiln::source::Loc;
        let snippet = Snippet {
            files: &[("main.cpp", "int x;")],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            let orphan = p.sm.add_inclusion(p.main_file, Loc::INVALID).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            let mut rows = Vec::new();
            assert!(PackPositions::include_points(p.sm, orphan, &mut seen, &mut rows).is_none());
        })
        .expect("parse");
    }

    // A valid parse normally supplies both positions. Withhold each in
    // turn to exercise the fail-closed case independently for M1 and M2.
    #[test]
    fn wp291_an_unplaceable_declaration_or_name_blocks_every_definition() {
        let source = "template<class... T> int f(int x) { return sizeof...(T); }";
        let snippet = Snippet {
            files: &[("main.cpp", source)],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0);
            let position = |loc| p.sm.offset_of(p.sm.expansion_loc(loc));
            let all = PackPositions::collect(p.ast, p.sm, position).expect("positioned pack");
            let &[(file, decl, _), (_, name, end)] = all.0.as_slice() else {
                panic!("expected one declaration and one reference, got {:?}", all.0);
            };
            assert!(PackPositions::pack_free(Some(&all), file, decl + 1, name));
            assert!(!PackPositions::pack_free(Some(&all), file, decl, decl + 1));
            assert!(!PackPositions::pack_free(Some(&all), file, name, end));
            for missing in [decl, name, end] {
                let partial = PackPositions::collect(p.ast, p.sm, |loc| {
                    position(loc).filter(|&(_, at)| at != missing)
                });
                assert!(!PackPositions::pack_free(partial.as_ref(), file, decl + 1, name));
            }
        })
        .expect("parse");
    }
}
