//! Holed digests, spine construction (with full-tree fallback), spine
//! verification (`check`), holed recomputation from a spine, and authenticated
//! copy-source lookup (`spec/digest.md`, `08` §9.2, WP-185).

use std::collections::{BTreeMap, HashMap};

use slip_model::Digest;

use super::locate::{
    SpineIndex, covers_bounds, covers_interval, locate_in_spine_with, locate_in_tree,
    locate_in_tree_node, node_covers, touches_interval,
};
use super::merkle::{
    ByteRange, CopySource, EntityTree, ExprHoleInfo, Hole, MerkleSummary, MerkleT, RelExtent,
    Spine, SpineBody, SpineMerkle, SpineNode, TreeError, TreeNode, ValueCategoryTag, empty_t_root,
    expr_hole_digest, hole_digest, hole_sl2, list_t_hash, merkle_leaf_summary,
    merkle_merge_summary, merkle_t_hash, node_t_hash, recompute_spine_node,
    recompute_spine_node_checked, recompute_tree_node, run_copy_digest,
};
use super::sl2::Sl2;
use super::wire::{
    BodyRef, MAX_DECODE_DEPTH, MAX_DECODE_ITEMS, MIN_TREE_NODE_BYTES, encode_parts,
    pruned_decode_cost, tree_decode_cost,
};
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

/// Iterative drop (MF3, fix round 2): the derived drop recurses once per path
/// element, and a hole's path can be as long as the tree is deep (or longer,
/// through the public [`holed`]).
impl Drop for HoleTrie {
    fn drop(&mut self) {
        let mut stack: Vec<HoleTrie> = std::mem::take(&mut self.children).into_values().collect();
        while let Some(mut t) = stack.pop() {
            stack.extend(std::mem::take(&mut t.children).into_values());
        }
    }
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

    fn merged_list_runs_for_spine(
        &self,
        merkle: Option<&SpineMerkle>,
        index: &SpineIndex,
    ) -> Vec<(u32, u32)> {
        let mut runs = self.list_runs.clone();
        if let Some(m) = merkle {
            for (&idx, sub) in &self.children {
                if sub.is_node_hole
                    && let Some(c) = find_leaf_in_merkle(m, 0, idx, index)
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

fn find_leaf_in_merkle<'a>(
    merkle: &'a SpineMerkle,
    mut base: u32,
    target: u32,
    index: &SpineIndex,
) -> Option<&'a SpineNode> {
    let mut cur = merkle;
    loop {
        match cur {
            SpineMerkle::Pruned { .. } => return None,
            SpineMerkle::Leaf(node) => return (base == target).then_some(node),
            SpineMerkle::Branch { left, right } => {
                let lc = index.count(left);
                if target < base.saturating_add(lc) {
                    cur = left;
                } else {
                    base = base.saturating_add(lc);
                    cur = right;
                }
            }
        }
    }
}

/// Computes the holed tree digest of `tree` with `holes` replaced by hole
/// markers (`08` §9.2 rule 2 & 5).
///
/// This is the tree's half of the alignment obligation only, not a verdict:
/// equal holed digests do not say the unedited code kept its meaning (a name
/// in an unevaluated operand of a written type is in no node). Verify
/// decides with [`super::edit_verdict`], which also compares the flat
/// derived units (`08` §9.2 rule 3, fix round 5, WE-E2).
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
///
/// This is the tree's half of the alignment obligation only, not a verdict:
/// equal holed digests do not say the unedited code kept its meaning (a name
/// in an unevaluated operand of a written type is in no node). Verify
/// decides with [`super::edit_verdict`], which also compares the flat
/// derived units (`08` §9.2 rule 3, fix round 5, WE-E2).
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
fn is_direct_or_paren_hole_spine(
    mut node: &SpineNode,
    mut trie: &HoleTrie,
    index: &SpineIndex,
) -> bool {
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
            let Some(child) = find_leaf_in_merkle(merkle, 0, 0, index) else {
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

/// Builds a [`Spine`] for `tree` covering `places` (sites and every copy
/// source inside a site). Chooses [`SpineBody::FullTree`] if and only if the
/// full authenticated tree's canonical serialised byte length is `<=` the
/// pruned spine's (`08` §9.2 "Sharing and bounds", SF6), among the forms that
/// [`Spine::decode`] accepts (SF-A, fix round 2): a pruned spine deeper than
/// [`super::wire::MAX_DECODE_DEPTH`] falls back to the full tree, and when
/// neither form decodes the result is [`TreeError::SpineLimit`].
pub fn spine(tree: &EntityTree, places: &[ByteRange]) -> Result<Spine, TreeError> {
    if let Some(c) = tree.cause {
        return Err(TreeError::Indeterminate(c));
    }
    let mut sorted = places.to_vec();
    sorted.sort();
    sorted.dedup();
    if sorted.len() > MAX_DECODE_ITEMS {
        return Err(TreeError::SpineLimit("more places than MAX_DECODE_ITEMS"));
    }

    // Validate every place locates cleanly in `tree` before building.
    for &p in &sorted {
        locate_in_tree(tree, p)?;
    }

    let pruned_root = build_pruned_spine_node(&tree.root, &sorted);
    let pruned_fits = pruned_decode_cost(&pruned_root).fits();
    let full_cost = tree_decode_cost(&tree.root);

    // Exact byte-size fallback (SF6): every `TreeNode` encodes at least
    // `MIN_TREE_NODE_BYTES` (35 B), so if `pruned_len < total_tree_nodes * 35`
    // then `pruned_len < full_len` holds unconditionally without serialising
    // the full tree. Otherwise compare exact canonical byte lengths, encoding
    // the full tree in place (MF3: no clone to measure it).
    let use_full = if !full_cost.fits() {
        false
    } else if !pruned_fits {
        true
    } else {
        let id = &tree.ident;
        let pruned_len = encode_parts(&sorted, id, BodyRef::Pruned(&pruned_root)).len();
        pruned_len >= full_cost.items.saturating_mul(MIN_TREE_NODE_BYTES)
            && encode_parts(&sorted, id, BodyRef::FullTree(&tree.root)).len() <= pruned_len
    };
    if use_full {
        // `TreeNode::clone` is iterative (MF3).
        return Ok(Spine {
            places: sorted,
            ident: tree.ident,
            body: SpineBody::FullTree(tree.root.clone()),
        });
    }
    if pruned_fits {
        return Ok(Spine {
            places: sorted,
            ident: tree.ident,
            body: SpineBody::Pruned(pruned_root),
        });
    }
    Err(if full_cost.depth > MAX_DECODE_DEPTH {
        TreeError::SpineLimit("entity tree deeper than MAX_DECODE_DEPTH")
    } else {
        TreeError::SpineLimit("entity tree has more nodes than MAX_DECODE_ITEMS")
    })
}

/// The summaries of every range `[lo, hi)` of the balanced split over
/// `children` (`mid = lo + (hi - lo) / 2`), each computed once from its
/// halves (SF-B: `O(k)` per expanded node, not `O(k log k)` per level).
/// The recursion follows the split, so its depth is `log2(k)` (at most 21
/// under `MAX_TREE_NODES`).
struct LevelSums {
    sums: HashMap<(usize, usize), MerkleSummary>,
}

impl LevelSums {
    fn new(children: &[TreeNode], is_list: bool) -> LevelSums {
        fn fill(
            children: &[TreeNode],
            lo: usize,
            hi: usize,
            is_list: bool,
            out: &mut HashMap<(usize, usize), MerkleSummary>,
        ) -> MerkleSummary {
            let s = if hi - lo == 1 {
                merkle_leaf_summary(&children[lo], is_list)
            } else {
                let mid = lo + (hi - lo) / 2;
                let l = fill(children, lo, mid, is_list, out);
                let r = fill(children, mid, hi, is_list, out);
                merkle_merge_summary(&l, mid - lo, &r, hi - mid)
            };
            out.insert((lo, hi), s);
            s
        }
        let mut sums = HashMap::with_capacity(children.len().saturating_mul(2));
        if !children.is_empty() {
            fill(children, 0, children.len(), is_list, &mut sums);
        }
        LevelSums { sums }
    }

    fn get(&self, lo: usize, hi: usize) -> MerkleSummary {
        self.sums[&(lo, hi)]
    }

    /// Every child index of `children` that `node_covers` `p`, found by
    /// descending only into ranges whose bounds meet `p` (a child's bounds
    /// hold its extent, and a range's bounds hold its children's).
    fn covering(&self, children: &[TreeNode], p: ByteRange, out: &mut Vec<usize>) {
        let mut stack = vec![(0usize, children.len())];
        while let Some((lo, hi)) = stack.pop() {
            if !meets(self.get(lo, hi).bounds, p) {
                continue;
            }
            if hi - lo == 1 {
                let c = &children[lo];
                if node_covers(c.extent, c.bounds, p) {
                    out.push(lo);
                }
                continue;
            }
            let mid = lo + (hi - lo) / 2;
            stack.push((mid, hi));
            stack.push((lo, mid));
        }
    }
}

impl LevelSums {
    /// The first (or, with `rev`, the last) child index whose child passes
    /// `test`, descending only into ranges whose bounds pass `keep` (which
    /// must hold for the bounds of every range above a passing child).
    fn first_in(
        &self,
        children: &[TreeNode],
        keep: impl Fn((u32, u32)) -> bool,
        test: impl Fn(&TreeNode) -> bool,
        rev: bool,
    ) -> Option<usize> {
        let mut stack = vec![(0usize, children.len())];
        while let Some((lo, hi)) = stack.pop() {
            if !self.get(lo, hi).bounds.is_some_and(&keep) {
                continue;
            }
            if hi - lo == 1 {
                if test(&children[lo]) {
                    return Some(lo);
                }
                continue;
            }
            let mid = lo + (hi - lo) / 2;
            if rev {
                stack.push((lo, mid));
                stack.push((mid, hi));
            } else {
                stack.push((mid, hi));
                stack.push((lo, mid));
            }
        }
        None
    }

    /// The tree's answer for list place `p` at a list node no child of
    /// which covers `p` (`locate::find_list_run_in_tree`): the run of
    /// touched children `(first, last)`, or else the insertion index. Each
    /// child is read by its own extent first, then its bounds.
    fn list_answer(&self, children: &[TreeNode], p: ByteRange) -> ListAnswer {
        let eb = |c: &TreeNode| c.extent.map(RelExtent::bounds).or(c.bounds);
        let at_or_after = |x: u32| {
            self.first_in(
                children,
                |(_, hi)| hi >= x,
                |c| eb(c).is_some_and(|(lo, _)| lo >= x),
                false,
            )
        };
        if p.is_empty() {
            return ListAnswer { run: None, pos: at_or_after(p.offset) };
        }
        let touch = |c: &TreeNode| eb(c).is_some_and(|(lo, hi)| touches_interval(lo, hi, p));
        let near = |b: (u32, u32)| meets(Some(b), p);
        match self.first_in(children, near, touch, false) {
            Some(first) => {
                let last = self.first_in(children, near, touch, true).unwrap_or(first);
                ListAnswer { run: Some((first, last)), pos: None }
            }
            None => ListAnswer { run: None, pos: at_or_after(p.end()) },
        }
    }
}

/// [`LevelSums::list_answer`]: `run` holds the first and last touched
/// child, `pos` the insertion index when none is touched (`None`: after
/// the last child).
#[derive(Clone, Copy)]
struct ListAnswer {
    run: Option<(usize, usize)>,
    pos: Option<usize>,
}

/// Whether `p` meets the closed interval of `bounds`: every split predicate
/// of `build_pruned_spine_node` (covering, touching, list boundary) implies
/// it, and a range's bounds hold every sub-range's, so a place that does not
/// meet a range can be dropped for all of its sub-ranges.
fn meets(bounds: Option<(u32, u32)>, p: ByteRange) -> bool {
    bounds.is_some_and(|(lo, hi)| lo <= p.end() && p.offset <= hi)
}

/// Builds the minimal pruned [`SpineNode`] for `root` covering all `places`
/// (iterative so 5,000-deep chains never overflow the Rust stack). Each
/// expanded node's range summaries are computed once ([`LevelSums`]) and
/// each half keeps only the places that meet it (SF-B, fix round 2).
#[allow(clippy::too_many_lines, reason = "iterative stack machine building pruned SpineNode")]
fn build_pruned_spine_node(root: &TreeNode, places: &[ByteRange]) -> SpineNode {
    // Iterative construction: each `TreeNode` that needs expansion produces a
    // `SpineNode` whose `children` Merkle tree expands only the paths needed
    // to locate every place in `active_places` and authenticate bracketing leaves.

    /// One expanded node's children: their range summaries, the children
    /// that MUST be expanded to `Leaf` (sorted), and whether any place
    /// inspects this level (SF2: then `any_unknown` pruned subtrees are
    /// split so `locate_in_spine` never meets `Pruned { any_unknown: true }`).
    struct Level<'a> {
        children: &'a [TreeNode],
        is_list: bool,
        inspected: bool,
        expand: Vec<usize>,
        sums: LevelSums,
    }

    enum Task<'a> {
        EnterNode(&'a TreeNode, Vec<ByteRange>),
        FinishNode(&'a TreeNode, usize),
        EnterMerkle {
            level: usize,
            lo: usize,
            hi: usize,
            /// Places that descend into a child of this node.
            active: Vec<ByteRange>,
            /// Places that stop at this node (non-list or list) without matching
            /// Tie Rule 2, so multi-child union bounds must still be split (SF5).
            stop_places: Vec<ByteRange>,
            /// List-run places whose boundary falls inside `[lo..hi)`, with
            /// the tree's answer for each.
            list_places: Vec<(ByteRange, ListAnswer)>,
        },
        FinishBranch,
        FinishLeaf,
    }

    enum Out {
        Node(SpineNode),
        Merkle(SpineMerkle),
    }

    let mut levels: Vec<Option<Level<'_>>> = Vec::new();
    let mut tasks = vec![Task::EnterNode(root, places.to_vec())];
    let mut outs: Vec<Out> = Vec::new();
    let mut covering: Vec<usize> = Vec::new();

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
                let is_list = n.flags.is_list();
                let sums = LevelSums::new(&n.children, is_list);
                let mut descend: Vec<ByteRange> = Vec::new();
                let mut expand: Vec<usize> = Vec::new();
                let mut stop_places: Vec<ByteRange> = Vec::new();
                let mut list_places: Vec<(ByteRange, ListAnswer)> = Vec::new();

                for &p in &active {
                    if n.flags.written()
                        && !n.flags.synthetic_list()
                        && !p.is_empty()
                        && n.extent.is_some_and(|e| e.range() == p)
                    {
                        // Stops at `n` by Tie Rule 2.
                        continue;
                    }
                    covering.clear();
                    sums.covering(&n.children, p, &mut covering);
                    if covering.is_empty() {
                        stop_places.push(p);
                        if is_list {
                            // The children that end the tree's run or
                            // mark its insertion point are expanded to
                            // `Leaf`s, so `locate_in_spine` reads them
                            // exactly (WP-185 FR2).
                            let ans = sums.list_answer(&n.children, p);
                            if let Some((first, last)) = ans.run {
                                expand.push(first);
                                expand.push(last);
                            }
                            expand.extend(ans.pos);
                            list_places.push((p, ans));
                        }
                    } else {
                        descend.push(p);
                        expand.extend_from_slice(&covering);
                    }
                }
                descend.sort();
                descend.dedup();
                expand.sort_unstable();
                expand.dedup();

                let inspected =
                    !descend.is_empty() || !stop_places.is_empty() || !list_places.is_empty();
                let level = levels.len();
                levels.push(Some(Level {
                    children: &n.children,
                    is_list,
                    inspected,
                    expand,
                    sums,
                }));
                tasks.push(Task::FinishNode(n, level));
                tasks.push(Task::EnterMerkle {
                    level,
                    lo: 0,
                    hi: n.children.len(),
                    active: descend,
                    stop_places,
                    list_places,
                });
            }
            Task::FinishNode(n, level) => {
                // Every task of this level has run: free its summaries.
                levels[level] = None;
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
            Task::EnterMerkle { level, lo, hi, active, stop_places, list_places } => {
                let Some(lv) = levels[level].as_ref() else {
                    unreachable!("a level lives until its FinishNode");
                };
                let count = hi - lo;
                let summary = lv.sums.get(lo, hi);
                let is_list = lv.is_list;

                // Does any leaf inside `[lo..hi)` need expansion?
                let first = lv.expand.partition_point(|&i| i < lo);
                let has_expanded_leaf = lv.expand.get(first).is_some_and(|&i| i < hi);

                // SF2: if any place inspects this level and this subtree has
                // `any_unknown`, split/expand so `locate_in_spine` never hits
                // a `Pruned { any_unknown: true }` block.
                let needs_unknown_split = lv.inspected && summary.any_unknown;

                // Does any `list_place` require splitting `[lo..hi)`?
                let needs_list_split = list_places.iter().any(|&(p, ans)| {
                    let Some((b_lo, b_hi)) = summary.bounds else { return false };
                    // A block that `locate_in_spine` would count touched
                    // (its bounds overlap `p`) must lie inside the tree's
                    // run, or it would widen it.
                    if !p.is_empty()
                        && b_lo < p.end()
                        && p.offset < b_hi
                        && !ans.run.is_some_and(|(first, last)| first <= lo && hi - 1 <= last)
                    {
                        return true;
                    }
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
                        count: u32::try_from(count).unwrap_or(u32::MAX),
                        t: summary.t,
                        a: summary.a,
                        bounds: summary.bounds,
                        any_unknown: summary.any_unknown,
                    }));
                    continue;
                }

                if count == 1 {
                    // Expand this single child node!
                    let child = &lv.children[lo];
                    let child_places: Vec<ByteRange> = active
                        .iter()
                        .copied()
                        .filter(|&p| node_covers(child.extent, child.bounds, p))
                        .collect();
                    tasks.push(Task::FinishLeaf);
                    tasks.push(Task::EnterNode(child, child_places));
                    continue;
                }

                // Each half keeps only the places that meet its bounds: no
                // predicate above holds for a place that does not (`meets`).
                let mid = lo + count / 2;
                let keep = |v: &[ByteRange], b: Option<(u32, u32)>| -> Vec<ByteRange> {
                    v.iter().copied().filter(|&p| meets(b, p)).collect()
                };
                let keep_list = |v: &[(ByteRange, ListAnswer)], b: Option<(u32, u32)>| {
                    v.iter().copied().filter(|&(p, _)| meets(b, p)).collect::<Vec<_>>()
                };
                let lb = lv.sums.get(lo, mid).bounds;
                let rb = lv.sums.get(mid, hi).bounds;
                tasks.push(Task::FinishBranch);
                tasks.push(Task::EnterMerkle {
                    level,
                    lo: mid,
                    hi,
                    active: keep(&active, rb),
                    stop_places: keep(&stop_places, rb),
                    list_places: keep_list(&list_places, rb),
                });
                tasks.push(Task::EnterMerkle {
                    level,
                    lo,
                    hi: mid,
                    active: keep(&active, lb),
                    stop_places: keep(&stop_places, lb),
                    list_places: keep_list(&list_places, lb),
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

// ---------------------------------------------------------------------------
// Checking and using a spine

/// Verifies `spine` against `(expected_tree_root, expected_auth_root)` by
/// recomputing BOTH roots with no hole (the authentication root binds the
/// spine's identity, [`super::auth_root`]). Also rejects indeterminate trees and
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
    if super::merkle::auth_root(&spine.ident, &recomputed_a) != expected_auth_root {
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
///
/// This is the tree's half of the alignment obligation only, not a verdict:
/// equal holed digests do not say the unedited code kept its meaning (a name
/// in an unevaluated operand of a written type is in no node). Verify
/// decides with [`super::edit_verdict`], which also compares the flat
/// derived units (`08` §9.2 rule 3, fix round 5, WE-E2).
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
    // SF-B: one index for every place, so each `locate` is linear in the
    // part of the spine it walks.
    let index = match &spine.body {
        SpineBody::Pruned(root) => Some(SpineIndex::new(root)),
        SpineBody::FullTree(_) => None,
    };
    let mut holes = Vec::with_capacity(site_places.len());
    for &p in site_places {
        holes.push(locate_in_spine_with(spine, p, index.as_ref())?);
    }
    let hole_trie = HoleTrie::from_holes(&holes);
    match (&spine.body, &index) {
        (SpineBody::FullTree(root), _) => holed_tree_node(root, Some(&hole_trie)),
        (SpineBody::Pruned(root), Some(index)) => holed_spine_node(root, Some(&hole_trie), index),
        (SpineBody::Pruned(_), None) => unreachable!("a pruned body has an index"),
    }
}

/// Iterative holed-digest computation on a [`SpineNode`] (matches
/// `holed_tree_node` identically for every subset of holes).
#[allow(clippy::too_many_lines, reason = "iterative stack machine over SpineNode/SpineMerkle")]
fn holed_spine_node(
    root: &SpineNode,
    root_trie: Option<&HoleTrie>,
    index: &SpineIndex,
) -> Result<Digest, TreeError> {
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
                    && let Some(child0) = find_leaf_in_merkle(merkle, 0, 0, index)
                    && t.children
                        .get(&0)
                        .is_some_and(|c| is_direct_or_paren_hole_spine(child0, c, index))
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
                    let runs = t.merged_list_runs_for_spine(Some(merkle), index);
                    let mut nested_indices: Vec<u32> = Vec::new();
                    for &idx in t.children.keys() {
                        if !index_in_runs(idx, &runs) && idx < n.child_count {
                            nested_indices.push(idx);
                        }
                    }
                    tasks.push(Task::FinishListNode(n, runs, nested_indices.clone()));
                    for &idx in nested_indices.iter().rev() {
                        let child = find_leaf_in_merkle(merkle, 0, idx, index)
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
                        && pt.children.range(base..base.saturating_add(*count)).next().is_some()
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
                    let lc = index.count(left);
                    tasks.push(Task::FinishNonListBranch);
                    tasks.push(Task::EnterNonListMerkle(
                        right,
                        base.saturating_add(lc),
                        parent_trie,
                    ));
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
                let product = eval_spine_list_sl2(merkle, n.child_count, &runs, &overrides, index)?;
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
    index: &SpineIndex,
) -> Result<Sl2, TreeError> {
    let hole_m = hole_sl2();
    let mut acc = Sl2::IDENTITY;
    let mut cursor = 0u32;
    for &(s, e) in runs {
        let seg = eval_spine_list_range(merkle, (0, n), (cursor, s.min(n)), overrides, index)?;
        acc = acc.mul(&seg).mul(&hole_m);
        cursor = e.min(n);
    }
    let tail = eval_spine_list_range(merkle, (0, n), (cursor, n), overrides, index)?;
    Ok(acc.mul(&tail))
}

/// Evaluates the `SL_2(F_p)` product over index range `[q_lo..q_hi)` inside
/// `merkle` covering `[lo..hi)` iteratively (WA7).
fn eval_spine_list_range(
    root: &SpineMerkle,
    (root_lo, root_hi): (u32, u32),
    (root_q_lo, root_q_hi): (u32, u32),
    overrides: &BTreeMap<u32, Digest>,
    index: &SpineIndex,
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
                let mid = lo.saturating_add(index.count(left));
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
            // A run's extent is the union of its children's subtree bounds,
            // with the list node's macro flag: what a spine can read with its
            // interior pruned (fix round 2; this read child extents and child
            // macro flags before, and disagreed with the spine).
            let parent = tree_node_at(root, &path.0).ok_or(TreeError::OutOfBounds)?;
            let mut acc = Sl2::IDENTITY;
            let mut bounds: Option<(u32, u32)> = None;
            for idx in *start..*end {
                let c = parent.children.get(idx as usize).ok_or(TreeError::OutOfBounds)?;
                acc = acc.mul(&Sl2::from_digest(&c.t_digest));
                bounds = super::merkle::union_bounds(bounds, c.bounds);
            }
            let extent = run_extent(bounds, parent.extent);
            Ok(CopySource { hole, node_digest: run_copy_digest(&acc), extent, expr_info: None })
        }
    }
}

/// The extent of a list-run copy source: its children's union bounds, with
/// the list node's macro flag. Not scanned: `locate` gives no run whose
/// list or end children have a scanned extent (§15.5 rule (g)).
fn run_extent(bounds: Option<(u32, u32)>, parent_extent: Option<RelExtent>) -> Option<RelExtent> {
    bounds.map(|(lo, hi)| RelExtent {
        offset: lo,
        len: hi - lo,
        macro_expanded: parent_extent.is_some_and(|e| e.macro_expanded),
        scanned: false,
    })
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
    match &spine.body {
        SpineBody::FullTree(root) => {
            locate_in_spine_with(spine, place, None)?;
            copy_source_from_tree_node(root, place)
        }
        SpineBody::Pruned(root) => {
            let index = SpineIndex::new(root);
            let hole = locate_in_spine_with(spine, place, Some(&index))?;
            match &hole {
                Hole::Node { path } => {
                    let node =
                        spine_node_at(root, &path.0, &index).ok_or(TreeError::SpineTooShallow)?;
                    let (t_digest, _, _, _) = recompute_spine_node(node)?;
                    Ok(CopySource {
                        hole,
                        node_digest: t_digest,
                        extent: node.extent,
                        expr_info: node.expr_info,
                    })
                }
                Hole::ListRun { path, start, end } => {
                    let parent =
                        spine_node_at(root, &path.0, &index).ok_or(TreeError::SpineTooShallow)?;
                    let empty = BTreeMap::new();
                    let span = (0, parent.child_count);
                    let acc = match parent.children.as_deref() {
                        Some(m) => eval_spine_list_range(m, span, (*start, *end), &empty, &index)?,
                        None => Sl2::IDENTITY,
                    };
                    let bounds = parent
                        .children
                        .as_deref()
                        .and_then(|m| range_bounds_in_merkle(m, span, (*start, *end), &index));
                    let extent = run_extent(bounds, parent.extent);
                    Ok(CopySource {
                        hole,
                        node_digest: run_copy_digest(&acc),
                        extent,
                        expr_info: None,
                    })
                }
            }
        }
    }
}

fn tree_node_at<'a>(root: &'a TreeNode, path: &[u32]) -> Option<&'a TreeNode> {
    let mut cur = root;
    for &idx in path {
        cur = cur.children.get(idx as usize)?;
    }
    Some(cur)
}

fn spine_node_at<'a>(
    root: &'a SpineNode,
    path: &[u32],
    index: &SpineIndex,
) -> Option<&'a SpineNode> {
    let mut cur = root;
    for &idx in path {
        let m = cur.children.as_deref()?;
        cur = find_leaf_in_merkle(m, 0, idx, index)?;
    }
    Some(cur)
}

/// Computes the union bounds over `[root_q_lo..root_q_hi)` in `root`
/// iteratively (WA7). Only called after `eval_spine_list_range` succeeded on
/// the same range, so no pruned block straddles it.
fn range_bounds_in_merkle(
    root: &SpineMerkle,
    (root_lo, root_hi): (u32, u32),
    (root_q_lo, root_q_hi): (u32, u32),
    index: &SpineIndex,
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
                acc = super::merkle::union_bounds(acc, index.bounds_of(node));
            }
            SpineMerkle::Branch { left, right } => {
                let mid = lo.saturating_add(index.count(left));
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
