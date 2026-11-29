//! Holed digests, spine construction (with full-tree fallback), spine
//! verification (`check`), holed recomputation from a spine, and authenticated
//! copy-source lookup (`spec/digest.md`, `08` §9.2, WP-185).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;

use super::locate::{
    covers_bounds, covers_interval, locate_in_spine, locate_in_tree, locate_in_tree_node,
    merkle_bounds, merkle_count, node_covers, spine_node_bounds, touches_interval,
};
use super::merkle::{
    ByteRange, CopySource, EntityTree, ExprHoleInfo, Hole, MerkleT, RelExtent, Spine, SpineBody,
    SpineMerkle, SpineNode, TreeError, TreeNode, ValueCategoryTag, empty_t_root, expr_hole_digest,
    hole_digest, hole_sl2, list_t_hash, merkle_summary, merkle_t_hash, node_t_hash,
    recompute_spine_node, recompute_spine_node_checked, recompute_tree_node, run_copy_digest,
};
use super::sl2::Sl2;
use crate::Cause;

/// Structured hole set organized as a prefix trie over [`NodePath`] so both
/// `holed` (on a tree) and `holed_from_spine` (on a spine) run in one pass
/// (`O(holes * depth * log fan-out)`).
#[derive(Default)]
struct HoleTrie {
    /// This node itself is a whole-node hole.
    is_node_hole: bool,
    /// Disjoint merged list-run holes `(start, end)` on this list node.
    list_runs: Vec<(u32, u32)>,
    /// Child indices that contain holes (whole-node or nested).
    children: BTreeMap<u32, HoleTrie>,
}

impl HoleTrie {
    fn from_holes(holes: &[Hole]) -> Self {
        let mut root = HoleTrie::default();
        for h in holes {
            match h {
                Hole::Node { path } => {
                    let mut cur = &mut root;
                    for &idx in &path.0 {
                        cur = cur.children.entry(idx).or_default();
                    }
                    cur.is_node_hole = true;
                }
                Hole::ListRun { path, start, end } => {
                    let mut cur = &mut root;
                    for &idx in &path.0 {
                        cur = cur.children.entry(idx).or_default();
                    }
                    cur.list_runs.push((*start, *end));
                }
            }
        }
        root.normalize();
        root
    }

    /// Merges adjacent/overlapping list runs iteratively (WA7).
    fn normalize(&mut self) {
        let mut stack = vec![self];
        while let Some(node) = stack.pop() {
            if !node.list_runs.is_empty() {
                node.list_runs.sort_unstable();
                let mut merged: Vec<(u32, u32)> = Vec::with_capacity(node.list_runs.len());
                for (s, e) in node.list_runs.drain(..) {
                    if let Some(last) = merged.last_mut()
                        && s <= last.1
                    {
                        last.1 = last.1.max(e);
                    } else {
                        merged.push((s, e));
                    }
                }
                node.list_runs = merged;
            }
            for child in node.children.values_mut() {
                stack.push(child);
            }
        }
    }

    /// Any whole-node hole on a non-expression child `idx` inside a list node
    /// is merged with `list_runs` as `[idx..idx+1)` so adjacent statement holes
    /// merge cleanly into one `HOLE` marker!
    fn merged_list_runs_for_tree(&self, children: &[TreeNode]) -> Vec<(u32, u32)> {
        let mut runs = self.list_runs.clone();
        for (&idx, sub) in &self.children {
            if sub.is_node_hole
                && let Some(c) = children.get(idx as usize)
                && !c.flags.is_expr()
            {
                runs.push((idx, idx + 1));
            }
        }
        merge_runs(runs)
    }

    fn merged_list_runs_for_spine(&self, merkle: Option<&SpineMerkle>) -> Vec<(u32, u32)> {
        let mut runs = self.list_runs.clone();
        if let Some(m) = merkle {
            for (&idx, sub) in &self.children {
                if sub.is_node_hole
                    && let Some(c) = find_leaf_in_merkle(m, 0, idx)
                    && !c.flags.is_expr()
                {
                    runs.push((idx, idx + 1));
                }
            }
        }
        merge_runs(runs)
    }
}

fn merge_runs(mut runs: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    if runs.len() <= 1 {
        return runs;
    }
    runs.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(runs.len());
    for (s, e) in runs {
        if let Some(last) = merged.last_mut()
            && s <= last.1
        {
            last.1 = last.1.max(e);
        } else {
            merged.push((s, e));
        }
    }
    merged
}

fn find_leaf_in_merkle(merkle: &SpineMerkle, mut base: u32, target: u32) -> Option<&SpineNode> {
    let mut cur = merkle;
    loop {
        match cur {
            SpineMerkle::Pruned { .. } => return None,
            SpineMerkle::Leaf(node) => return (base == target).then_some(node),
            SpineMerkle::Branch { left, right } => {
                let lc = merkle_count(left);
                if target < base + lc {
                    cur = left;
                } else {
                    base += lc;
                    cur = right;
                }
            }
        }
    }
}

/// Computes the holed tree digest of `tree` with `holes` replaced by hole
/// markers (`08` §9.2 rule 2 & 5).
pub fn holed(tree: &EntityTree, holes: &[Hole]) -> Result<Digest, TreeError> {
    if let Some(c) = tree.cause {
        return Err(TreeError::Indeterminate(c));
    }
    if holes.is_empty() {
        return Ok(tree.t_root);
    }
    let hole_trie = HoleTrie::from_holes(holes);
    holed_tree_node(&tree.root, Some(&hole_trie))
}

/// Locates each place in `places` inside `tree`, then computes [`holed`].
pub fn holed_at_places(tree: &EntityTree, places: &[ByteRange]) -> Result<Digest, TreeError> {
    if let Some(c) = tree.cause {
        return Err(TreeError::Indeterminate(c));
    }
    if places.is_empty() {
        return Ok(tree.t_root);
    }
    let mut holes = Vec::with_capacity(places.len());
    for &p in places {
        holes.push(locate_in_tree(tree, p)?);
    }
    holed(tree, &holes)
}

/// Hole marker digest for a whole node `n`.
fn node_hole_marker(expr_info: Option<ExprHoleInfo>) -> Digest {
    match expr_info {
        Some(info) => expr_hole_digest(info),
        None => hole_digest(),
    }
}

/// Absorbed `LValueToRValue` hole marker (`08` §9.2 rule 5): when an
/// `ImplicitCastExpr(LValueToRValue)` of scalar type directly wraps a child
/// (or a chain of `TRANSPARENT_PAREN` nodes) that is itself a hole, the cast
/// is absorbed into the hole with the cast's converted type and `PrValue`.
fn absorbed_l2r_hole(node_expr_info: Option<ExprHoleInfo>) -> Result<Digest, TreeError> {
    let info = node_expr_info.ok_or(TreeError::Malformed("L2R_SCALAR node missing expr_info"))?;
    Ok(expr_hole_digest(ExprHoleInfo { ty: info.ty, value_category: ValueCategoryTag::PrValue }))
}

/// SF4: whether `node` is a `Hole::Node`, or a chain of `TRANSPARENT_PAREN`
/// single-child nodes leading to a `Hole::Node` (iterative).
fn is_direct_or_paren_hole_tree(mut node: &TreeNode, mut trie: &HoleTrie) -> bool {
    loop {
        if trie.is_node_hole {
            return true;
        }
        if node.flags.transparent_paren() && node.children.len() == 1 {
            let Some(sub) = trie.children.get(&0) else {
                return false;
            };
            node = &node.children[0];
            trie = sub;
            continue;
        }
        return false;
    }
}

/// SF4: spine counterpart of [`is_direct_or_paren_hole_tree`] (iterative).
fn is_direct_or_paren_hole_spine(mut node: &SpineNode, mut trie: &HoleTrie) -> bool {
    loop {
        if trie.is_node_hole {
            return true;
        }
        if node.flags.transparent_paren() && node.child_count == 1 {
            let Some(sub) = trie.children.get(&0) else {
                return false;
            };
            let Some(merkle) = node.children.as_deref() else {
                return false;
            };
            let Some(child) = find_leaf_in_merkle(merkle, 0, 0) else {
                return false;
            };
            node = child;
            trie = sub;
            continue;
        }
        return false;
    }
}

/// Iterative holed-digest computation on a `TreeNode` (safe for 5,000-deep chains).
fn holed_tree_node(root: &TreeNode, root_trie: Option<&HoleTrie>) -> Result<Digest, TreeError> {
    enum Task<'a> {
        Enter(&'a TreeNode, Option<&'a HoleTrie>),
        FinishNonList(&'a TreeNode),
        FinishList(&'a TreeNode, Vec<(u32, u32)>, Vec<u32>),
    }

    let mut tasks: Vec<Task<'_>> = vec![Task::Enter(root, root_trie)];
    let mut vals: Vec<Digest> = Vec::new();

    while let Some(task) = tasks.pop() {
        match task {
            Task::Enter(n, trie) => {
                let Some(t) = trie else {
                    vals.push(n.t_digest);
                    continue;
                };
                if t.is_node_hole {
                    vals.push(node_hole_marker(n.expr_info));
                    continue;
                }
                // Rule 5 (SF4): absorb `ImplicitCastExpr(LValueToRValue)` of scalar
                // type when its sole child (through any transparent paren chain) is
                // a hole.
                if n.flags.l2r_scalar()
                    && n.children.len() == 1
                    && t.children
                        .get(&0)
                        .is_some_and(|c| is_direct_or_paren_hole_tree(&n.children[0], c))
                {
                    vals.push(absorbed_l2r_hole(n.expr_info)?);
                    continue;
                }
                if n.children.is_empty() {
                    if n.flags.is_list() && !t.list_runs.is_empty() {
                        // Gap hole `[0..0)` in an empty list!
                        vals.push(list_t_hash(&n.shallow, &hole_sl2()));
                    } else {
                        vals.push(n.t_digest);
                    }
                    continue;
                }
                if n.flags.is_list() {
                    let runs = t.merged_list_runs_for_tree(&n.children);
                    // Identify unmodified indices that have nested child holes.
                    let mut nested_indices: Vec<u32> = Vec::new();
                    for (&idx, sub) in &t.children {
                        if !index_in_runs(idx, &runs) && (idx as usize) < n.children.len() {
                            nested_indices.push(idx);
                            let _ = sub;
                        }
                    }
                    tasks.push(Task::FinishList(n, runs, nested_indices.clone()));
                    for &idx in nested_indices.iter().rev() {
                        let sub = t.children.get(&idx);
                        tasks.push(Task::Enter(&n.children[idx as usize], sub));
                    }
                } else {
                    tasks.push(Task::FinishNonList(n));
                    for (i, c) in n.children.iter().enumerate().rev() {
                        let sub = t.children.get(&(i as u32));
                        tasks.push(Task::Enter(c, sub));
                    }
                }
            }
            Task::FinishNonList(n) => {
                let k = n.children.len();
                let start = vals.len() - k;
                let child_digests: Vec<Digest> = vals.drain(start..).collect();
                let d = if n.flags.transparent_paren() && k == 1 {
                    child_digests[0]
                } else {
                    let m = merkle_t_from_digests(&child_digests);
                    node_t_hash(&n.shallow, &m)
                };
                vals.push(d);
            }
            Task::FinishList(n, runs, nested_indices) => {
                let k = nested_indices.len();
                let start = vals.len() - k;
                let nested_vals: Vec<Digest> = vals.drain(start..).collect();
                let mut overrides: BTreeMap<u32, Digest> = BTreeMap::new();
                for (idx, d) in nested_indices.into_iter().zip(nested_vals) {
                    overrides.insert(idx, d);
                }
                let product = eval_tree_list_sl2(&n.children, &runs, &overrides);
                vals.push(list_t_hash(&n.shallow, &product));
            }
        }
    }

    vals.pop().ok_or(TreeError::Malformed("empty holed evaluation stack"))
}

fn index_in_runs(idx: u32, runs: &[(u32, u32)]) -> bool {
    runs.iter().any(|&(s, e)| s <= idx && idx < e)
}

fn merkle_t_from_digests(slice: &[Digest]) -> Digest {
    if slice.is_empty() {
        return empty_t_root();
    }
    if slice.len() == 1 {
        return slice[0];
    }
    let mid = slice.len() / 2;
    let l = merkle_t_from_digests(&slice[..mid]);
    let r = merkle_t_from_digests(&slice[mid..]);
    merkle_t_hash(&l, &r)
}

fn eval_tree_list_sl2(
    children: &[TreeNode],
    runs: &[(u32, u32)],
    overrides: &BTreeMap<u32, Digest>,
) -> Sl2 {
    let n = children.len() as u32;
    let hole_m = hole_sl2();
    let mut acc = Sl2::IDENTITY;
    let mut cursor = 0u32;

    for &(s, e) in runs {
        for idx in cursor..s.min(n) {
            let d = overrides.get(&idx).copied().unwrap_or(children[idx as usize].t_digest);
            acc = acc.mul(&Sl2::from_digest(&d));
        }
        acc = acc.mul(&hole_m);
        cursor = e.min(n);
    }
    for idx in cursor..n {
        let d = overrides.get(&idx).copied().unwrap_or(children[idx as usize].t_digest);
        acc = acc.mul(&Sl2::from_digest(&d));
    }
    acc
}

// ---------------------------------------------------------------------------
// Spine construction (with full-tree fallback)

/// Minimum canonical wire byte size of one `TreeNode` (`NodeHead` has 32 B
/// shallow digest, 1 B flags, 1 B extent option tag, and at least 1 B for the
/// `child_count` varint). Used by [`spine`] to guarantee the exact fallback
/// rule without serialising huge trees when the pruned spine is already
/// provably smaller.
const MIN_TREE_NODE_BYTES: usize = 35;

/// Builds a [`Spine`] for `tree` covering `places` (sites and every copy
/// source inside a site). Chooses [`SpineBody::FullTree`] if and only if the
/// full authenticated tree's canonical serialised byte length is `<=` the
/// pruned spine's (`08` §9.2 "Sharing and bounds", SF6).
pub fn spine(tree: &EntityTree, places: &[ByteRange]) -> Result<Spine, TreeError> {
    if let Some(c) = tree.cause {
        return Err(TreeError::Indeterminate(c));
    }
    let mut sorted = places.to_vec();
    sorted.sort();
    sorted.dedup();

    // Validate every place locates cleanly in `tree` before building.
    let mut holes = Vec::with_capacity(sorted.len());
    for &p in &sorted {
        holes.push(locate_in_tree(tree, p)?);
    }

    let pruned_root = build_pruned_spine_node(&tree.root, &sorted);
    let pruned_spine = Spine { places: sorted.clone(), body: SpineBody::Pruned(pruned_root) };

    // Exact byte-size fallback (SF6): every `TreeNode` encodes at least
    // `MIN_TREE_NODE_BYTES` (35 B), so if `pruned_len < total_tree_nodes * 35`
    // then `pruned_len < full_len` holds unconditionally without serialising
    // the full tree. Otherwise compare exact canonical byte lengths.
    let total_tree_nodes = count_tree_nodes(&tree.root);
    let pruned_len = pruned_spine.encode().len();
    if pruned_len >= total_tree_nodes.saturating_mul(MIN_TREE_NODE_BYTES) {
        let full_spine = Spine { places: sorted, body: SpineBody::FullTree(tree.root.clone()) };
        let full_len = full_spine.encode().len();
        if full_len <= pruned_len {
            return Ok(full_spine);
        }
    }

    Ok(pruned_spine)
}

fn count_tree_nodes(root: &TreeNode) -> usize {
    let mut count = 0usize;
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        count += 1;
        for c in &n.children {
            stack.push(c);
        }
    }
    count
}

/// Builds the minimal pruned [`SpineNode`] for `root` covering all `places`
/// (iterative so 5,000-deep chains never overflow the Rust stack).
#[allow(clippy::too_many_lines, reason = "iterative stack machine building pruned SpineNode")]
fn build_pruned_spine_node(root: &TreeNode, places: &[ByteRange]) -> SpineNode {
    // Iterative construction: each `TreeNode` that needs expansion produces a
    // `SpineNode` whose `children` Merkle tree expands only the paths needed
    // to locate every place in `active_places` and authenticate bracketing leaves.
    enum Task<'a> {
        EnterNode(&'a TreeNode, Vec<ByteRange>),
        FinishNode(&'a TreeNode),
        EnterMerkle {
            children: &'a [TreeNode],
            lo: usize,
            hi: usize,
            is_list: bool,
            /// Places that descend into a child of this node.
            active: Vec<ByteRange>,
            /// Places that stop at this node (non-list or list) without matching
            /// Tie Rule 2, so multi-child union bounds must still be split (SF5)
            /// and `any_unknown` pruned subtrees expanded (SF2).
            stop_places: Vec<ByteRange>,
            /// Child indices that MUST be expanded to `Leaf`.
            expand_leaves: BTreeSet<usize>,
            /// List-run places whose boundary falls inside `[lo..hi)`.
            list_places: Vec<ByteRange>,
        },
        FinishBranch,
        FinishLeaf,
    }

    enum Out {
        Node(SpineNode),
        Merkle(SpineMerkle),
    }

    let mut tasks = vec![Task::EnterNode(root, places.to_vec())];
    let mut outs: Vec<Out> = Vec::new();

    while let Some(task) = tasks.pop() {
        match task {
            Task::EnterNode(n, active) => {
                if n.children.is_empty() {
                    outs.push(Out::Node(SpineNode {
                        shallow: n.shallow,
                        flags: n.flags,
                        extent: n.extent,
                        expr_info: n.expr_info,
                        child_count: 0,
                        children: None,
                    }));
                    continue;
                }

                // Partition `active` places:
                // - Places where Tie Rule 2 stops right at `n` need NO descent
                //   into `n`'s children (unless another place in `active` goes
                //   deeper, e.g., a copy source inside this site!).
                // - Places that descend into a child `i` mark `i` for expansion
                //   and pass that place down to child `i`.
                // - Places where NO child covers `p` go into `stop_places` (so
                //   union bounds covering/touching `p` are split in `EnterMerkle`,
                //   preventing spurious `SpineTooShallow` on zero-length boundary
                //   insertions like `g|(1)`, SF5) AND into `list_places` when `n`
                //   is a list!
                let mut per_child: BTreeMap<usize, Vec<ByteRange>> = BTreeMap::new();
                let mut stop_places: Vec<ByteRange> = Vec::new();
                let mut list_places: Vec<ByteRange> = Vec::new();

                for &p in &active {
                    if n.flags.written()
                        && !n.flags.synthetic_list()
                        && !p.is_empty()
                        && n.extent.is_some_and(|e| e.range() == p)
                    {
                        // Stops at `n` by Tie Rule 2.
                        continue;
                    }
                    let mut covering_idx: Option<usize> = None;
                    let mut multi = false;
                    for (i, c) in n.children.iter().enumerate() {
                        if node_covers(c.extent, c.bounds, p) {
                            if covering_idx.is_some() {
                                multi = true;
                                break;
                            }
                            covering_idx = Some(i);
                        }
                    }
                    if multi {
                        for (i, c) in n.children.iter().enumerate() {
                            if node_covers(c.extent, c.bounds, p) {
                                per_child.entry(i).or_default().push(p);
                            }
                        }
                    } else if let Some(idx) = covering_idx {
                        per_child.entry(idx).or_default().push(p);
                    } else {
                        stop_places.push(p);
                        if n.flags.is_list() {
                            list_places.push(p);
                        }
                    }
                }

                let expand_leaves: BTreeSet<usize> = per_child.keys().copied().collect();

                tasks.push(Task::FinishNode(n));
                tasks.push(Task::EnterMerkle {
                    children: &n.children,
                    lo: 0,
                    hi: n.children.len(),
                    is_list: n.flags.is_list(),
                    active: per_child_encode_places(&per_child),
                    stop_places,
                    expand_leaves,
                    list_places,
                });
            }
            Task::FinishNode(n) => {
                let Some(Out::Merkle(m)) = outs.pop() else {
                    unreachable!("merkle always pushed before FinishNode");
                };
                outs.push(Out::Node(SpineNode {
                    shallow: n.shallow,
                    flags: n.flags,
                    extent: n.extent,
                    expr_info: n.expr_info,
                    child_count: u32::try_from(n.children.len()).unwrap_or(u32::MAX),
                    children: Some(Box::new(m)),
                }));
            }
            Task::EnterMerkle {
                children,
                lo,
                hi,
                is_list,
                active,
                stop_places,
                expand_leaves,
                list_places,
            } => {
                let slice = &children[lo..hi];
                let count = slice.len();
                let summary = merkle_summary(slice, is_list);

                // Does any leaf inside `[lo..hi)` need expansion?
                let has_expanded_leaf = expand_leaves.range(lo..hi).next().is_some();

                // SF2: if any place inspects this level and this subtree has
                // `any_unknown`, split/expand so `locate_in_spine` never hits
                // a `Pruned { any_unknown: true }` block.
                let has_any_place =
                    !active.is_empty() || !stop_places.is_empty() || !list_places.is_empty();
                let needs_unknown_split = has_any_place && summary.any_unknown;

                // Does any `list_place` require splitting `[lo..hi)`?
                let needs_list_split = list_places.iter().any(|&p| {
                    let Some((b_lo, b_hi)) = summary.bounds else { return false };
                    if p.is_empty() {
                        b_lo < p.offset && p.offset < b_hi
                    } else {
                        let overlaps = b_lo < p.end() && p.offset < b_hi;
                        if !overlaps {
                            return false;
                        }
                        if covers_interval(b_lo, b_hi, p) {
                            return true;
                        }
                        let contained = p.offset <= b_lo && b_hi <= p.end();
                        !contained && count > 1
                    }
                });

                // Does any active descending place fall inside `summary.bounds`?
                let needs_active_split = active.iter().any(|&p| covers_bounds(summary.bounds, p));

                // SF5 + WA6: does any stopping place at this parent fall inside
                // a multi-child union `summary.bounds` (or touch it on a
                // non-list parent)? Splitting isolates the disjoint children so
                // `locate_in_spine` never sees a false covering/touching union.
                let needs_stop_split = count > 1
                    && stop_places.iter().any(|&p| {
                        let Some((b_lo, b_hi)) = summary.bounds else { return false };
                        covers_interval(b_lo, b_hi, p)
                            || (!is_list && !p.is_empty() && touches_interval(b_lo, b_hi, p))
                    });

                if !has_expanded_leaf
                    && !needs_unknown_split
                    && !needs_list_split
                    && !needs_active_split
                    && !needs_stop_split
                {
                    outs.push(Out::Merkle(SpineMerkle::Pruned {
                        count: count as u32,
                        t: summary.t,
                        a: summary.a,
                        bounds: summary.bounds,
                        any_unknown: summary.any_unknown,
                    }));
                    continue;
                }

                if count == 1 {
                    // Expand this single child node!
                    let child = &children[lo];
                    let child_places: Vec<ByteRange> = active
                        .iter()
                        .copied()
                        .filter(|&p| node_covers(child.extent, child.bounds, p))
                        .collect();
                    tasks.push(Task::FinishLeaf);
                    tasks.push(Task::EnterNode(child, child_places));
                    continue;
                }

                let mid = lo + count / 2;
                tasks.push(Task::FinishBranch);
                tasks.push(Task::EnterMerkle {
                    children,
                    lo: mid,
                    hi,
                    is_list,
                    active: active.clone(),
                    stop_places: stop_places.clone(),
                    expand_leaves: expand_leaves.clone(),
                    list_places: list_places.clone(),
                });
                tasks.push(Task::EnterMerkle {
                    children,
                    lo,
                    hi: mid,
                    is_list,
                    active,
                    stop_places,
                    expand_leaves,
                    list_places,
                });
            }
            Task::FinishLeaf => {
                let Some(Out::Node(node)) = outs.pop() else {
                    unreachable!("node always pushed before FinishLeaf");
                };
                outs.push(Out::Merkle(SpineMerkle::Leaf(Box::new(node))));
            }
            Task::FinishBranch => {
                let Some(Out::Merkle(right)) = outs.pop() else {
                    unreachable!("right merkle always pushed");
                };
                let Some(Out::Merkle(left)) = outs.pop() else {
                    unreachable!("left merkle always pushed");
                };
                outs.push(Out::Merkle(SpineMerkle::Branch {
                    left: Box::new(left),
                    right: Box::new(right),
                }));
            }
        }
    }

    match outs.pop() {
        Some(Out::Node(n)) => n,
        _ => unreachable!("root always produces SpineNode"),
    }
}

fn per_child_encode_places(per_child: &BTreeMap<usize, Vec<ByteRange>>) -> Vec<ByteRange> {
    let mut out: Vec<ByteRange> = per_child.values().flatten().copied().collect();
    out.sort();
    out.dedup();
    out
}

// ---------------------------------------------------------------------------
// Checking and using a spine

/// Verifies `spine` against `(expected_tree_root, expected_auth_root)` by
/// recomputing BOTH roots with no hole. Also rejects indeterminate trees and
/// `FullTree` nodes whose in-memory cached summaries disagree with recomputed
/// values (SF1).
pub fn check(
    spine: &Spine,
    expected_tree_root: Digest,
    expected_auth_root: Digest,
) -> Result<(), TreeError> {
    let (recomputed_t, recomputed_a, any_indeterminate, caches_valid) = match &spine.body {
        SpineBody::FullTree(root) => {
            let s = recompute_tree_node(root)?;
            (s.t_digest, s.a_digest, s.any_indeterminate, s.caches_valid)
        }
        SpineBody::Pruned(root) => {
            let ((t, a, _, _), any_indet) = recompute_spine_node_checked(root)?;
            (t, a, any_indet, true)
        }
    };
    if recomputed_t != expected_tree_root {
        return Err(TreeError::TreeRootMismatch);
    }
    if recomputed_a != expected_auth_root {
        return Err(TreeError::AuthRootMismatch);
    }
    if any_indeterminate {
        return Err(TreeError::Indeterminate(Cause::Unaccounted("tree/indeterminate")));
    }
    if !caches_valid {
        return Err(TreeError::Malformed("TreeNode cached summary disagrees with children"));
    }
    Ok(())
}

/// Verifies `spine` against `(expected_tree_root, expected_auth_root)`, locates
/// every byte range in `site_places` directly inside `spine` (never trusting
/// any caller-supplied node), and recomputes the holed digest for that subset.
pub fn holed_from_spine(
    spine: &Spine,
    expected_tree_root: Digest,
    expected_auth_root: Digest,
    site_places: &[ByteRange],
) -> Result<Digest, TreeError> {
    check(spine, expected_tree_root, expected_auth_root)?;
    if site_places.is_empty() {
        return Ok(expected_tree_root);
    }
    let mut holes = Vec::with_capacity(site_places.len());
    for &p in site_places {
        holes.push(locate_in_spine(spine, p)?);
    }
    let hole_trie = HoleTrie::from_holes(&holes);
    match &spine.body {
        SpineBody::FullTree(root) => holed_tree_node(root, Some(&hole_trie)),
        SpineBody::Pruned(root) => holed_spine_node(root, Some(&hole_trie)),
    }
}

/// Iterative holed-digest computation on a [`SpineNode`] (matches
/// `holed_tree_node` identically for every subset of holes).
#[allow(clippy::too_many_lines, reason = "iterative stack machine over SpineNode/SpineMerkle")]
fn holed_spine_node(root: &SpineNode, root_trie: Option<&HoleTrie>) -> Result<Digest, TreeError> {
    enum Task<'a> {
        EnterNode(&'a SpineNode, Option<&'a HoleTrie>),
        FinishNonListNode(&'a SpineNode),
        FinishListNode(&'a SpineNode, Vec<(u32, u32)>, Vec<u32>),
        EnterNonListMerkle(&'a SpineMerkle, u32, Option<&'a HoleTrie>),
        FinishNonListBranch,
    }

    let mut tasks: Vec<Task<'_>> = vec![Task::EnterNode(root, root_trie)];
    let mut vals: Vec<Digest> = Vec::new();

    while let Some(task) = tasks.pop() {
        match task {
            Task::EnterNode(n, trie) => {
                let Some(t) = trie else {
                    let (d, _, _, _) = recompute_spine_node(n)?;
                    vals.push(d);
                    continue;
                };
                if t.is_node_hole {
                    vals.push(node_hole_marker(n.expr_info));
                    continue;
                }
                if n.flags.l2r_scalar()
                    && n.child_count == 1
                    && let Some(merkle) = n.children.as_deref()
                    && let Some(child0) = find_leaf_in_merkle(merkle, 0, 0)
                    && t.children.get(&0).is_some_and(|c| is_direct_or_paren_hole_spine(child0, c))
                {
                    vals.push(absorbed_l2r_hole(n.expr_info)?);
                    continue;
                }
                if n.child_count == 0 {
                    if n.flags.is_list() && !t.list_runs.is_empty() {
                        vals.push(list_t_hash(&n.shallow, &hole_sl2()));
                    } else {
                        let (d, _, _, _) = recompute_spine_node(n)?;
                        vals.push(d);
                    }
                    continue;
                }
                let merkle = n
                    .children
                    .as_deref()
                    .ok_or(TreeError::Malformed("missing merkle on non-empty spine node"))?;

                if n.flags.is_list() {
                    let runs = t.merged_list_runs_for_spine(Some(merkle));
                    let mut nested_indices: Vec<u32> = Vec::new();
                    for &idx in t.children.keys() {
                        if !index_in_runs(idx, &runs) && idx < n.child_count {
                            nested_indices.push(idx);
                        }
                    }
                    tasks.push(Task::FinishListNode(n, runs, nested_indices.clone()));
                    for &idx in nested_indices.iter().rev() {
                        let child = find_leaf_in_merkle(merkle, 0, idx)
                            .ok_or(TreeError::SpineTooShallow)?;
                        tasks.push(Task::EnterNode(child, t.children.get(&idx)));
                    }
                } else {
                    tasks.push(Task::FinishNonListNode(n));
                    tasks.push(Task::EnterNonListMerkle(merkle, 0, Some(t)));
                }
            }
            Task::FinishNonListNode(n) => {
                let child_root = vals.pop().ok_or(TreeError::Malformed("non-list stack empty"))?;
                let d = if n.flags.transparent_paren() && n.child_count == 1 {
                    child_root
                } else {
                    node_t_hash(&n.shallow, &child_root)
                };
                vals.push(d);
            }
            Task::EnterNonListMerkle(m, base, parent_trie) => match m {
                SpineMerkle::Pruned { count, t, .. } => {
                    if let Some(pt) = parent_trie
                        && pt.children.range(base..base + *count).next().is_some()
                    {
                        return Err(TreeError::SpineTooShallow);
                    }
                    match t {
                        MerkleT::Hash(h) => vals.push(*h),
                        MerkleT::Sl2(_) => {
                            return Err(TreeError::Malformed("SL_2 in non-list merkle"));
                        }
                    }
                }
                SpineMerkle::Leaf(child) => {
                    let sub = parent_trie.and_then(|pt| pt.children.get(&base));
                    tasks.push(Task::EnterNode(child, sub));
                }
                SpineMerkle::Branch { left, right } => {
                    let lc = merkle_count(left);
                    tasks.push(Task::FinishNonListBranch);
                    tasks.push(Task::EnterNonListMerkle(right, base + lc, parent_trie));
                    tasks.push(Task::EnterNonListMerkle(left, base, parent_trie));
                }
            },
            Task::FinishNonListBranch => {
                let r = vals.pop().ok_or(TreeError::Malformed("branch right empty"))?;
                let l = vals.pop().ok_or(TreeError::Malformed("branch left empty"))?;
                vals.push(merkle_t_hash(&l, &r));
            }
            Task::FinishListNode(n, runs, nested_indices) => {
                let k = nested_indices.len();
                let start = vals.len() - k;
                let nested_vals: Vec<Digest> = vals.drain(start..).collect();
                let mut overrides: BTreeMap<u32, Digest> = BTreeMap::new();
                for (idx, d) in nested_indices.into_iter().zip(nested_vals) {
                    overrides.insert(idx, d);
                }
                let merkle =
                    n.children.as_deref().ok_or(TreeError::Malformed("missing list merkle"))?;
                let product = eval_spine_list_sl2(merkle, n.child_count, &runs, &overrides)?;
                vals.push(list_t_hash(&n.shallow, &product));
            }
        }
    }

    vals.pop().ok_or(TreeError::Malformed("empty spine holed stack"))
}

/// Evaluates the `SL_2(F_p)` product of a list's [`SpineMerkle`] with merged
/// run holes `runs` and nested leaf digest `overrides`.
fn eval_spine_list_sl2(
    merkle: &SpineMerkle,
    n: u32,
    runs: &[(u32, u32)],
    overrides: &BTreeMap<u32, Digest>,
) -> Result<Sl2, TreeError> {
    let hole_m = hole_sl2();
    let mut acc = Sl2::IDENTITY;
    let mut cursor = 0u32;
    for &(s, e) in runs {
        let seg = eval_spine_list_range(merkle, 0, n, cursor, s.min(n), overrides)?;
        acc = acc.mul(&seg).mul(&hole_m);
        cursor = e.min(n);
    }
    let tail = eval_spine_list_range(merkle, 0, n, cursor, n, overrides)?;
    Ok(acc.mul(&tail))
}

/// Evaluates the `SL_2(F_p)` product over index range `[q_lo..q_hi)` inside
/// `merkle` covering `[lo..hi)` iteratively (WA7).
fn eval_spine_list_range(
    root: &SpineMerkle,
    root_lo: u32,
    root_hi: u32,
    root_q_lo: u32,
    root_q_hi: u32,
    overrides: &BTreeMap<u32, Digest>,
) -> Result<Sl2, TreeError> {
    if root_q_lo >= root_q_hi {
        return Ok(Sl2::IDENTITY);
    }
    // In-order left-to-right traversal accumulates the exact non-commutative
    // matrix product `acc = acc * segment`.
    let mut acc = Sl2::IDENTITY;
    let mut stack = vec![(root, root_lo, root_hi, root_q_lo, root_q_hi)];
    while let Some((merkle, lo, hi, q_lo, q_hi)) = stack.pop() {
        if q_lo >= q_hi {
            continue;
        }
        let has_override = overrides.range(lo..hi).next().is_some();
        match merkle {
            SpineMerkle::Pruned { t, .. } => {
                if q_lo <= lo && hi <= q_hi && !has_override {
                    match t {
                        MerkleT::Sl2(m) => acc = acc.mul(m),
                        MerkleT::Hash(_) => {
                            return Err(TreeError::Malformed("hash in list merkle"));
                        }
                    }
                } else {
                    return Err(TreeError::SpineTooShallow);
                }
            }
            SpineMerkle::Leaf(node) => {
                let d = if let Some(&ov) = overrides.get(&lo) {
                    ov
                } else {
                    let (d, _, _, _) = recompute_spine_node(node)?;
                    d
                };
                acc = acc.mul(&Sl2::from_digest(&d));
            }
            SpineMerkle::Branch { left, right } => {
                let mid = lo + merkle_count(left);
                // Push right first so left is popped and multiplied first!
                if q_hi > mid {
                    stack.push((right, mid, hi, q_lo.max(mid), q_hi));
                }
                if q_lo < mid {
                    stack.push((left, lo, mid, q_lo, q_hi.min(mid)));
                }
            }
        }
    }
    Ok(acc)
}

// ---------------------------------------------------------------------------
// Authenticated copy-source lookup

/// Reads the authenticated node digest and extent of a copy source at `place`
/// from `tree`.
pub fn copy_source_from_tree(tree: &EntityTree, place: ByteRange) -> Result<CopySource, TreeError> {
    if let Some(c) = tree.cause {
        return Err(TreeError::Indeterminate(c));
    }
    copy_source_from_tree_node(&tree.root, place)
}

fn copy_source_from_tree_node(root: &TreeNode, place: ByteRange) -> Result<CopySource, TreeError> {
    let hole = locate_in_tree_node(root, place)?;
    match &hole {
        Hole::Node { path } => {
            let node = tree_node_at(root, &path.0).ok_or(TreeError::OutOfBounds)?;
            Ok(CopySource {
                hole,
                node_digest: node.t_digest,
                extent: node.extent,
                expr_info: node.expr_info,
            })
        }
        Hole::ListRun { path, start, end } => {
            let parent = tree_node_at(root, &path.0).ok_or(TreeError::OutOfBounds)?;
            let mut acc = Sl2::IDENTITY;
            let mut bounds: Option<(u32, u32)> = None;
            let mut any_macro = false;
            for idx in *start..*end {
                let c = parent.children.get(idx as usize).ok_or(TreeError::OutOfBounds)?;
                acc = acc.mul(&Sl2::from_digest(&c.t_digest));
                if let Some(ext) = c.extent {
                    bounds = super::merkle::union_bounds(bounds, Some(ext.bounds()));
                    any_macro |= ext.macro_expanded;
                }
            }
            let extent = bounds.map(|(lo, hi)| RelExtent {
                offset: lo,
                len: hi - lo,
                macro_expanded: any_macro,
            });
            Ok(CopySource { hole, node_digest: run_copy_digest(&acc), extent, expr_info: None })
        }
    }
}

/// Verifies `spine` against `(expected_tree_root, expected_auth_root)`, locates
/// `place` inside `spine`, and reads its authenticated node digest and extent.
pub fn copy_source_from_spine(
    spine: &Spine,
    expected_tree_root: Digest,
    expected_auth_root: Digest,
    place: ByteRange,
) -> Result<CopySource, TreeError> {
    check(spine, expected_tree_root, expected_auth_root)?;
    let hole = locate_in_spine(spine, place)?;
    match &spine.body {
        SpineBody::FullTree(root) => copy_source_from_tree_node(root, place),
        SpineBody::Pruned(root) => match &hole {
            Hole::Node { path } => {
                let node = spine_node_at(root, &path.0).ok_or(TreeError::SpineTooShallow)?;
                let (t_digest, _, _, _) = recompute_spine_node(node)?;
                Ok(CopySource {
                    hole,
                    node_digest: t_digest,
                    extent: node.extent,
                    expr_info: node.expr_info,
                })
            }
            Hole::ListRun { path, start, end } => {
                let parent = spine_node_at(root, &path.0).ok_or(TreeError::SpineTooShallow)?;
                let empty = BTreeMap::new();
                let acc = match parent.children.as_deref() {
                    Some(m) => {
                        eval_spine_list_range(m, 0, parent.child_count, *start, *end, &empty)?
                    }
                    None => Sl2::IDENTITY,
                };
                let bounds = parent
                    .children
                    .as_deref()
                    .and_then(|m| range_bounds_in_merkle(m, 0, parent.child_count, *start, *end));
                let extent = bounds.map(|(lo, hi)| RelExtent {
                    offset: lo,
                    len: hi - lo,
                    macro_expanded: parent.extent.is_some_and(|e| e.macro_expanded),
                });
                Ok(CopySource { hole, node_digest: run_copy_digest(&acc), extent, expr_info: None })
            }
        },
    }
}

fn tree_node_at<'a>(root: &'a TreeNode, path: &[u32]) -> Option<&'a TreeNode> {
    let mut cur = root;
    for &idx in path {
        cur = cur.children.get(idx as usize)?;
    }
    Some(cur)
}

fn spine_node_at<'a>(root: &'a SpineNode, path: &[u32]) -> Option<&'a SpineNode> {
    let mut cur = root;
    for &idx in path {
        let m = cur.children.as_deref()?;
        cur = find_leaf_in_merkle(m, 0, idx)?;
    }
    Some(cur)
}

/// Computes the union bounds over `[root_q_lo..root_q_hi)` in `root`
/// iteratively (WA7).
fn range_bounds_in_merkle(
    root: &SpineMerkle,
    root_lo: u32,
    root_hi: u32,
    root_q_lo: u32,
    root_q_hi: u32,
) -> Option<(u32, u32)> {
    if root_q_lo >= root_q_hi {
        return None;
    }
    let mut acc: Option<(u32, u32)> = None;
    let mut stack = vec![(root, root_lo, root_hi, root_q_lo, root_q_hi)];
    while let Some((merkle, lo, hi, q_lo, q_hi)) = stack.pop() {
        if q_lo >= q_hi {
            continue;
        }
        match merkle {
            SpineMerkle::Pruned { bounds, .. } => {
                if q_lo <= lo && hi <= q_hi {
                    acc = super::merkle::union_bounds(acc, *bounds);
                }
            }
            SpineMerkle::Leaf(node) => {
                acc = super::merkle::union_bounds(acc, spine_node_bounds(node));
            }
            SpineMerkle::Branch { left, right } => {
                let mid = lo + merkle_count(left);
                if q_hi > mid {
                    stack.push((right, mid, hi, q_lo.max(mid), q_hi));
                }
                if q_lo < mid {
                    stack.push((left, lo, mid, q_lo, q_hi.min(mid)));
                }
            }
        }
    }
    acc
}

/// Ensures unused imports are not flagged while keeping `covers_bounds` ready.
const _: fn(Option<(u32, u32)>, ByteRange) -> bool = covers_bounds;
const _: fn(&SpineMerkle) -> Option<(u32, u32)> = merkle_bounds;
