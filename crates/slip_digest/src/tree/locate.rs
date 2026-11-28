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

/// Whether a node covers `range` (checking its own extent OR its subtree bounds
/// so an implicit container without its own extent can still be descended into
/// when a written descendant covers `range`).
#[inline]
pub(crate) fn node_covers(
    extent: Option<RelExtent>,
    bounds: Option<(u32, u32)>,
    range: ByteRange,
) -> bool {
    if let Some(ext) = extent {
        covers_interval(ext.offset, ext.end(), range)
    } else {
        covers_bounds(bounds, range)
    }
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

/// Finds the hole for `range` in an [`EntityTree`].
pub fn locate_in_tree(tree: &EntityTree, range: ByteRange) -> Result<Hole, TreeError> {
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
        // Before stopping, verify no TWO children cover `range` (e.g., if a
        // node has two children spelling `range`, Tie rule 4 takes precedence
        // only when `range` does not equal `cur`'s own whole extent — or if
        // `cur` is a macro invocation with equal extent, `cur` itself is one
        // written node spelling `range`).
        if stop_at_equal_written(cur.flags, cur.extent, range) {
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
            return Ok(Hole::ListRun { path: NodePath(path), start, end });
        }

        // Tie rule 1: an implicit node is never a hole.
        if !cur.flags.written() {
            return Err(TreeError::Unaligned);
        }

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
        Ok((s, e + 1))
    } else {
        let pos = insert_pos.unwrap_or(children.len() as u32);
        Ok((pos, pos))
    }
}

/// Finds the hole for `range` in a [`Spine`] (works seamlessly on both
/// `SpineBody::Pruned` and `SpineBody::FullTree`).
///
/// Rejects with [`TreeError::SpineTooShallow`] if the spine stops above the
/// node `locate` must reach.
pub fn locate_in_spine(spine: &Spine, range: ByteRange) -> Result<Hole, TreeError> {
    match &spine.body {
        SpineBody::FullTree(root) => locate_in_tree_node(root, range),
        SpineBody::Pruned(root) => locate_in_spine_node(root, range),
    }
}

fn locate_in_spine_node(root: &SpineNode, range: ByteRange) -> Result<Hole, TreeError> {
    let root_bounds = spine_node_bounds(root);
    if !node_covers(root.extent, root_bounds, range) {
        return Err(TreeError::OutOfBounds);
    }

    let mut cur = root;
    let mut path = Vec::new();

    loop {
        // Tie rule 2: outermost of equal-extent written nodes.
        if stop_at_equal_written(cur.flags, cur.extent, range) {
            return Ok(Hole::Node { path: NodePath(path) });
        }

        if let Some(merkle) = cur.children.as_deref() {
            // Find every child in `merkle` that covers `range`.
            let mut covering: Option<(u32, &SpineNode)> = None;
            find_covering_in_merkle(merkle, 0, range, &mut covering)?;

            if let Some((idx, child)) = covering {
                path.push(idx);
                cur = child;
                continue;
            }
        }

        // Zero children cover `range`: stop at `cur`.
        if stop_as_list_run(cur.flags, cur.extent, range) {
            let (start, end) = match cur.children.as_deref() {
                None => (0, 0),
                Some(merkle) => find_list_run_in_merkle(merkle, cur.child_count, range)?,
            };
            return Ok(Hole::ListRun { path: NodePath(path), start, end });
        }

        // Tie rule 1: an implicit node is never a hole.
        if !cur.flags.written() {
            return Err(TreeError::Unaligned);
        }

        return Ok(Hole::Node { path: NodePath(path) });
    }
}

/// Computes the subtree bounding box of an expanded [`SpineNode`] from its
/// own extent and its immediate Merkle root's bounds.
pub(crate) fn spine_node_bounds(node: &SpineNode) -> Option<(u32, u32)> {
    let own = node.extent.map(RelExtent::bounds);
    let children = node.children.as_deref().and_then(merkle_bounds);
    super::merkle::union_bounds(own, children)
}

pub(crate) fn merkle_bounds(m: &SpineMerkle) -> Option<(u32, u32)> {
    match m {
        SpineMerkle::Pruned { bounds, .. } => *bounds,
        SpineMerkle::Leaf(node) => spine_node_bounds(node),
        SpineMerkle::Branch { left, right } => {
            super::merkle::union_bounds(merkle_bounds(left), merkle_bounds(right))
        }
    }
}

pub(crate) fn merkle_count(m: &SpineMerkle) -> u32 {
    match m {
        SpineMerkle::Pruned { count, .. } => *count,
        SpineMerkle::Leaf(_) => 1,
        SpineMerkle::Branch { left, right } => merkle_count(left) + merkle_count(right),
    }
}

/// Walks a [`SpineMerkle`] to locate any child covering `range`.
///
/// - If a `Pruned` subtree's bounding box covers `range`, returns
///   [`TreeError::SpineTooShallow`] (a child inside might cover `range`).
/// - If two or more children cover `range`, returns [`TreeError::Unaligned`].
fn find_covering_in_merkle<'a>(
    merkle: &'a SpineMerkle,
    base_idx: u32,
    range: ByteRange,
    found: &mut Option<(u32, &'a SpineNode)>,
) -> Result<(), TreeError> {
    let mut stack = vec![(merkle, base_idx)];
    while let Some((m, idx)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { bounds, .. } => {
                if covers_bounds(*bounds, range) {
                    return Err(TreeError::SpineTooShallow);
                }
            }
            SpineMerkle::Leaf(node) => {
                let nb = spine_node_bounds(node);
                if node_covers(node.extent, nb, range) {
                    if found.is_some() {
                        return Err(TreeError::Unaligned);
                    }
                    *found = Some((idx, node));
                }
            }
            SpineMerkle::Branch { left, right } => {
                // Prune branches whose bounding box cannot cover `range`.
                let l_count = merkle_count(left);
                if covers_bounds(merkle_bounds(right), range) {
                    stack.push((right, idx + l_count));
                }
                if covers_bounds(merkle_bounds(left), range) {
                    stack.push((left, idx));
                }
            }
        }
    }
    Ok(())
}

/// Finds the exact run `[start..end)` of children touched by `range` inside a
/// list node's [`SpineMerkle`], rejecting [`TreeError::SpineTooShallow`] if any
/// pruned subtree straddles the run's boundary or could cover `range`.
fn find_list_run_in_merkle(
    root: &SpineMerkle,
    total_count: u32,
    range: ByteRange,
) -> Result<(u32, u32), TreeError> {
    if total_count == 0 {
        return Ok((0, 0));
    }

    if range.is_empty() {
        let p = range.offset;
        // Walk down to find the exact gap index where left.max_hi <= p <= right.min_lo.
        let mut stack = vec![(root, 0u32)];
        let mut insert_pos = total_count;
        while let Some((m, idx)) = stack.pop() {
            match m {
                SpineMerkle::Pruned { bounds, .. } => {
                    if let Some((lo, hi)) = *bounds {
                        if lo < p && p < hi {
                            return Err(TreeError::SpineTooShallow);
                        }
                        if lo >= p {
                            insert_pos = insert_pos.min(idx);
                        }
                    }
                }
                SpineMerkle::Leaf(node) => {
                    if let Some((lo, hi)) =
                        node.extent.map(RelExtent::bounds).or_else(|| spine_node_bounds(node))
                    {
                        if lo < p && p < hi {
                            return Err(TreeError::Unaligned);
                        }
                        if lo >= p {
                            insert_pos = insert_pos.min(idx);
                        }
                    }
                }
                SpineMerkle::Branch { left, right } => {
                    let l_count = merkle_count(left);
                    // Push right first so left is processed first.
                    stack.push((right, idx + l_count));
                    stack.push((left, idx));
                }
            }
        }
        return Ok((insert_pos, insert_pos));
    }

    // Non-empty range `[r_lo, r_hi)`.
    let r_lo = range.offset;
    let r_hi = range.end();
    let mut first_touched: Option<u32> = None;
    let mut last_touched: Option<u32> = None;
    let mut insert_pos: Option<u32> = None;

    let mut stack = vec![(root, 0u32)];
    while let Some((m, idx)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { count, bounds, .. } => {
                let Some((lo, hi)) = *bounds else { continue };
                if hi <= r_lo {
                    // Entirely before `range`.
                    continue;
                }
                if lo >= r_hi {
                    // Entirely after `range`.
                    insert_pos = Some(insert_pos.map_or(idx, |cur| cur.min(idx)));
                    continue;
                }
                // Overlaps `range`.
                if covers_interval(lo, hi, range) {
                    return Err(TreeError::SpineTooShallow);
                }
                if r_lo <= lo && hi <= r_hi {
                    // Strictly contained in `range`: every leaf in `[idx..idx+count)`
                    // is touched and none can cover `range`.
                    let end_i = idx + *count - 1;
                    first_touched = Some(first_touched.map_or(idx, |cur| cur.min(idx)));
                    last_touched = Some(last_touched.map_or(end_i, |cur| cur.max(end_i)));
                } else if *count == 1 {
                    // Single leaf straddling an endpoint without covering `range`.
                    first_touched = Some(first_touched.map_or(idx, |cur| cur.min(idx)));
                    last_touched = Some(last_touched.map_or(idx, |cur| cur.max(idx)));
                } else {
                    // Multi-leaf pruned subtree straddling a boundary: must be expanded!
                    return Err(TreeError::SpineTooShallow);
                }
            }
            SpineMerkle::Leaf(node) => {
                let Some((lo, hi)) =
                    node.extent.map(RelExtent::bounds).or_else(|| spine_node_bounds(node))
                else {
                    continue;
                };
                if touches_interval(lo, hi, range) {
                    first_touched = Some(first_touched.map_or(idx, |cur| cur.min(idx)));
                    last_touched = Some(last_touched.map_or(idx, |cur| cur.max(idx)));
                } else if lo >= r_hi {
                    insert_pos = Some(insert_pos.map_or(idx, |cur| cur.min(idx)));
                }
            }
            SpineMerkle::Branch { left, right } => {
                let l_count = merkle_count(left);
                // Only skip if strictly disjoint AND we still record `insert_pos`
                // for subtrees strictly after `range`.
                stack.push((right, idx + l_count));
                stack.push((left, idx));
            }
        }
    }

    match (first_touched, last_touched) {
        (Some(s), Some(e)) => Ok((s, e + 1)),
        _ => Ok((insert_pos.unwrap_or(total_count), insert_pos.unwrap_or(total_count))),
    }
}
