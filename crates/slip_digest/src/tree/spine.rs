//! Holed digests, spine construction (with full-tree fallback), spine
//! verification (`check`), holed recomputation from a spine, and authenticated
//! copy-source lookup (`spec/digest.md`, `08` §9.2, WP-185).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;

use super::locate::{
    covers_bounds, covers_interval, locate_in_spine, locate_in_tree, merkle_bounds, merkle_count,
    node_covers, spine_node_bounds,
};
use super::merkle::{
    ByteRange, CopySource, EntityTree, ExprHoleInfo, Hole, MerkleT, RelExtent, Spine, SpineBody,
    SpineMerkle, SpineNode, TreeError, TreeNode, ValueCategoryTag, empty_t_root, expr_hole_digest,
    hole_digest, hole_sl2, list_t_hash, merkle_summary, merkle_t_hash, node_t_hash,
    recompute_spine_node, recompute_tree_node, run_copy_digest,
};
use super::sl2::Sl2;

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

    /// Merges adjacent/overlapping list runs and absorbs single-child
    /// non-expression whole-node holes when inside a list (for statements/decls
    /// whose hole marker equals the list hole marker).
    fn normalize(&mut self) {
        if !self.list_runs.is_empty() {
            self.list_runs.sort_unstable();
            let mut merged: Vec<(u32, u32)> = Vec::with_capacity(self.list_runs.len());
            for (s, e) in self.list_runs.drain(..) {
                if let Some(last) = merged.last_mut()
                    && s <= last.1
                {
                    last.1 = last.1.max(e);
                } else {
                    merged.push((s, e));
                }
            }
            self.list_runs = merged;
        }
        for child in self.children.values_mut() {
            child.normalize();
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
    if holes.is_empty() {
        return Ok(tree.t_root);
    }
    let hole_trie = HoleTrie::from_holes(holes);
    holed_tree_node(&tree.root, Some(&hole_trie))
}

/// Locates each place in `places` inside `tree`, then computes [`holed`].
pub fn holed_at_places(tree: &EntityTree, places: &[ByteRange]) -> Result<Digest, TreeError> {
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
/// that is itself a hole, the cast is absorbed into the hole with the cast's
/// converted type and `PrValue`.
fn absorbed_l2r_hole(node_expr_info: Option<ExprHoleInfo>) -> Result<Digest, TreeError> {
    let info = node_expr_info.ok_or(TreeError::Malformed("L2R_SCALAR node missing expr_info"))?;
    Ok(expr_hole_digest(ExprHoleInfo { ty: info.ty, value_category: ValueCategoryTag::PrValue }))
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
                // Rule 5: absorb `ImplicitCastExpr(LValueToRValue)` of scalar
                // type when its sole child is directly a hole.
                if n.flags.l2r_scalar()
                    && n.children.len() == 1
                    && t.children.get(&0).is_some_and(|c| c.is_node_hole)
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

/// Builds a [`Spine`] for `tree` covering `places` (sites and every copy
/// source inside a site). Automatically chooses [`SpineBody::FullTree`] when
/// the pruned spine's serialised form would be at least as large as the full
/// authenticated tree's (`08` §9.2 "Sharing and bounds").
pub fn spine(tree: &EntityTree, places: &[ByteRange]) -> Result<Spine, TreeError> {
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

    // Estimate whether full-tree fallback could be smaller so we avoid
    // serialising a giant 10,000-statement tree for a tiny 1.5 kB spine.
    let total_tree_nodes = count_tree_nodes(&tree.root);
    let pruned_entries = count_spine_entries(match &pruned_spine.body {
        SpineBody::Pruned(r) => r,
        SpineBody::FullTree(_) => unreachable!(),
    });

    // If the pruned spine has at least ~25% as many entries as the whole tree,
    // compare exact serialised byte lengths and pick the smaller one.
    if pruned_entries.saturating_mul(4) >= total_tree_nodes {
        let pruned_len = pruned_spine.encode().len();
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

fn count_spine_entries(root: &SpineNode) -> usize {
    let mut count = 0usize;
    let mut n_stack = vec![root];
    while let Some(n) = n_stack.pop() {
        count += 1;
        if let Some(m) = n.children.as_deref() {
            let mut m_stack = vec![m];
            while let Some(cur) = m_stack.pop() {
                match cur {
                    SpineMerkle::Pruned { .. } => count += 1,
                    SpineMerkle::Branch { left, right } => {
                        m_stack.push(right);
                        m_stack.push(left);
                    }
                    SpineMerkle::Leaf(child) => n_stack.push(child),
                }
            }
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
            /// Places that need to descend into or bracket children here.
            active: Vec<ByteRange>,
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
                let child_count = u32::try_from(n.children.len()).unwrap_or(u32::MAX);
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
                // - Places where NO child covers `p` and `n` is a list need
                //   bracketing splits in `n`'s Merkle tree!
                let mut per_child: BTreeMap<usize, Vec<ByteRange>> = BTreeMap::new();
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
                        // Multiple children cover `p` (unaligned) -> expand all
                        // covering children so `locate_in_spine` sees the same.
                        for (i, c) in n.children.iter().enumerate() {
                            if node_covers(c.extent, c.bounds, p) {
                                per_child.entry(i).or_default().push(p);
                            }
                        }
                    } else if let Some(idx) = covering_idx {
                        per_child.entry(idx).or_default().push(p);
                    } else if n.flags.is_list() {
                        list_places.push(p);
                    }
                }

                // If `n` is an `L2R_SCALAR` cast whose sole child is a hole, we
                // already put child 0 in `per_child` because `L2R_SCALAR` is
                // implicit (`!written`) and child 0 covers `p`.
                let expand_leaves: BTreeSet<usize> = per_child.keys().copied().collect();
                let mut all_active = active;
                all_active.sort();
                all_active.dedup();

                tasks.push(Task::FinishNode(n));
                tasks.push(Task::EnterMerkle {
                    children: &n.children,
                    lo: 0,
                    hi: n.children.len(),
                    is_list: n.flags.is_list(),
                    active: per_child_encode_places(&per_child),
                    expand_leaves,
                    list_places,
                });
                let _ = (child_count, all_active);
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
            Task::EnterMerkle { children, lo, hi, is_list, active, expand_leaves, list_places } => {
                let slice = &children[lo..hi];
                let count = slice.len();
                let summary = merkle_summary(slice, is_list);

                // Does any leaf inside `[lo..hi)` need expansion?
                let has_expanded_leaf = expand_leaves.range(lo..hi).next().is_some();

                // Does any `list_place` require splitting `[lo..hi)`?
                // A `list_place` requires splitting `[lo..hi)` when:
                // - `p` is zero-length and `summary.bounds` strictly contains `p`
                //   (`min_lo < p && p < max_hi`), OR
                // - `p` is non-empty and `summary.bounds` either covers `p` OR
                //   partially straddles `p` (overlaps `p` without being strictly
                //   contained in `p`) while `count > 1`.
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
                // - For `count > 1`: two disjoint children's union bounds can
                //   falsely cover `p`; splitting isolates them.
                // - For `count == 1`: a child whose `bounds` is wider than its
                //   own `extent` (e.g. a C++26 expansion stmt prelude) would
                //   falsely trigger `SpineTooShallow` if left `Pruned`;
                //   expanding it to a `Leaf` exposes its exact `extent` (with
                //   empty `child_places` so its own children stay pruned).
                let needs_active_split = active.iter().any(|&p| covers_bounds(summary.bounds, p));

                if !has_expanded_leaf && !needs_list_split && !needs_active_split {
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
                    expand_leaves: expand_leaves.clone(),
                    list_places: list_places.clone(),
                });
                tasks.push(Task::EnterMerkle {
                    children,
                    lo,
                    hi: mid,
                    is_list,
                    active,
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
/// recomputing BOTH roots with no hole. Any mismatch rejects immediately.
pub fn check(
    spine: &Spine,
    expected_tree_root: Digest,
    expected_auth_root: Digest,
) -> Result<(), TreeError> {
    let (recomputed_t, recomputed_a) = match &spine.body {
        SpineBody::FullTree(root) => {
            let (t, a, _, _) = recompute_tree_node(root);
            (t, a)
        }
        SpineBody::Pruned(root) => {
            let (t, a, _, _) = recompute_spine_node(root)?;
            (t, a)
        }
    };
    if recomputed_t != expected_tree_root {
        return Err(TreeError::TreeRootMismatch);
    }
    if recomputed_a != expected_auth_root {
        return Err(TreeError::AuthRootMismatch);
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
                    && t.children.get(&0).is_some_and(|c| c.is_node_hole)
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
/// `merkle` covering `[lo..hi)`.
fn eval_spine_list_range(
    merkle: &SpineMerkle,
    lo: u32,
    hi: u32,
    q_lo: u32,
    q_hi: u32,
    overrides: &BTreeMap<u32, Digest>,
) -> Result<Sl2, TreeError> {
    if q_lo >= q_hi {
        return Ok(Sl2::IDENTITY);
    }
    // Check if `[lo..hi)` is fully covered by `[q_lo..q_hi)` and has no override.
    let has_override = overrides.range(lo..hi).next().is_some();
    match merkle {
        SpineMerkle::Pruned { t, .. } => {
            if q_lo <= lo && hi <= q_hi && !has_override {
                match t {
                    MerkleT::Sl2(m) => Ok(*m),
                    MerkleT::Hash(_) => Err(TreeError::Malformed("hash in list merkle")),
                }
            } else {
                Err(TreeError::SpineTooShallow)
            }
        }
        SpineMerkle::Leaf(node) => {
            if let Some(&d) = overrides.get(&lo) {
                Ok(Sl2::from_digest(&d))
            } else {
                let (d, _, _, _) = recompute_spine_node(node)?;
                Ok(Sl2::from_digest(&d))
            }
        }
        SpineMerkle::Branch { left, right } => {
            let mid = lo + merkle_count(left);
            let l = if q_lo < mid {
                eval_spine_list_range(left, lo, mid, q_lo, q_hi.min(mid), overrides)?
            } else {
                Sl2::IDENTITY
            };
            let r = if q_hi > mid {
                eval_spine_list_range(right, mid, hi, q_lo.max(mid), q_hi, overrides)?
            } else {
                Sl2::IDENTITY
            };
            Ok(l.mul(&r))
        }
    }
}

// ---------------------------------------------------------------------------
// Authenticated copy-source lookup

/// Reads the authenticated node digest and extent of a copy source at `place`
/// from `tree`.
pub fn copy_source_from_tree(tree: &EntityTree, place: ByteRange) -> Result<CopySource, TreeError> {
    let hole = locate_in_tree(tree, place)?;
    match &hole {
        Hole::Node { path } => {
            let node = tree_node_at(&tree.root, &path.0).ok_or(TreeError::OutOfBounds)?;
            Ok(CopySource {
                hole,
                node_digest: node.t_digest,
                extent: node.extent,
                expr_info: node.expr_info,
            })
        }
        Hole::ListRun { path, start, end } => {
            let parent = tree_node_at(&tree.root, &path.0).ok_or(TreeError::OutOfBounds)?;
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
        SpineBody::FullTree(root) => {
            let fake = EntityTree {
                base_file: None,
                base_offset: 0,
                root: root.clone(),
                t_root: expected_tree_root,
                a_root: expected_auth_root,
                cause: None,
            };
            copy_source_from_tree(&fake, place)
        }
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

fn range_bounds_in_merkle(
    merkle: &SpineMerkle,
    lo: u32,
    hi: u32,
    q_lo: u32,
    q_hi: u32,
) -> Option<(u32, u32)> {
    if q_lo >= q_hi {
        return None;
    }
    match merkle {
        SpineMerkle::Pruned { bounds, .. } => {
            if q_lo <= lo && hi <= q_hi {
                *bounds
            } else {
                None
            }
        }
        SpineMerkle::Leaf(node) => spine_node_bounds(node),
        SpineMerkle::Branch { left, right } => {
            let mid = lo + merkle_count(left);
            let lb = if q_lo < mid {
                range_bounds_in_merkle(left, lo, mid, q_lo, q_hi.min(mid))
            } else {
                None
            };
            let rb = if q_hi > mid {
                range_bounds_in_merkle(right, mid, hi, q_lo.max(mid), q_hi)
            } else {
                None
            };
            super::merkle::union_bounds(lb, rb)
        }
    }
}

/// Ensures unused imports are not flagged while keeping `covers_bounds` ready.
const _: fn(Option<(u32, u32)>, ByteRange) -> bool = covers_bounds;
const _: fn(&SpineMerkle) -> Option<(u32, u32)> = merkle_bounds;
