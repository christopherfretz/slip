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

/// Fast path for [`SpineNode`]: checks `node.extent` first in O(1) before
/// scanning `node.children` for subtree bounds.
#[inline]
fn spine_node_covers(node: &SpineNode, range: ByteRange) -> bool {
    if node.extent.is_some_and(|ext| covers_interval(ext.offset, ext.end(), range)) {
        return true;
    }
    covers_bounds(spine_node_bounds(node), range)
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

        // WA6: never return a node whose own extent is missing or does not
        // cover `range` (we only descended here because its `bounds` covered
        // `range`, e.g. a node whose extent is narrower than its spelling).
        let Some(ext) = cur.extent else {
            return Err(TreeError::Unaligned);
        };
        if !covers_interval(ext.offset, ext.end(), range) {
            return Err(TreeError::Unaligned);
        }

        // WA6: if a non-empty sub-range of `cur` overlaps any child (for
        // example `int e` in a range-for when `decl_extents` is disabled so
        // the `VarDecl` extent starts at `e`), return `Unaligned` rather than
        // enlarging the hole to the entire parent node.
        if !range.is_empty() && ext.range() != range {
            for child in &cur.children {
                if let Some((lo, hi)) = child.bounds.or_else(|| child.extent.map(RelExtent::bounds))
                    && touches_interval(lo, hi, range)
                {
                    return Err(TreeError::Unaligned);
                }
            }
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
    if !spine_node_covers(root, range) {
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

        // WA6: never return a node whose own extent is missing or does not cover `range`.
        let Some(ext) = cur.extent else {
            return Err(TreeError::Unaligned);
        };
        if !covers_interval(ext.offset, ext.end(), range) {
            return Err(TreeError::Unaligned);
        }

        // WA6: mirror the non-list straddling-child guard from `locate_in_tree_node`.
        if !range.is_empty()
            && ext.range() != range
            && let Some(merkle) = cur.children.as_deref()
        {
            check_no_child_touches_in_merkle(merkle, range)?;
        }

        return Ok(Hole::Node { path: NodePath(path) });
    }
}

/// Rejects if any child in `merkle` overlaps `range` (or a pruned multi-leaf
/// subtree could overlap `range` or has `any_unknown`).
fn check_no_child_touches_in_merkle(
    merkle: &SpineMerkle,
    range: ByteRange,
) -> Result<(), TreeError> {
    let mut stack = vec![merkle];
    while let Some(m) = stack.pop() {
        match m {
            SpineMerkle::Pruned { count, bounds, any_unknown, .. } => {
                if *any_unknown {
                    return Err(TreeError::SpineTooShallow);
                }
                if let Some((lo, hi)) = *bounds
                    && touches_interval(lo, hi, range)
                {
                    if *count == 1 {
                        return Err(TreeError::Unaligned);
                    }
                    return Err(TreeError::SpineTooShallow);
                }
            }
            SpineMerkle::Leaf(node) => {
                if let Some((lo, hi)) =
                    spine_node_bounds(node).or_else(|| node.extent.map(RelExtent::bounds))
                    && touches_interval(lo, hi, range)
                {
                    return Err(TreeError::Unaligned);
                }
            }
            SpineMerkle::Branch { left, right } => {
                stack.push(right);
                stack.push(left);
            }
        }
    }
    Ok(())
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
) -> Result<(), TreeError> {
    let mut stack = vec![(merkle, base_idx)];
    while let Some((m, idx)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { bounds, any_unknown, .. } => {
                if *any_unknown || covers_bounds(*bounds, range) {
                    return Err(TreeError::SpineTooShallow);
                }
            }
            SpineMerkle::Leaf(node) => {
                if spine_node_covers(node, range) {
                    if found.is_some() {
                        return Err(TreeError::Unaligned);
                    }
                    *found = Some((idx, node));
                }
            }
            SpineMerkle::Branch { left, right } => {
                // Prune branches that neither contain a pruned `any_unknown`
                // nor have bounds covering `range`.
                let l_count = merkle_count(left);
                if merkle_has_pruned_unknown(right) || covers_bounds(merkle_bounds(right), range) {
                    stack.push((right, idx + l_count));
                }
                if merkle_has_pruned_unknown(left) || covers_bounds(merkle_bounds(left), range) {
                    stack.push((left, idx));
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
) -> Result<(u32, u32), TreeError> {
    // Walk down to find the exact gap index where left.max_hi <= p <= right.min_lo.
    let mut stack = vec![(root, 0u32)];
    let mut insert_pos = total_count;
    while let Some((m, idx)) = stack.pop() {
        match m {
            SpineMerkle::Pruned { bounds, any_unknown, .. } => {
                if *any_unknown {
                    return Err(TreeError::SpineTooShallow);
                }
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
    Ok((insert_pos, insert_pos))
}

/// Finds the exact run `[start..end)` of children touched by `range` inside a
/// list node's [`SpineMerkle`], rejecting [`TreeError::SpineTooShallow`] if any
/// pruned subtree has `any_unknown`, straddles the run's boundary, or could
/// cover `range`.
fn find_list_run_in_merkle(
    root: &SpineMerkle,
    total_count: u32,
    range: ByteRange,
) -> Result<(u32, u32), TreeError> {
    if total_count == 0 {
        return Ok((0, 0));
    }

    if range.is_empty() {
        return find_list_gap_in_merkle(root, total_count, range.offset);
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
