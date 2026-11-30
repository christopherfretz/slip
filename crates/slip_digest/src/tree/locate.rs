//! Finding the hole for a byte range on an authenticated tree or spine
//! (`spec/digest.md`, `08` §9.2, WP-185).
//!
//! Exact tie rules:
//! 1. An implicit node (`!flags.written()`) is never a hole.
//! 2. Several written nodes of equal extent, macro or not: the outermost.
//! 3. A zero-length insertion `[p, p)` at a child's first or last byte is NOT
//!    covered by that child (covered iff `child.lo < p && p < child.hi`).
//! 4. A byte range that spells more than one node (two or more children cover
//!    `range`, e.g. a macro argument expanded twice or a pack expansion):
//!    [`TreeError::Unaligned`].
//! 5. On a spine, a spine that stops above the node `locate` must reach (any
//!    pruned subtree whose authenticated bounding box could cover `range` or
//!    straddle a list-run boundary) is rejected with [`TreeError::SpineTooShallow`].
//! 6. Never a hole wider than the edit (`spec/digest.md` §15.5 rules (a)-(f),
//!    WP-185 fix rounds 4 and 5): a node without its own extent is never a
//!    hole (a fallback declaration extent is dropped, rule (a)); a range
//!    strictly narrower than the extent of the node descent stops at is
//!    [`TreeError::Unaligned`] at a `PARTIAL` node (b), at the root (c) and at
//!    every non-list stop node (d); a list run for a non-empty range holds
//!    only children wholly inside the range, its two ends with their own
//!    extent (e); and a non-empty range never gives an empty run (f).
//! 7. A scanned extent is never a hole's boundary (`spec/digest.md` §15.5
//!    rule (g), WP-185 fix round 6): a node whose extent Slip found by
//!    scanning raw bytes ([`RelExtent::scanned`]) is never a hole, a list
//!    whose extent is scanned holds no gap, and a run's end children have
//!    extents Kiln recorded.

use std::collections::HashMap;

use super::merkle::{
    ByteRange, EntityTree, Hole, NodeFlags, NodePath, RelExtent, Spine, SpineBody, SpineMerkle,
    SpineNode, TreeError, TreeNode,
};

/// Whether half-open interval `[e_lo, e_hi)` covers `range`.
///
/// Tie rule 3: a zero-length insertion `[p, p)` is covered ONLY when strictly
/// inside `(e_lo, e_hi)`.
#[inline]
pub(crate) fn covers_interval(e_lo: u32, e_hi: u32, range: ByteRange) -> bool {
    if range.is_empty() {
        e_lo < range.offset && range.offset < e_hi
    } else {
        e_lo <= range.offset && range.end() <= e_hi
    }
}

/// Whether optional bounds cover `range`.
#[inline]
pub(crate) fn covers_bounds(bounds: Option<(u32, u32)>, range: ByteRange) -> bool {
    bounds.is_some_and(|(lo, hi)| covers_interval(lo, hi, range))
}

/// Whether a node covers `range` (checking BOTH its own extent and its subtree
/// bounds so a child whose bounds cover `range` even when its own extent is
/// missing or narrower than its spelling is always descended into rather than
/// stopping at its parent; WA6).
#[inline]
pub(crate) fn node_covers(
    extent: Option<RelExtent>,
    bounds: Option<(u32, u32)>,
    range: ByteRange,
) -> bool {
    extent.is_some_and(|ext| covers_interval(ext.offset, ext.end(), range))
        || covers_bounds(bounds, range)
}

/// Whether half-open interval `[e_lo, e_hi)` touches `range` (non-empty overlap).
#[inline]
pub(crate) fn touches_interval(e_lo: u32, e_hi: u32, range: ByteRange) -> bool {
    if range.is_empty() {
        e_lo < range.offset && range.offset < e_hi
    } else {
        e_lo < range.end() && range.offset < e_hi
    }
}

/// Whether `range` lies strictly inside `ext` (used to distinguish editing the
/// interior of a `CompoundStmt` `{ ... }` from replacing the whole `{ ... }`).
#[inline]
fn strictly_inside_extent(ext: RelExtent, range: ByteRange) -> bool {
    let e_lo = ext.offset;
    let e_hi = ext.end();
    if range.is_empty() {
        e_lo < range.offset && range.offset < e_hi
    } else {
        e_lo < range.offset && range.end() < e_hi
    }
}

/// Whether a stop at list node `n` with `extent` should produce a
/// `Hole::ListRun` (as opposed to replacing `n` itself as `Hole::Node`).
fn stop_as_list_run(flags: NodeFlags, extent: Option<RelExtent>, range: ByteRange) -> bool {
    if !flags.is_list() {
        return false;
    }
    if flags.synthetic_list() {
        return true;
    }
    // For a written list container with delimiters (e.g. `CompoundStmt` `{...}`):
    // strictly inside delimiters -> list run; touching `{` or `}` -> whole node.
    extent.is_some_and(|ext| strictly_inside_extent(ext, range))
}

/// Whether Tie Rule 2 (outermost of equal-extent written nodes) stops descent
/// at `n` immediately.
fn stop_at_equal_written(flags: NodeFlags, extent: Option<RelExtent>, range: ByteRange) -> bool {
    flags.written()
        && !flags.synthetic_list()
        && !range.is_empty()
        && extent.is_some_and(|ext| ext.range() == range)
}

/// Whether `locate`, stopped at a non-list written node with own extent
/// `ext` that no child covers `range` in, refuses with
/// [`TreeError::Unaligned`] because the node would be a hole wider than the
/// edit (`spec/digest.md` §15.5 rules (b)-(d), WP-185 fix round 4). A range
/// strictly narrower than `ext` (an insertion point is) is refused:
/// - (b) at a [`NodeFlags::PARTIAL`] node, whose extent spells source the
///   node does not hold (an uninstantiated body);
/// - (c) at the root: the root is a hole only for its whole extent;
/// - (d) at every stop node, with children or not: the range lies in the
///   node's own part, a written type, name, keyword, specifier, attribute or
///   punctuation the tree has no node for, and a hole over the node would
///   hide the rest of it (its other own facts, its children). Rule (d) goes
///   when written types are nodes (`08` D17, Kiln KR13); (b) and (c), which
///   it subsumes until then, stay.
///
/// So a hole is a node's exact extent or a list run.
fn narrower_stop_unaligned(
    is_root: bool,
    flags: NodeFlags,
    ext: RelExtent,
    range: ByteRange,
) -> bool {
    let narrower = range.is_empty() || ext.range() != range;
    let rule_b = flags.partial();
    let rule_c = is_root;
    // Rule (d) once held only at a node with children; a childless
    // declaration's own facts (`int x;` with the edit on `int`) were then
    // hidden (WP-185 fix round 4 part b).
    let rule_d = true;
    narrower && (rule_b || rule_c || rule_d)
}

/// §15.5 rule (f) (WP-185 fix round 5, N-E1): a non-empty range that touches
/// no child of the list it stops in (whitespace between two statements, or
/// a range over children with no extent) spells nothing the tree holds as
/// one run, so it is [`TreeError::Unaligned`], not an empty run.
fn empty_run_unaligned(range: ByteRange, start: u32, end: u32) -> Result<(), TreeError> {
    if !range.is_empty() && start == end { Err(TreeError::Unaligned) } else { Ok(()) }
}

/// §15.5 rule (g) (WP-185 fix round 6): a hole is never bounded by an
/// extent Slip found by scanning raw bytes ([`RelExtent::scanned`]): a
/// parameter list's parentheses, a call's opening bracket, a ctor
/// initialiser's closing bracket, a `goto`'s label. Kiln records none of
/// them, and a scan outside the preprocessor can be misled (a macro that
/// supplies a bracket, a `#if` inside the list). So `locate` refuses:
/// - a node whose extent is scanned, as a hole;
/// - a run whose end child's extent is scanned ([`run_child_inside`]);
/// - a gap (an empty run, an insertion point) in a list whose extent is
///   scanned ([`gap_scanned_unaligned`]): whether the place is inside the
///   list, between its delimiters, is read from that extent.
///
/// A non-empty run in a list whose extent is scanned stays: the run is
/// bounded by its end children's own extents, which Kiln records, and every
/// child of it lies wholly inside the range (rule (e)).
fn scanned_unaligned(extent: Option<RelExtent>) -> Result<(), TreeError> {
    if extent.is_some_and(|x| x.scanned) { Err(TreeError::Unaligned) } else { Ok(()) }
}

/// §15.5 rule (g) for a list stop's run `[start, end)`: an empty run in a
/// list whose extent is scanned is refused.
fn gap_scanned_unaligned(start: u32, end: u32, list: Option<RelExtent>) -> Result<(), TreeError> {
    if start == end { scanned_unaligned(list) } else { Ok(()) }
}

/// Whether `[lo, hi)` lies wholly inside the non-empty `range`.
#[inline]
fn inside(lo: u32, hi: u32, range: ByteRange) -> bool {
    range.offset <= lo && hi <= range.end()
}

/// §15.5 rule (e) (WP-185 fix round 5, WE-E1): a list run for a non-empty
/// `range` hides its children whole, so each of them must lie wholly inside
/// the range: every child's bounds (its own extent and everything below
/// it), and the run's two end children by their own extent too (rule (a):
/// a node without its own extent is never a hole, and a child with bounds
/// only, such as an instantiated local's statement, holds facts spelled
/// where the tree has no extent for). Otherwise a range that covers its end
/// children only partly (`g2(1); return` in `{ int a = g2(1); return a +
/// g(5); }`) would hide the rest of them. An end's own extent is not
/// scanned (rule (g)): the ends bound the hole.
fn run_child_inside(
    extent: Option<RelExtent>,
    bounds: Option<(u32, u32)>,
    is_end: bool,
    range: ByteRange,
) -> bool {
    let own_ok = match extent {
        Some(x) => inside(x.offset, x.end(), range) && !(is_end && x.scanned),
        None => !is_end,
    };
    own_ok && bounds.is_none_or(|(lo, hi)| inside(lo, hi, range))
}

/// Finds the hole for `range` in an [`EntityTree`].
pub fn locate_in_tree(tree: &EntityTree, range: ByteRange) -> Result<Hole, TreeError> {
    if let Some(c) = tree.cause {
        return Err(TreeError::Indeterminate(c));
    }
    locate_in_tree_node(&tree.root, range)
}

/// Finds the hole for `range` starting from a [`TreeNode`] root (iterative).
pub(crate) fn locate_in_tree_node(root: &TreeNode, range: ByteRange) -> Result<Hole, TreeError> {
    if !node_covers(root.extent, root.bounds, range) {
        return Err(TreeError::OutOfBounds);
    }
    let mut cur = root;
    let mut path = Vec::new();

    loop {
        // Tie rule 2: outermost of equal-extent written nodes.
        if stop_at_equal_written(cur.flags, cur.extent, range) {
            scanned_unaligned(cur.extent)?;
            return Ok(Hole::Node { path: NodePath(path) });
        }

        // Count children covering `range`.
        let mut covering: Option<(usize, &TreeNode)> = None;
        for (i, child) in cur.children.iter().enumerate() {
            if node_covers(child.extent, child.bounds, range) {
                if covering.is_some() {
                    // Tie rule 4: range spells more than one node -> unaligned.
                    return Err(TreeError::Unaligned);
                }
                covering = Some((i, child));
            }
        }

        if let Some((idx, child)) = covering {
            path.push(idx as u32);
            cur = child;
            continue;
        }

        // Zero children cover `range`: stop at `cur`.
        if stop_as_list_run(cur.flags, cur.extent, range) {
            let (start, end) = find_list_run_in_tree(&cur.children, range)?;
            empty_run_unaligned(range, start, end)?;
            gap_scanned_unaligned(start, end, cur.extent)?;
            return Ok(Hole::ListRun { path: NodePath(path), start, end });
        }

        // Tie rule 1: an implicit node is never a hole.
        if !cur.flags.written() {
            return Err(TreeError::Unaligned);
        }

        // WA6: never return a node whose own extent is missing or does not
        // cover `range` (we only descended here because its `bounds` covered
        // `range`, e.g. a node whose extent is narrower than its spelling).
        let Some(ext) = cur.extent else {
            return Err(TreeError::Unaligned);
        };
        if !covers_interval(ext.offset, ext.end(), range) {
            return Err(TreeError::Unaligned);
        }

        // §15.5 rules (b)-(d) (WP-185 fix round 4; they subsume WA6's
        // straddling-child guard): never widen the hole past the edit.
        if narrower_stop_unaligned(path.is_empty(), cur.flags, ext, range) {
            return Err(TreeError::Unaligned);
        }
        scanned_unaligned(Some(ext))?;

        return Ok(Hole::Node { path: NodePath(path) });
    }
}

/// Computes the contiguous run `[start..end)` of children in a list that
/// `range` touches (or the empty gap `[pos..pos)` when none is touched).
fn find_list_run_in_tree(children: &[TreeNode], range: ByteRange) -> Result<(u32, u32), TreeError> {
    if children.is_empty() {
        return Ok((0, 0));
    }
    if range.is_empty() {
        // Zero-length insertion at `p`: no child covers `p`, so every child
        // with an extent either ends <= p or starts >= p.
        let p = range.offset;
        let mut pos = children.len() as u32;
        for (i, c) in children.iter().enumerate() {
            if let Some((lo, hi)) = c.extent.map(RelExtent::bounds).or(c.bounds) {
                if lo < p && p < hi {
                    return Err(TreeError::Unaligned);
                }
                if lo >= p {
                    pos = i as u32;
                    break;
                }
            }
        }
        return Ok((pos, pos));
    }

    let mut first_touched: Option<u32> = None;
    let mut last_touched: Option<u32> = None;
    let mut insert_pos: Option<u32> = None;

    for (i, c) in children.iter().enumerate() {
        let Some((lo, hi)) = c.extent.map(RelExtent::bounds).or(c.bounds) else {
            continue;
        };
        if touches_interval(lo, hi, range) {
            if first_touched.is_none() {
                first_touched = Some(i as u32);
            }
            last_touched = Some(i as u32);
        } else if lo >= range.end() && insert_pos.is_none() {
            insert_pos = Some(i as u32);
        }
    }

    if let (Some(s), Some(e)) = (first_touched, last_touched) {
        // Rule (e): every child of the run lies wholly inside `range`.
        for i in s..=e {
            let c = &children[i as usize];
            if !run_child_inside(c.extent, c.bounds, i == s || i == e, range) {
                return Err(TreeError::Unaligned);
            }
        }
        Ok((s, e + 1))
    } else {
        let pos = insert_pos.unwrap_or(children.len() as u32);
        Ok((pos, pos))
    }
}

/// Per-call summaries of a pruned spine's Merkle entries and nodes (SF-B, fix
/// round 2), computed in one iterative post-order pass so `locate` reads each
/// entry's leaf count, bounds and pruned-unknown flag in `O(1)` instead of
/// re-walking the subtree at every level (which made `locate` quadratic on
/// deep chains and wide blocks). Every value is derived from the spine's own
/// fields, the same way `check` derives them; none is read from the wire.
pub(crate) struct SpineIndex {
    merkle: HashMap<usize, MerkleInfo>,
    node_bounds: HashMap<usize, Option<(u32, u32)>>,
}

/// Summary of one [`SpineMerkle`] entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MerkleInfo {
    /// Leaf count (saturating: an unchecked spine's counts are untrusted).
    pub count: u32,
    /// Union of the bounds of every leaf below (a leaf's node bounds cover
    /// its whole subtree).
    pub bounds: Option<(u32, u32)>,
    /// Whether a `Pruned` entry at this level (not inside a leaf's node) has
    /// `any_unknown`.
    pub pruned_unknown: bool,
    /// Index, relative to this entry's first leaf, of the first leaf or
    /// pruned block that has bounds, and whether that index is exact: a
    /// `Leaf` or a one-leaf `Pruned` block is; a many-leaf `Pruned` block's
    /// first bounded leaf may lie after its first leaf.
    pub first_bounded: Option<(u32, bool)>,
}

fn addr<T>(r: &T) -> usize {
    std::ptr::from_ref(r).addr()
}

impl SpineIndex {
    pub(crate) fn new(root: &SpineNode) -> SpineIndex {
        enum Task<'a> {
            EnterNode(&'a SpineNode),
            FinishNode(&'a SpineNode),
            EnterMerkle(&'a SpineMerkle),
            FinishMerkle(&'a SpineMerkle),
        }
        let mut idx = SpineIndex { merkle: HashMap::new(), node_bounds: HashMap::new() };
        let mut tasks = vec![Task::EnterNode(root)];
        while let Some(task) = tasks.pop() {
            match task {
                Task::EnterNode(n) => {
                    tasks.push(Task::FinishNode(n));
                    if let Some(m) = n.children.as_deref() {
                        tasks.push(Task::EnterMerkle(m));
                    }
                }
                Task::FinishNode(n) => {
                    let own = n.extent.map(RelExtent::bounds);
                    let below = n.children.as_deref().and_then(|m| idx.merkle_info(m).bounds);
                    super::tick();
                    idx.node_bounds.insert(addr(n), super::merkle::union_bounds(own, below));
                }
                Task::EnterMerkle(m) => {
                    tasks.push(Task::FinishMerkle(m));
                    match m {
                        SpineMerkle::Pruned { .. } => {}
                        SpineMerkle::Branch { left, right } => {
                            tasks.push(Task::EnterMerkle(right));
                            tasks.push(Task::EnterMerkle(left));
                        }
                        SpineMerkle::Leaf(c) => tasks.push(Task::EnterNode(c)),
                    }
                }
                Task::FinishMerkle(m) => {
                    let info = match m {
                        SpineMerkle::Pruned { count, bounds, any_unknown, .. } => MerkleInfo {
                            count: *count,
                            bounds: *bounds,
                            pruned_unknown: *any_unknown,
                            first_bounded: bounds.map(|_| (0, *count == 1)),
                        },
                        SpineMerkle::Leaf(c) => {
                            let b = idx.bounds_of(c);
                            MerkleInfo {
                                count: 1,
                                bounds: b,
                                pruned_unknown: false,
                                first_bounded: b.map(|_| (0, true)),
                            }
                        }
                        SpineMerkle::Branch { left, right } => {
                            let l = idx.merkle_info(left);
                            let r = idx.merkle_info(right);
                            MerkleInfo {
                                count: l.count.saturating_add(r.count),
                                bounds: super::merkle::union_bounds(l.bounds, r.bounds),
                                pruned_unknown: l.pruned_unknown || r.pruned_unknown,
                                first_bounded: l.first_bounded.or_else(|| {
                                    r.first_bounded.map(|(x, e)| (l.count.saturating_add(x), e))
                                }),
                            }
                        }
                    };
                    super::tick();
                    idx.merkle.insert(addr(m), info);
                }
            }
        }
        idx
    }

    /// The summary of `m` (computed directly if `m` is not in this index).
    pub(crate) fn merkle_info(&self, m: &SpineMerkle) -> MerkleInfo {
        self.merkle.get(&addr(m)).copied().unwrap_or_else(|| MerkleInfo {
            count: merkle_count(m),
            bounds: merkle_bounds(m),
            pruned_unknown: merkle_has_pruned_unknown(m),
            first_bounded: merkle_first_bounded(m),
        })
    }

    /// The subtree bounds of `n` (its extent and everything below).
    pub(crate) fn bounds_of(&self, n: &SpineNode) -> Option<(u32, u32)> {
        self.node_bounds.get(&addr(n)).copied().unwrap_or_else(|| spine_node_bounds(n))
    }

    pub(crate) fn count(&self, m: &SpineMerkle) -> u32 {
        self.merkle_info(m).count
    }
}

/// Finds the hole for `range` in a [`Spine`] (works seamlessly on both
/// `SpineBody::Pruned` and `SpineBody::FullTree`).
///
/// Rejects with [`TreeError::SpineTooShallow`] if the spine stops above the
/// node `locate` must reach, and with [`TreeError::Indeterminate`] if the
/// spine's root carries [`NodeFlags::INDETERMINATE`] (SF-D, as `check`,
/// `holed_from_spine` and `copy_source_from_spine` refuse it).
pub fn locate_in_spine(spine: &Spine, range: ByteRange) -> Result<Hole, TreeError> {
    locate_in_spine_with(spine, range, None)
}

/// [`locate_in_spine`] with a prebuilt [`SpineIndex`] of a pruned body, so a
/// caller locating many ranges builds it once.
pub(crate) fn locate_in_spine_with(
    spine: &Spine,
    range: ByteRange,
    index: Option<&SpineIndex>,
) -> Result<Hole, TreeError> {
    let root_flags = match &spine.body {
        SpineBody::FullTree(root) => root.flags,
        SpineBody::Pruned(root) => root.flags,
    };
    if root_flags.indeterminate() {
        return Err(TreeError::Indeterminate(crate::Cause::Unaccounted("tree/indeterminate")));
    }
    match &spine.body {
        SpineBody::FullTree(root) => locate_in_tree_node(root, range),
        SpineBody::Pruned(root) => match index {
            Some(idx) => locate_in_spine_node(root, range, idx),
            None => locate_in_spine_node(root, range, &SpineIndex::new(root)),
        },
    }
}

/// Whether a [`SpineNode`] covers `range` by its extent or subtree bounds.
#[inline]
fn spine_node_covers(node: &SpineNode, range: ByteRange, idx: &SpineIndex) -> bool {
    if node.extent.is_some_and(|ext| covers_interval(ext.offset, ext.end(), range)) {
        return true;
    }
    covers_bounds(idx.bounds_of(node), range)
}

fn locate_in_spine_node(
    root: &SpineNode,
    range: ByteRange,
    idx: &SpineIndex,
) -> Result<Hole, TreeError> {
    if !spine_node_covers(root, range, idx) {
        return Err(TreeError::OutOfBounds);
    }

    let mut cur = root;
    let mut path = Vec::new();

    loop {
        // Tie rule 2: outermost of equal-extent written nodes.
        if stop_at_equal_written(cur.flags, cur.extent, range) {
            scanned_unaligned(cur.extent)?;
            return Ok(Hole::Node { path: NodePath(path) });
        }

        if let Some(merkle) = cur.children.as_deref() {
            // Find every child in `merkle` that covers `range`.
            let mut covering: Option<(u32, &SpineNode)> = None;
            find_covering_in_merkle(merkle, 0, range, &mut covering, idx)?;

            if let Some((i, child)) = covering {
                path.push(i);
                cur = child;
                continue;
            }
        }

        // Zero children cover `range`: stop at `cur`.
        if stop_as_list_run(cur.flags, cur.extent, range) {
            let (start, end) = match cur.children.as_deref() {
                None => (0, 0),
                Some(merkle) => find_list_run_in_merkle(merkle, cur.child_count, range, idx)?,
            };
            empty_run_unaligned(range, start, end)?;
            gap_scanned_unaligned(start, end, cur.extent)?;
            return Ok(Hole::ListRun { path: NodePath(path), start, end });
        }

        // Tie rule 1: an implicit node is never a hole.
        if !cur.flags.written() {
            return Err(TreeError::Unaligned);
        }

        // WA6: never return a node whose own extent is missing or does not cover `range`.
        let Some(ext) = cur.extent else {
            return Err(TreeError::Unaligned);
        };
        if !covers_interval(ext.offset, ext.end(), range) {
            return Err(TreeError::Unaligned);
        }

        // §15.5 rules (b)-(d), as `locate_in_tree_node`.
        if narrower_stop_unaligned(path.is_empty(), cur.flags, ext, range) {
            return Err(TreeError::Unaligned);
        }
        scanned_unaligned(Some(ext))?;

        return Ok(Hole::Node { path: NodePath(path) });
    }
}

/// Computes the subtree bounding box of an expanded [`SpineNode`] iteratively
/// (WA7: safe on arbitrarily deep chains without call-stack recursion).
pub(crate) fn spine_node_bounds(root: &SpineNode) -> Option<(u32, u32)> {
    let mut acc = root.extent.map(RelExtent::bounds);
    let Some(m) = root.children.as_deref() else {
        return acc;
    };
    acc = super::merkle::union_bounds(acc, merkle_bounds(m));
    acc
}

/// Computes the union bounding box of a [`SpineMerkle`] iteratively (WA7).
pub(crate) fn merkle_bounds(root: &SpineMerkle) -> Option<(u32, u32)> {
    let mut acc: Option<(u32, u32)> = None;
    let mut stack = vec![root];
    while let Some(m) = stack.pop() {
        super::tick();
        match m {
            SpineMerkle::Pruned { bounds, .. } => {
                acc = super::merkle::union_bounds(acc, *bounds);
            }
            SpineMerkle::Leaf(node) => {
                acc = super::merkle::union_bounds(acc, node.extent.map(RelExtent::bounds));
                if let Some(child_m) = node.children.as_deref() {
                    stack.push(child_m);
                }
            }
            SpineMerkle::Branch { left, right } => {
                stack.push(right);
                stack.push(left);
            }
        }
    }
    acc
}

/// Computes the leaf count of a [`SpineMerkle`] iteratively (WA7).
pub(crate) fn merkle_count(root: &SpineMerkle) -> u32 {
    let mut total = 0u32;
    let mut stack = vec![root];
    while let Some(m) = stack.pop() {
        super::tick();
        match m {
            SpineMerkle::Pruned { count, .. } => {
                total = total.saturating_add(*count);
            }
            SpineMerkle::Leaf(_) => {
                total = total.saturating_add(1);
            }
            SpineMerkle::Branch { left, right } => {
                stack.push(right);
                stack.push(left);
            }
        }
    }
    total
}

/// Whether any `Pruned` subtree in `root` has `any_unknown == true` (iterative,
/// SF2 + WA7).
pub(crate) fn merkle_has_pruned_unknown(root: &SpineMerkle) -> bool {
    let mut stack = vec![root];
    while let Some(m) = stack.pop() {
        super::tick();
        match m {
            SpineMerkle::Pruned { any_unknown, .. } => {
                if *any_unknown {
                    return true;
                }
            }
            SpineMerkle::Leaf(_) => {}
            SpineMerkle::Branch { left, right } => {
                stack.push(right);
                stack.push(left);
            }
        }
    }
    false
}

/// Index of the first leaf or pruned block with bounds in `root` (iterative).
fn merkle_first_bounded(root: &SpineMerkle) -> Option<(u32, bool)> {
    let mut stack = vec![(root, 0u32)];
    while let Some((m, base)) = stack.pop() {
        super::tick();
        match m {
            SpineMerkle::Pruned { count, bounds, .. } => {
                if bounds.is_some() {
                    return Some((base, *count == 1));
                }
            }
            SpineMerkle::Leaf(node) => {
                if spine_node_bounds(node).is_some() {
                    return Some((base, true));
                }
            }
            SpineMerkle::Branch { left, right } => {
                stack.push((right, base.saturating_add(merkle_count(left))));
                stack.push((left, base));
            }
        }
    }
    None
}

/// Walks a [`SpineMerkle`] to locate any child covering `range`.
///
/// - If a `Pruned` subtree has `any_unknown` (§15.5 rule 3, SF2) or its
///   bounding box covers `range`, returns [`TreeError::SpineTooShallow`].
/// - If two or more children cover `range`, returns [`TreeError::Unaligned`].
fn find_covering_in_merkle<'a>(
    merkle: &'a SpineMerkle,
    base_idx: u32,
    range: ByteRange,
    found: &mut Option<(u32, &'a SpineNode)>,
    idx: &SpineIndex,
) -> Result<(), TreeError> {
    let mut stack = vec![(merkle, base_idx)];
    while let Some((m, at)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { bounds, any_unknown, .. } => {
                if *any_unknown || covers_bounds(*bounds, range) {
                    return Err(TreeError::SpineTooShallow);
                }
            }
            SpineMerkle::Leaf(node) => {
                if spine_node_covers(node, range, idx) {
                    if found.is_some() {
                        return Err(TreeError::Unaligned);
                    }
                    *found = Some((at, node));
                }
            }
            SpineMerkle::Branch { left, right } => {
                // Prune branches that neither contain a pruned `any_unknown`
                // nor have bounds covering `range`.
                let l = idx.merkle_info(left);
                let r = idx.merkle_info(right);
                if r.pruned_unknown || covers_bounds(r.bounds, range) {
                    stack.push((right, at.saturating_add(l.count)));
                }
                if l.pruned_unknown || covers_bounds(l.bounds, range) {
                    stack.push((left, at));
                }
            }
        }
    }
    Ok(())
}

fn find_list_gap_in_merkle(
    root: &SpineMerkle,
    total_count: u32,
    p: u32,
    idx: &SpineIndex,
) -> Result<(u32, u32), TreeError> {
    // Walk down to find the exact gap index where left.max_hi <= p <= right.min_lo.
    // SF-B: a subtree with no pruned `any_unknown` that lies wholly before `p`
    // (`hi < p`) or has no bounds changes nothing and is skipped; one wholly at
    // or after `p` (`lo >= p`) only sets `insert_pos` to its first bounded
    // element, read from the index. Both are exact.
    let mut stack = vec![(root, 0u32)];
    let mut insert_pos = Pos::new(total_count);
    while let Some((m, at)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { count, bounds, any_unknown, .. } => {
                if *any_unknown {
                    return Err(TreeError::SpineTooShallow);
                }
                if let Some((lo, hi)) = *bounds {
                    if lo < p && p < hi {
                        return Err(TreeError::SpineTooShallow);
                    }
                    if lo >= p {
                        insert_pos.offer(at, *count == 1);
                    }
                }
            }
            SpineMerkle::Leaf(node) => {
                if let Some((lo, hi)) =
                    node.extent.map(RelExtent::bounds).or_else(|| idx.bounds_of(node))
                {
                    if lo < p && p < hi {
                        return Err(TreeError::Unaligned);
                    }
                    if lo >= p {
                        insert_pos.offer(at, true);
                    }
                }
            }
            SpineMerkle::Branch { left, right } => {
                let l_count = idx.count(left);
                // Push right first so left is processed first.
                for (child, child_at) in [(&**right, at.saturating_add(l_count)), (&**left, at)] {
                    let info = idx.merkle_info(child);
                    if !info.pruned_unknown {
                        match info.bounds {
                            None => continue,
                            Some((_, hi)) if hi < p => continue,
                            Some((lo, _)) if lo >= p => {
                                if let Some((f, exact)) = info.first_bounded {
                                    insert_pos.offer(child_at.saturating_add(f), exact);
                                }
                                continue;
                            }
                            Some(_) => {}
                        }
                    }
                    stack.push((child, child_at));
                }
            }
        }
    }
    let pos = insert_pos.get()?;
    Ok((pos, pos))
}

/// The least of the candidate indices offered, and whether it is exact.
/// A many-leaf `Pruned` block offers its first index, but its first bounded
/// leaf (the one the tree's rule picks) may lie after it: a result read
/// from such a block is refused (`SpineTooShallow`), and `spine()` expands
/// the leaf the tree picks so an honest spine never offers one (WP-185 FR2).
struct Pos {
    best: Option<(u32, bool)>,
    none: u32,
}

impl Pos {
    fn new(none: u32) -> Pos {
        Pos { best: None, none }
    }

    fn offer(&mut self, at: u32, exact: bool) {
        if self.best.is_none_or(|(b, _)| at < b) {
            self.best = Some((at, exact));
        }
    }

    fn get(&self) -> Result<u32, TreeError> {
        match self.best {
            None => Ok(self.none),
            Some((at, true)) => Ok(at),
            Some((_, false)) => Err(TreeError::SpineTooShallow),
        }
    }
}

/// [`Pos`] for the greatest index offered.
struct LastPos {
    best: Option<(u32, bool)>,
}

impl LastPos {
    fn offer(&mut self, at: u32, exact: bool) {
        if self.best.is_none_or(|(b, _)| at > b) {
            self.best = Some((at, exact));
        }
    }
}

/// §15.5 rule (e) on a spine, the twin of the check in
/// [`find_list_run_in_tree`]: every child of the run `[s..=e]` lies wholly
/// inside `range`, the two ends (`Leaf`s, which `spine()` expands) by their
/// own extent too. A subtree wholly inside the run's interior is read from
/// its summary (its union bounds lie inside `range` exactly when each of
/// its children's do), so the walk descends only along the two ends. A
/// `Pruned` block holding an end is [`TreeError::SpineTooShallow`] (its own
/// extent is not in the spine); one in the interior whose bounds leave the
/// range is [`TreeError::Unaligned`], as the tree is.
fn check_run_inside_merkle(
    root: &SpineMerkle,
    s: u32,
    e: u32,
    range: ByteRange,
    idx: &SpineIndex,
) -> Result<(), TreeError> {
    let mut stack = vec![(root, 0u32)];
    while let Some((m, at)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { count, bounds, .. } => {
                let last = at.saturating_add(count.saturating_sub(1));
                if last < s || at > e {
                    continue;
                }
                if (at <= s && s <= last) || (at <= e && e <= last) {
                    return Err(TreeError::SpineTooShallow);
                }
                if bounds.is_some_and(|(lo, hi)| !inside(lo, hi, range)) {
                    return Err(TreeError::Unaligned);
                }
            }
            SpineMerkle::Leaf(node) => {
                if at < s || at > e {
                    continue;
                }
                if !run_child_inside(node.extent, idx.bounds_of(node), at == s || at == e, range) {
                    return Err(TreeError::Unaligned);
                }
            }
            SpineMerkle::Branch { left, right } => {
                let l_count = idx.count(left);
                for (child, child_at) in [(&**right, at.saturating_add(l_count)), (&**left, at)] {
                    let info = idx.merkle_info(child);
                    let last = child_at.saturating_add(info.count.saturating_sub(1));
                    if info.count == 0 || last < s || child_at > e {
                        continue;
                    }
                    if s < child_at && last < e {
                        // Wholly inside the run's interior: its summary.
                        if info.bounds.is_some_and(|(lo, hi)| !inside(lo, hi, range)) {
                            return Err(TreeError::Unaligned);
                        }
                        continue;
                    }
                    stack.push((child, child_at));
                }
            }
        }
    }
    Ok(())
}

/// Finds the exact run `[start..end)` of children touched by `range` inside a
/// list node's [`SpineMerkle`], rejecting [`TreeError::SpineTooShallow`] if any
/// pruned subtree has `any_unknown`, straddles the run's boundary, or could
/// cover `range`.
fn find_list_run_in_merkle(
    root: &SpineMerkle,
    total_count: u32,
    range: ByteRange,
    idx: &SpineIndex,
) -> Result<(u32, u32), TreeError> {
    if total_count == 0 {
        return Ok((0, 0));
    }

    if range.is_empty() {
        return find_list_gap_in_merkle(root, total_count, range.offset, idx);
    }

    // Non-empty range `[r_lo, r_hi)`.
    let r_lo = range.offset;
    let r_hi = range.end();
    // A touched `Pruned` block offers inexact ends: its bounds are its
    // subtree's, while the tree's rule reads each child's own extent first,
    // and a many-leaf block's first and last bounded leaves may lie inside
    // it. `spine()` expands the run's end children to `Leaf`s.
    let mut first_touched = Pos::new(0);
    let mut last_touched = LastPos { best: None };
    let mut insert_pos = Pos::new(total_count);

    let mut stack = vec![(root, 0u32)];
    while let Some((m, at)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { count, bounds, any_unknown, .. } => {
                if *any_unknown {
                    return Err(TreeError::SpineTooShallow);
                }
                let Some((lo, hi)) = *bounds else { continue };
                if hi <= r_lo {
                    // Entirely before `range`.
                    continue;
                }
                if lo >= r_hi {
                    // Entirely after `range`.
                    insert_pos.offer(at, *count == 1);
                    continue;
                }
                // Overlaps `range`.
                if covers_interval(lo, hi, range) {
                    return Err(TreeError::SpineTooShallow);
                }
                if r_lo <= lo && hi <= r_hi {
                    // Contained in `range`: none of its leaves can cover it.
                    let end_i = at.saturating_add(count.saturating_sub(1));
                    first_touched.offer(at, false);
                    last_touched.offer(end_i, false);
                } else if *count == 1 {
                    // Single leaf straddling an endpoint without covering `range`.
                    first_touched.offer(at, false);
                    last_touched.offer(at, false);
                } else {
                    // Multi-leaf pruned subtree straddling a boundary: must be expanded!
                    return Err(TreeError::SpineTooShallow);
                }
            }
            SpineMerkle::Leaf(node) => {
                let Some((lo, hi)) =
                    node.extent.map(RelExtent::bounds).or_else(|| idx.bounds_of(node))
                else {
                    continue;
                };
                if touches_interval(lo, hi, range) {
                    first_touched.offer(at, true);
                    last_touched.offer(at, true);
                } else if lo >= r_hi {
                    insert_pos.offer(at, true);
                }
            }
            SpineMerkle::Branch { left, right } => {
                let l_count = idx.count(left);
                // SF-B: skip, exactly, a subtree with no pruned `any_unknown`
                // that has no bounds or lies wholly before `range`; for one
                // wholly after it, only `insert_pos` moves, to its first
                // bounded element. Push right first so left is processed first.
                for (child, child_at) in [(&**right, at.saturating_add(l_count)), (&**left, at)] {
                    let info = idx.merkle_info(child);
                    if !info.pruned_unknown {
                        match info.bounds {
                            None => continue,
                            Some((_, hi)) if hi <= r_lo => continue,
                            Some((lo, _)) if lo >= r_hi => {
                                if let Some((f, exact)) = info.first_bounded {
                                    insert_pos.offer(child_at.saturating_add(f), exact);
                                }
                                continue;
                            }
                            Some(_) => {}
                        }
                    }
                    stack.push((child, child_at));
                }
            }
        }
    }

    if let (Some(_), Some((e, e_exact))) = (first_touched.best, last_touched.best) {
        let s = first_touched.get()?;
        if !e_exact {
            return Err(TreeError::SpineTooShallow);
        }
        check_run_inside_merkle(root, s, e, range, idx)?;
        Ok((s, e.saturating_add(1)))
    } else {
        let pos = insert_pos.get()?;
        Ok((pos, pos))
    }
}
