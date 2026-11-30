//! Unit tests of WP-185 fix round 2 that need crate-private parts of the
//! tree: synthetic trees built with `finalize_tree_node`, the decode limits,
//! and the summary work counter (`super::tick`).

#![allow(clippy::unwrap_used, clippy::cast_possible_truncation, reason = "unit tests")]

use slip_model::Digest;

use super::merkle::{
    AuthChildren, auth_leaf_hash, auth_node_hash, finalize_tree_node, merkle_summary,
};
use super::wire::{LIMITS, Limits, decode_limited};
use super::{
    ByteRange, EntityTree, Hole, MAX_DECODE_DEPTH, MerkleT, NodeFlags, RelExtent, Sl2, Spine,
    SpineBody, SpineMerkle, SpineNode, TreeError, TreeNode, check, holed_at_places,
    holed_from_spine, locate_in_spine, locate_in_tree, spine, take_work,
};

const W: NodeFlags = NodeFlags(NodeFlags::WRITTEN);

/// The identity of a hand-built tree.
const ID0: (super::TreeIdent, Digest) =
    (super::TreeIdent { owner: None, kind: super::TreeKind::Entity }, Digest([0; 32]));

fn ext(lo: u32, hi: u32) -> RelExtent {
    RelExtent { offset: lo, len: hi - lo, macro_expanded: false, scanned: false }
}

fn node(
    seed: u8,
    flags: NodeFlags,
    extent: Option<RelExtent>,
    children: Vec<TreeNode>,
) -> TreeNode {
    finalize_tree_node(Digest([seed; 32]), flags, extent, None, children)
}

fn entity(root: TreeNode) -> EntityTree {
    EntityTree::new(root, None, 0, ID0, None)
}

/// Runs `f` on a thread with a stack of `mib` MiB.
fn on_stack<R: Send>(mib: usize, f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(mib << 20)
            .spawn_scoped(s, f)
            .unwrap()
            .join()
            .unwrap()
    })
}

/// A chain of `d` levels: level `k` is a node over `[s k, w - s k)` whose
/// children are `leaves` one-byte leaves at `s k + i` and then level `k + 1`
/// (`s = leaves + 2`). The innermost level has only its leaves. The place
/// `innermost(d, leaves)` (its first leaf) needs every level expanded.
fn chain(d: u32, leaves: u32) -> EntityTree {
    let s = leaves + 2;
    let w = 2 * s * d + 2 * s;
    let mut inner: Option<TreeNode> = None;
    for k in (0..d).rev() {
        let mut children: Vec<TreeNode> = (0..leaves)
            .map(|i| node(1, W, Some(ext(s * k + i, s * k + i + 1)), Vec::new()))
            .collect();
        children.extend(inner.take());
        inner = Some(node(2, W, Some(ext(s * k, w - s * k)), children));
    }
    entity(inner.unwrap())
}

fn innermost(d: u32, leaves: u32) -> ByteRange {
    ByteRange::new((leaves + 2) * (d - 1), 1)
}

fn round_trip(t: &EntityTree, places: &[ByteRange]) -> Spine {
    let sp = spine(t, places).unwrap();
    let bytes = sp.encode();
    let d = Spine::decode(&bytes)
        .unwrap_or_else(|e| panic!("spine() emitted an undecodable spine: {e}"));
    assert_eq!(d.encode(), bytes);
    assert_eq!(check(&d, t.t_root, t.a_root), Ok(()));
    assert_eq!(holed_from_spine(&d, t.t_root, t.a_root, places), holed_at_places(t, places));
    for &p in places {
        assert_eq!(locate_in_spine(&d, p), locate_in_tree(t, p));
    }
    d
}

// ---------------------------------------------------------------------------
// SF-A: `spine()` never emits a spine its own decoder refuses.

/// Fourteen leaves per level: the pruned spine (6 decode levels per level:
/// the node, 4 branches, the leaf) is smaller than the full tree, so it is
/// preferred while it fits. Past 10,922 levels it does not fit and the full
/// tree (one decode level per level, 15 nodes per level) is emitted instead.
/// On an 8 MiB thread.
#[test]
fn sf_a_pruned_past_its_depth_falls_back_to_the_full_tree() {
    on_stack(8, || {
        let t = chain(2_000, 14);
        let sp = round_trip(&t, &[innermost(2_000, 14)]);
        assert!(!sp.is_full_tree(), "2,000 levels: the pruned spine fits and is smaller");

        let t = chain(12_000, 14);
        let sp = round_trip(&t, &[innermost(12_000, 14)]);
        assert!(sp.is_full_tree(), "12,000 levels: only the full tree decodes");
    });
}

/// One leaf per level: the full tree reaches the leaf at depth `d`. At
/// `MAX_DECODE_DEPTH` levels it decodes; one more and no spine decodes, so
/// `spine()` names the limit. On an 8 MiB thread.
#[test]
fn sf_a_no_decodable_spine_is_a_named_error() {
    on_stack(8, || {
        let d = MAX_DECODE_DEPTH as u32;
        let t = chain(d, 1);
        let sp = round_trip(&t, &[innermost(d, 1)]);
        assert!(sp.is_full_tree());

        let t = chain(d + 1, 1);
        assert_eq!(
            spine(&t, &[innermost(d + 1, 1)]).map(|_| ()),
            Err(TreeError::SpineLimit("entity tree deeper than MAX_DECODE_DEPTH"))
        );
        // No place: the root's children are one pruned block, which fits.
        let sp = spine(&t, &[]).unwrap();
        assert!(Spine::decode(&sp.encode()).is_ok());
    });
}

// ---------------------------------------------------------------------------
// SF-B: summary work is linear.

/// A list of `k` one-byte children at even offsets.
fn wide_list(k: u32) -> EntityTree {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST);
    let children =
        (0..k).map(|i| node(3, W, Some(ext(2 * i + 1, 2 * i + 2)), Vec::new())).collect();
    entity(node(4, list, Some(ext(0, 2 * k + 1)), children))
}

#[test]
fn sf_b_spine_build_computes_each_summary_once() {
    let k = 4_096u32;
    let t = wide_list(k);
    for step in [1u32, 8, 512] {
        let places: Vec<ByteRange> =
            (0..k).step_by(step as usize).map(|i| ByteRange::new(2 * i + 1, 1)).collect();
        let _ = take_work();
        let sp = spine(&t, &places).unwrap();
        let work = take_work();
        // One summary per range of the split (2k - 1) and the few the
        // fallback size comparison does not need: never `k log k`.
        assert!(
            work <= 3 * k as usize,
            "{} places: {work} summaries for {k} children",
            places.len()
        );
        drop(sp);
    }
}

#[test]
fn sf_b_locate_in_spine_visits_each_entry_a_bounded_number_of_times() {
    // 600 levels of 30 leaves: a pruned spine of about 6 entries per level.
    let (d, leaves) = (600u32, 30u32);
    let t = chain(d, leaves);
    let place = innermost(d, leaves);
    let sp = spine(&t, &[place]).unwrap();
    assert!(!sp.is_full_tree());
    let SpineBody::Pruned(root) = &sp.body else { unreachable!() };
    let mut entries = 0usize;
    let mut stack: Vec<&SpineMerkle> = Vec::new();
    let mut nodes: Vec<&SpineNode> = vec![root];
    while let Some(n) = nodes.pop() {
        entries += 1;
        stack.extend(n.children.as_deref());
        while let Some(m) = stack.pop() {
            entries += 1;
            match m {
                SpineMerkle::Branch { left, right } => {
                    stack.push(left);
                    stack.push(right);
                }
                SpineMerkle::Leaf(c) => nodes.push(c),
                SpineMerkle::Pruned { .. } => {}
            }
        }
    }
    let _ = take_work();
    let hole = locate_in_spine(&sp, place).unwrap();
    let work = take_work();
    assert!(matches!(hole, Hole::Node { .. }));
    // The index summarises each entry once; nothing is re-walked per level.
    assert!(work <= 2 * entries, "locate did {work} units of work over {entries} entries");
    let _ = take_work();
    let _ = holed_from_spine(&sp, t.t_root, t.a_root, &[place]).unwrap();
    let work = take_work();
    assert!(
        work <= 4 * entries,
        "holed_from_spine did {work} units of work over {entries} entries"
    );
}

// ---------------------------------------------------------------------------
// List runs read from a pruned block (found in fix round 2): the tree's run
// is bounded by the first and last children it touches by their own extent,
// so a many-leaf `Pruned` block cannot end it, and a `Pruned` block's
// bounds cannot stand for its first leaf's extent.

fn arg_list(children: Vec<TreeNode>, lo: u32, hi: u32) -> EntityTree {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
    let l = node(5, list, Some(ext(lo, hi)), children);
    entity(node(6, W, Some(ext(0, 40)), vec![l]))
}

/// A spine whose root and list are expanded but whose list's children are
/// one pruned block (honest content; `check` accepts it).
fn list_children_pruned(t: &EntityTree) -> Spine {
    let l = &t.root.children[0];
    let s = merkle_summary(&l.children, true);
    let pruned = SpineMerkle::Pruned {
        count: l.children.len() as u32,
        t: s.t,
        a: s.a,
        bounds: s.bounds,
        any_unknown: s.any_unknown,
    };
    let list = SpineNode {
        shallow: l.shallow,
        flags: l.flags,
        extent: l.extent,
        expr_info: None,
        child_count: l.children.len() as u32,
        children: Some(Box::new(pruned)),
    };
    let root = SpineNode {
        shallow: t.root.shallow,
        flags: t.root.flags,
        extent: t.root.extent,
        expr_info: None,
        child_count: 1,
        children: Some(Box::new(SpineMerkle::Leaf(Box::new(list)))),
    };
    Spine { places: Vec::new(), ident: t.ident, body: SpineBody::Pruned(root) }
}

#[test]
fn list_run_ends_read_from_a_pruned_block_are_refused() {
    // `fd(1)` of `int fd(int x = 1, int y = 1)`: `(1)` over the written `1`
    // and the implicit default argument, which has no extent.
    let t = arg_list(
        vec![node(7, W, Some(ext(11, 12)), Vec::new()), node(8, NodeFlags(0), None, Vec::new())],
        10,
        13,
    );
    let p = ByteRange::new(10, 3);
    assert_eq!(
        locate_in_tree(&t, p),
        Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 0, end: 1 })
    );
    round_trip(&t, &[p]);
    let forged = list_children_pruned(&t);
    assert_eq!(check(&forged, t.t_root, t.a_root), Ok(()));
    assert_eq!(locate_in_spine(&forged, p), Err(TreeError::SpineTooShallow));
    assert_eq!(
        holed_from_spine(&forged, t.t_root, t.a_root, &[p]),
        Err(TreeError::SpineTooShallow)
    );
}

#[test]
fn list_insertion_point_read_from_a_pruned_block_is_refused() {
    // A leading child with no extent: the tree inserts before the first
    // child with an extent at or after the place (index 1), not at 0.
    let t = arg_list(
        vec![node(8, NodeFlags(0), None, Vec::new()), node(7, W, Some(ext(15, 16)), Vec::new())],
        10,
        20,
    );
    let p = ByteRange::new(14, 0);
    assert_eq!(
        locate_in_tree(&t, p),
        Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 1, end: 1 })
    );
    round_trip(&t, &[p]);
    let forged = list_children_pruned(&t);
    assert_eq!(check(&forged, t.t_root, t.a_root), Ok(()));
    assert_eq!(locate_in_spine(&forged, p), Err(TreeError::SpineTooShallow));
    // A non-empty range that touches no child is no insertion (fix round
    // 5, N-E1, §15.5 rule f): refused, by the tree and through the spine.
    let q = ByteRange::new(12, 2);
    assert_eq!(locate_in_tree(&t, q), Err(TreeError::Unaligned));
    assert_eq!(spine(&t, &[q]).map(|_| ()), Err(TreeError::Unaligned));
    assert!(locate_in_spine(&forged, q).is_err());
}

#[test]
fn list_run_end_read_from_a_pruned_block_is_refused() {
    // `(1, 2)` plus an implicit default: the run of `[10, 15)` is the two
    // written children, `[0, 2)`. A spine whose first child is a `Leaf` and
    // whose last two are one pruned block (bounds `(13, 14)`, inside the
    // place) has an exact start and an inexact end: it would give `[0, 3)`.
    let t = arg_list(
        vec![
            node(7, W, Some(ext(11, 12)), Vec::new()),
            node(9, W, Some(ext(13, 14)), Vec::new()),
            node(8, NodeFlags(0), None, Vec::new()),
        ],
        10,
        16,
    );
    let p = ByteRange::new(10, 5);
    assert_eq!(
        locate_in_tree(&t, p),
        Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 0, end: 2 })
    );
    round_trip(&t, &[p]);
    let l = &t.root.children[0];
    let c0 = &l.children[0];
    let leaf = SpineNode {
        shallow: c0.shallow,
        flags: c0.flags,
        extent: c0.extent,
        expr_info: None,
        child_count: 0,
        children: None,
    };
    let s = merkle_summary(&l.children[1..], true);
    let right = SpineMerkle::Pruned {
        count: 2,
        t: s.t,
        a: s.a,
        bounds: s.bounds,
        any_unknown: s.any_unknown,
    };
    let mut forged = list_children_pruned(&t);
    let SpineBody::Pruned(root) = &mut forged.body else { unreachable!() };
    let Some(SpineMerkle::Leaf(list)) = root.children.as_deref_mut() else { unreachable!() };
    list.children = Some(Box::new(SpineMerkle::Branch {
        left: Box::new(SpineMerkle::Leaf(Box::new(leaf))),
        right: Box::new(right),
    }));
    assert_eq!(check(&forged, t.t_root, t.a_root), Ok(()));
    assert_eq!(locate_in_spine(&forged, p), Err(TreeError::SpineTooShallow));
}

// ---------------------------------------------------------------------------
// MF2: every count is bounded by the bytes left and by the item limit,
// pending reads included.

fn full_tree_bytes(heads: &[(u32, u32)]) -> Vec<u8> {
    // Each `(seed, child_count)` is one 35-byte head, in pre-order.
    let mut e = slip_model::wire::Encoder::new();
    // Version, no places, no types, `FullTree`.
    e.u8(super::SPINE_WIRE_VERSION).bool(false).u8(0).count(0).count(0).u8(1);
    for &(seed, k) in heads {
        e.digest(&Digest([seed as u8; 32])).u8(0).bool(false).uv(u64::from(k));
    }
    e.into_bytes()
}

#[test]
fn mf2_full_tree_child_count_against_the_item_limit() {
    // A head announcing 20 leaves, all present: fine under the real limits,
    // refused at the head under an item limit of 10.
    let mut heads = vec![(1, 20)];
    heads.extend((0..20).map(|i| (i + 2, 0)));
    let bytes = full_tree_bytes(&heads);
    assert!(decode_limited(&bytes, LIMITS).is_ok());
    let small = Limits { depth: LIMITS.depth, items: 10 };
    assert_eq!(
        decode_limited(&bytes, small).map(|_| ()),
        Err(TreeError::Malformed("child count exceeds limit"))
    );
    // At the limit (21 nodes, 21 items) it decodes.
    assert!(decode_limited(&bytes, Limits { depth: LIMITS.depth, items: 21 }).is_ok());
    assert_eq!(
        decode_limited(&bytes, Limits { depth: LIMITS.depth, items: 20 }).map(|_| ()),
        Err(TreeError::Malformed("child count exceeds limit"))
    );
    // Pending reads count: a root of 3 whose first child claims 5 is 9
    // nodes. Under 8 items the first child's head is refused (2 read, 2 of
    // the root's pending, 5 claimed), not a later read.
    let nested = [(1, 3), (2, 5), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0)];
    let bytes = full_tree_bytes(&nested);
    assert!(decode_limited(&bytes, Limits { depth: LIMITS.depth, items: 9 }).is_ok());
    assert_eq!(
        decode_limited(&bytes, Limits { depth: LIMITS.depth, items: 8 }).map(|_| ()),
        Err(TreeError::Malformed("child count exceeds limit"))
    );
}

#[test]
fn mf2_full_tree_child_count_against_the_bytes_left_with_pending_reads() {
    // Root with 3 children; the first claims 5 leaves; then 5 + 2 leaves.
    let honest = [(1, 3), (2, 5), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0)];
    assert!(Spine::decode(&full_tree_bytes(&honest)).is_ok());
    // The first child claims 6: 6 alone fits the bytes left (7 heads), but
    // not with the root's 2 children still to read.
    let mut bomb = honest;
    bomb[1].1 = 6;
    assert_eq!(
        Spine::decode(&full_tree_bytes(&bomb)).map(|_| ()),
        Err(TreeError::Malformed("child count exceeds the bytes left"))
    );
}

#[test]
fn mf2_decode_depth_limit_applies_to_both_bodies() {
    // A full-tree chain of 6 heads is 5 deep.
    let chain: Vec<(u32, u32)> = (0..6).map(|i| (i + 1, u32::from(i + 1 < 6))).collect();
    let bytes = full_tree_bytes(&chain);
    assert!(decode_limited(&bytes, Limits { depth: 5, items: LIMITS.items }).is_ok());
    assert_eq!(
        decode_limited(&bytes, Limits { depth: 4, items: LIMITS.items }).map(|_| ()),
        Err(TreeError::Malformed("full tree exceeds max depth"))
    );
}

// ---------------------------------------------------------------------------
// MF1: `a_leaf` and `a(n)` bind every input of their formulas (spec §15.3).
// Since MF1 a leaf's `bounds` and `any_unknown` are also committed by its
// parent (`a_merkle`, or `a(n)` for whole children), so no forgery reaches
// `a_leaf`'s copy; these keep the formula as specified.

#[test]
fn auth_leaf_and_node_hashes_bind_every_input() {
    let t = MerkleT::Hash(Digest([1; 32]));
    let a = Digest([2; 32]);
    let leaf = |t: &MerkleT, a: &Digest, b, u| auth_leaf_hash(t, a, b, u);
    let base = leaf(&t, &a, Some((3, 9)), false);
    assert_ne!(base, leaf(&MerkleT::Hash(Digest([7; 32])), &a, Some((3, 9)), false));
    assert_ne!(base, leaf(&t, &Digest([7; 32]), Some((3, 9)), false));
    assert_ne!(base, leaf(&t, &a, None, false));
    assert_ne!(base, leaf(&t, &a, Some((3, 8)), false));
    assert_ne!(base, leaf(&t, &a, Some((3, 9)), true));

    let root = Digest([4; 32]);
    let node = |b, u| {
        auth_node_hash(
            &Digest([5; 32]),
            W,
            Some(ext(0, 10)),
            None,
            2,
            AuthChildren { root: &root, bounds: b, any_unknown: u },
        )
    };
    let base = node(Some((1, 9)), false);
    assert_ne!(base, node(None, false));
    assert_ne!(base, node(Some((1, 8)), false));
    assert_ne!(base, node(Some((2, 9)), false));
    assert_ne!(base, node(Some((1, 9)), true));
    let other_root = Digest([6; 32]);
    assert_ne!(
        base,
        auth_node_hash(
            &Digest([5; 32]),
            W,
            Some(ext(0, 10)),
            None,
            2,
            AuthChildren { root: &other_root, bounds: Some((1, 9)), any_unknown: false },
        )
    );
}

// ---------------------------------------------------------------------------
// WP-185 fix round 6: rule (e)'s interior check and rule (f) on the spine's
// Merkle path (N-F1, SF-F4), and rule (g) (scanned extents).

/// A root over one synthetic list of 8 children, child `i` at `[100 i + 10,
/// 100 i + 60)` with 20 one-byte grandchildren (so a pruned spine is
/// smaller than the full tree). Child `bad`, if any, has one more
/// grandchild whose extent runs to 790, past child 7: its bounds leave any
/// range that ends with child 7.
fn heavy_list(bad: Option<u32>) -> EntityTree {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
    let children = (0..8u32)
        .map(|i| {
            let b = 100 * i;
            let mut g: Vec<TreeNode> = (0..20u32)
                .map(|k| node(10 + k as u8, W, Some(ext(b + 11 + 2 * k, b + 12 + 2 * k)), vec![]))
                .collect();
            if bad == Some(i) {
                g.push(node(40, W, Some(ext(b + 51, 790)), vec![]));
            }
            node(3, W, Some(ext(b + 10, b + 60)), g)
        })
        .collect();
    entity(node(6, W, Some(ext(0, 900)), vec![node(5, list, Some(ext(0, 800)), children)]))
}

/// Child `i`'s exact extent in [`heavy_list`].
fn heavy_child(i: u32) -> ByteRange {
    ByteRange::new(100 * i + 10, 50)
}

/// The pruned Merkle entries over `children[lo..hi)` (split as the tree
/// is, `mid = lo + (hi - lo) / 2`), with the children `expand` names as
/// `Leaf`s (their own children pruned) and every other run pruned.
fn merkle_of(
    children: &[TreeNode],
    lo: usize,
    hi: usize,
    expand: &[usize],
    is_list: bool,
) -> SpineMerkle {
    if hi - lo == 1 && expand.contains(&lo) {
        return SpineMerkle::Leaf(Box::new(spine_node_of(&children[lo], &[])));
    }
    if !(lo..hi).any(|i| expand.contains(&i)) {
        let s = merkle_summary(&children[lo..hi], is_list);
        return SpineMerkle::Pruned {
            count: (hi - lo) as u32,
            t: s.t,
            a: s.a,
            bounds: s.bounds,
            any_unknown: s.any_unknown,
        };
    }
    let mid = lo + (hi - lo) / 2;
    SpineMerkle::Branch {
        left: Box::new(merkle_of(children, lo, mid, expand, is_list)),
        right: Box::new(merkle_of(children, mid, hi, expand, is_list)),
    }
}

/// `n` as an expanded spine node whose children `expand` names are leaves.
fn spine_node_of(n: &TreeNode, expand: &[usize]) -> SpineNode {
    let k = n.children.len();
    SpineNode {
        shallow: n.shallow,
        flags: n.flags,
        extent: n.extent,
        expr_info: None,
        child_count: k as u32,
        children: (k > 0)
            .then(|| Box::new(merkle_of(&n.children, 0, k, expand, n.flags.is_list()))),
    }
}

/// A pruned spine of a root over one list (as [`heavy_list`] and
/// `rule_g_a_scanned_extent_bounds_no_hole` build), with the list's
/// children `expand` names expanded; `check` accepts it.
fn list_spine(t: &EntityTree, expand: &[usize]) -> Spine {
    let mut root = spine_node_of(&t.root, &[]);
    root.children =
        Some(Box::new(SpineMerkle::Leaf(Box::new(spine_node_of(&t.root.children[0], expand)))));
    let sp = Spine { places: Vec::new(), ident: t.ident, body: SpineBody::Pruned(root) };
    assert_eq!(check(&sp, t.t_root, t.a_root), Ok(()));
    sp
}

/// N-F1 (fix round 6): rule (e)'s check of a run's interior on the spine.
/// The run over children 0 to 7 holds a child whose bounds leave the range;
/// the tree refuses it, and so does a spine whose interior is pruned (the
/// summaries of the subtrees wholly inside the run's interior, read in
/// `check_run_inside_merkle`), or holds an expanded leaf. Without the
/// interior checks the spine would give the run.
#[test]
fn n_f1_a_run_interior_child_with_bounds_outside_the_range_is_refused_by_the_spine() {
    let range = ByteRange::new(10, 750);
    let honest = heavy_list(None);
    let run = Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 0, end: 8 });
    assert_eq!(locate_in_tree(&honest, range), run);
    for expand in [&[0, 7][..], &[0, 3, 7]] {
        assert_eq!(locate_in_spine(&list_spine(&honest, expand), range), run);
    }
    for bad in 1..7u32 {
        let t = heavy_list(Some(bad));
        assert_eq!(locate_in_tree(&t, range), Err(TreeError::Unaligned), "bad child {bad}");
        // Only the run's ends expanded: every interior subtree is read from
        // its summary. A pruned block of two children that straddles the
        // range's end with its bounds is too shallow already (children 2 to
        // 5); a one-child block (children 1 and 6) reaches the interior
        // check, which refuses it.
        let sp = list_spine(&t, &[0, 7]);
        let want =
            if matches!(bad, 1 | 6) { TreeError::Unaligned } else { TreeError::SpineTooShallow };
        assert_eq!(locate_in_spine(&sp, range), Err(want), "bad child {bad}");
        let holed = holed_from_spine(&sp, t.t_root, t.a_root, &[range]);
        assert_eq!(holed, Err(want), "bad child {bad}");
        // An interior leaf expanded too: refused (as unaligned, or as too
        // shallow where the bad child's bounds reach over the leaf).
        assert!(locate_in_spine(&list_spine(&t, &[0, 3, 7]), range).is_err(), "bad child {bad}");
    }
}

/// SF-F4 (fix round 6): rule (f) on the spine's Merkle path. A pruned spine
/// that expands two children of the list (not the root's full tree) is
/// read as Merkle entries; a non-empty range between them touches no child
/// and is refused there as in the tree, not taken as an empty run.
#[test]
fn sf_f4_rule_f_on_a_pruned_spine_built_for_children() {
    let t = heavy_list(None);
    let gap = ByteRange::new(70, 10);
    assert_eq!(locate_in_tree(&t, gap), Err(TreeError::Unaligned));
    let sp = round_trip(&t, &[heavy_child(0), heavy_child(1)]);
    assert!(!sp.is_full_tree());
    assert_eq!(locate_in_spine(&sp, gap), Err(TreeError::Unaligned));
    assert_eq!(locate_in_spine(&list_spine(&t, &[0, 1]), gap), Err(TreeError::Unaligned));
    // An insertion there is the empty run before child 1, in both.
    let at = ByteRange::new(75, 0);
    let want = Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 1, end: 1 });
    assert_eq!(locate_in_tree(&t, at), want);
    assert_eq!(locate_in_spine(&sp, at), want);
}

/// A scanned extent (§15.5 rule g).
fn scanned(lo: u32, hi: u32) -> RelExtent {
    RelExtent { scanned: true, ..ext(lo, hi) }
}

/// §15.5 rule (g) (fix round 6): `locate` never makes a scanned extent a
/// hole's boundary, in the tree and through a spine. Each case is located
/// with the extent as Kiln would record it (a hole) and scanned (refused).
#[test]
fn rule_g_a_scanned_extent_bounds_no_hole() {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
    let kids = |end: RelExtent| {
        vec![
            node(7, W, Some(ext(11, 12)), vec![]),
            node(8, W, Some(ext(14, 15)), vec![]),
            node(9, W, Some(end), vec![]),
        ]
    };
    // (case, tree with Kiln's extents, tree with a scanned one, ranges
    // refused only when scanned, a range located alike in both).
    let in_list = |lext, last| {
        entity(node(6, W, Some(ext(0, 40)), vec![node(5, list, Some(lext), kids(last))]))
    };
    let cases: Vec<(&str, EntityTree, EntityTree, Vec<ByteRange>)> = vec![
        // A list whose extent is scanned (a call's arguments): no gap in
        // it (an insertion point before, between or after its children).
        (
            "list",
            in_list(ext(10, 20), ext(17, 18)),
            in_list(scanned(10, 20), ext(17, 18)),
            vec![ByteRange::new(11, 0), ByteRange::new(13, 0), ByteRange::new(19, 0)],
        ),
        // A run's end child whose extent is scanned (a ctor initialiser's
        // closing bracket): no run ends at it; inside it, rule (a) still
        // holds for the run's other end.
        (
            "run end",
            in_list(ext(10, 20), ext(17, 18)),
            in_list(ext(10, 20), scanned(17, 18)),
            vec![ByteRange::new(14, 4), ByteRange::new(11, 7)],
        ),
        // A node whose extent is scanned (a function's parameter list): it
        // is not the hole of its exact extent.
        (
            "node",
            in_list(ext(10, 20), ext(17, 18)),
            in_list(ext(10, 20), scanned(17, 18)),
            vec![ByteRange::new(17, 1)],
        ),
    ];
    for (case, plain, scan, refused) in &cases {
        for &p in refused {
            assert!(locate_in_tree(plain, p).is_ok(), "{case} {p:?}: a hole with Kiln's extent");
            assert_eq!(locate_in_tree(scan, p), Err(TreeError::Unaligned), "{case} {p:?}");
            // Through a pruned spine whose list is read as Merkle entries,
            // and a full one.
            let sp = list_spine(scan, &[0, 1, 2]);
            assert_eq!(locate_in_spine(&sp, p), Err(TreeError::Unaligned), "{case} {p:?} spine");
            let full = Spine {
                places: Vec::new(),
                ident: scan.ident,
                body: SpineBody::FullTree(scan.root.clone()),
            };
            assert_eq!(locate_in_spine(&full, p), Err(TreeError::Unaligned), "{case} {p:?} full");
        }
        // A non-empty run whose ends have Kiln's extents is still a run,
        // in a list whose extent is scanned too.
        let inner = ByteRange::new(11, 4);
        let want = Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 0, end: 2 });
        assert_eq!(locate_in_tree(plain, inner), want, "{case}");
        assert_eq!(locate_in_tree(scan, inner), want, "{case}");
        assert_eq!(locate_in_spine(&list_spine(scan, &[0, 1, 2]), inner), want, "{case}");
    }
    // An interior child's scanned extent bounds nothing: the run over it
    // stays.
    let mid = entity(node(
        6,
        W,
        Some(ext(0, 40)),
        vec![node(
            5,
            list,
            Some(ext(10, 20)),
            vec![
                node(7, W, Some(ext(11, 12)), vec![]),
                node(8, W, Some(scanned(14, 15)), vec![]),
                node(9, W, Some(ext(17, 18)), vec![]),
            ],
        )],
    ));
    let run = ByteRange::new(11, 7);
    assert_eq!(
        locate_in_tree(&mid, run),
        Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 0, end: 3 })
    );
    assert_eq!(locate_in_spine(&list_spine(&mid, &[0, 2]), run), locate_in_tree(&mid, run));
}

/// Tie rule 4 (§15.5): a range that two children cover (here overlapping
/// extents) is refused, in the tree and on a pruned spine whose list's
/// children are expanded (fix round 6, class A: the spine's own check of the
/// rule had no test; without it the last covering child was taken).
#[test]
fn tie_rule_4_two_covering_children_refuse_on_a_pruned_spine() {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
    let t = entity(node(
        6,
        W,
        Some(ext(0, 40)),
        vec![node(
            5,
            list,
            Some(ext(10, 20)),
            vec![
                node(7, W, Some(ext(10, 16)), vec![]),
                node(8, W, Some(ext(11, 15)), vec![]),
                node(9, W, Some(ext(17, 18)), vec![]),
            ],
        )],
    ));
    let sp = list_spine(&t, &[0, 1, 2]);
    let two = ByteRange::new(11, 4);
    assert_eq!(locate_in_tree(&t, two), Err(TreeError::Unaligned));
    assert_eq!(locate_in_spine(&sp, two), Err(TreeError::Unaligned));
    // A range one child covers is its hole, in both.
    let one = ByteRange::new(17, 1);
    let want = Ok(Hole::Node { path: super::NodePath(vec![0, 2]) });
    assert_eq!(locate_in_tree(&t, one), want);
    assert_eq!(locate_in_spine(&sp, one), want);
}

/// Tie rule 1 (§15.5): an implicit node is never a hole, even for a range
/// equal to its extent, in the tree and on a pruned spine (fix round 6,
/// class A: the rule had no test of its own; an implicit node usually has
/// no extent, or a written child that covers it).
#[test]
fn tie_rule_1_an_implicit_node_is_never_a_hole() {
    let implicit = NodeFlags(0);
    let t = entity(node(
        6,
        W,
        Some(ext(0, 40)),
        vec![node(5, implicit, Some(ext(10, 20)), vec![]), node(4, W, Some(ext(22, 30)), vec![])],
    ));
    let sp = Spine {
        places: Vec::new(),
        ident: t.ident,
        body: SpineBody::Pruned(spine_node_of(&t.root, &[0, 1])),
    };
    assert_eq!(check(&sp, t.t_root, t.a_root), Ok(()));
    for r in [ByteRange::new(10, 10), ByteRange::new(12, 3)] {
        assert_eq!(locate_in_tree(&t, r), Err(TreeError::Unaligned), "{r:?}");
        assert_eq!(locate_in_spine(&sp, r), Err(TreeError::Unaligned), "{r:?} spine");
    }
    // The written sibling's exact extent is its hole.
    let want = Ok(Hole::Node { path: super::NodePath(vec![1]) });
    assert_eq!(locate_in_tree(&t, ByteRange::new(22, 8)), want);
    assert_eq!(locate_in_spine(&sp, ByteRange::new(22, 8)), want);
}

/// A run's end read from a pruned block (§15.5 rule (e) on a spine): the
/// block's last index need not be the run's last touched child, so the
/// spine refuses (`SpineTooShallow`; `spine()` expands a run's end
/// children). Here the last child has no extent: the tree's run ends before
/// it, the pruned block's end would take it in. Fix round 6, class A: the
/// two checks (the end's exactness, and a pruned block holding an end) each
/// cover the other, so neither alone has a test; this kills the pair.
#[test]
fn a_run_end_inside_a_pruned_block_is_too_shallow() {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
    let t = entity(node(
        6,
        W,
        Some(ext(0, 40)),
        vec![node(
            5,
            list,
            Some(ext(10, 20)),
            vec![
                node(7, W, Some(ext(11, 12)), vec![]),
                node(8, W, Some(ext(14, 15)), vec![]),
                node(9, W, None, vec![]),
            ],
        )],
    ));
    let r = ByteRange::new(11, 4);
    let want = Ok(Hole::ListRun { path: super::NodePath(vec![0]), start: 0, end: 2 });
    assert_eq!(locate_in_tree(&t, r), want);
    assert_eq!(locate_in_spine(&list_spine(&t, &[0, 1, 2]), r), want);
    assert_eq!(locate_in_spine(&list_spine(&t, &[0]), r), Err(TreeError::SpineTooShallow));
}

/// `check` refuses a spine whose Merkle split is not the canonical one
/// (`left = total / 2`), by name, before the roots are compared. A list's
/// `t` is a product of matrices, the same for any split, so only the split
/// check and the `a` root (a hash over the split) refuse it. Fix round 6,
/// class A: the split check had no test of its own.
#[test]
fn check_refuses_a_non_canonical_merkle_split() {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
    let t = entity(node(
        6,
        W,
        Some(ext(0, 40)),
        vec![node(
            5,
            list,
            Some(ext(10, 20)),
            vec![
                node(7, W, Some(ext(11, 12)), vec![]),
                node(8, W, Some(ext(14, 15)), vec![]),
                node(9, W, Some(ext(17, 18)), vec![]),
            ],
        )],
    ));
    let mut sp = list_spine(&t, &[0, 1, 2]);
    let leaf = |i: usize| {
        Box::new(SpineMerkle::Leaf(Box::new(spine_node_of(&t.root.children[0].children[i], &[]))))
    };
    let SpineBody::Pruned(root) = &mut sp.body else { panic!("pruned") };
    let Some(SpineMerkle::Leaf(l)) = root.children.as_deref_mut() else { panic!("leaf") };
    l.children = Some(Box::new(SpineMerkle::Branch {
        left: Box::new(SpineMerkle::Branch { left: leaf(0), right: leaf(1) }),
        right: leaf(2),
    }));
    assert_eq!(
        check(&sp, t.t_root, t.a_root),
        Err(TreeError::Malformed("non-canonical balanced merkle split"))
    );
}

/// `check` refuses a pruned list block whose matrix is not in `SL_2` (a
/// hand-built spine; decode refuses one too), by name. Any matrix that gave
/// the honest product would be in `SL_2`, so the roots refuse it as well.
/// Fix round 6, class A: the check had no test of its own.
#[test]
fn check_refuses_an_invalid_sl2_matrix() {
    let list = NodeFlags(NodeFlags::WRITTEN | NodeFlags::IS_LIST | NodeFlags::SYNTHETIC_LIST);
    let t = entity(node(
        6,
        W,
        Some(ext(0, 40)),
        vec![node(
            5,
            list,
            Some(ext(10, 20)),
            vec![
                node(7, W, Some(ext(11, 12)), vec![]),
                node(8, W, Some(ext(14, 15)), vec![]),
                node(9, W, Some(ext(17, 18)), vec![]),
            ],
        )],
    ));
    let mut sp = list_spine(&t, &[0]);
    let SpineBody::Pruned(root) = &mut sp.body else { panic!("pruned") };
    let Some(SpineMerkle::Leaf(l)) = root.children.as_deref_mut() else { panic!("leaf") };
    let Some(SpineMerkle::Branch { right, .. }) = l.children.as_deref_mut() else {
        panic!("branch")
    };
    let SpineMerkle::Pruned { t: mt, .. } = &mut **right else { panic!("pruned block") };
    *mt = MerkleT::Sl2(Sl2 { a: 2, b: 0, c: 0, d: 2 });
    assert_eq!(
        check(&sp, t.t_root, t.a_root),
        Err(TreeError::Malformed("invalid SL_2 matrix in spine"))
    );
}
