//! Canonical binary serialisation and decoding of [`Spine`] (`spec/digest.md`,
//! WP-185).
//!
//! Format (version 5):
//! ```text
//! Spine      := version: u8 (= 5)
//!               owner:   opt<digest>                    // the tree's entity key
//!               tree:    u8                             // 0 = entity, 1 = definition
//!               places:  list<(offset: uv, len: uv)>    // strictly ascending
//!               types:   list<digest>                   // strictly ascending
//!               kind:    u8                             // 0 = Pruned, 1 = FullTree
//!               body:    SpineNode (kind=0) | TreeNode (kind=1)
//!
//! NodeHead   := shallow:   digest
//!               flags:     u8
//!               extent:    opt<(offset: uv, len: uv, bits: u8)>  // 1 = macro, 2 = scanned
//!               expr_info: if flags.IS_EXPR { (ty_idx: uv, valcat: u8) }
//!               children:  uv                           // child_count
//!
//! SpineNode  := NodeHead, if child_count > 0 { SpineMerkle }
//!
//! SpineMerkle := tag: u8
//!                0 (Pruned) => count: uv,
//!                              t: if parent_is_list { Sl2(64 bytes) } else { digest },
//!                              a: digest,
//!                              bounds: opt<(lo: uv, hi: uv)>,
//!                              any_unknown: bool
//!                1 (Branch) => left: SpineMerkle, right: SpineMerkle
//!                2 (Leaf)   => SpineNode
//!
//! TreeNode   := NodeHead, child_count × TreeNode (pre-order)
//! ```
//!
//! Both encoding and decoding are iterative (explicit heap stack) and enforce
//! strict canonicality and node/count bounds so malformed or adversarial input
//! always returns [`TreeError::Malformed`] without panicking or overflowing.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::wire::{Decoder, Encoder};

use super::merkle::{
    ByteRange, ExprHoleInfo, MerkleT, NodeFlags, RelExtent, Spine, SpineBody, SpineMerkle,
    SpineNode, TreeError, TreeIdent, TreeKind, TreeNode, ValueCategoryTag, finalize_tree_node,
};
use super::sl2::Sl2;

/// Version of the tree encoding: the spine wire format and what a node's
/// shallow stream and flags hold (`TAG_SHALLOW` carries it too). A spine of
/// another version is refused with [`TreeError::Version`]. 2: own-spelling
/// facts in the node that read them (fix round 3 part b) and
/// [`NodeFlags::PARTIAL`] (fix round 4). 3: a declarator group's
/// `DeclStmt` folds in its shared specifiers (fix round 5, WE-E1b). 4: the
/// spine carries its tree's identity (owner, kind), which `a_root` binds,
/// and an extent's bits say whether a bound was scanned (fix round
/// 6, SF-F1 and `spec/digest.md` §15.5 rule (g)). 5: a using-declaration in
/// a block holds what it names, as its unit does (WP-622).
pub const SPINE_WIRE_VERSION: u8 = 5;

/// An extent's bits on the wire.
const EXTENT_MACRO: u8 = 1;
const EXTENT_SCANNED: u8 = 2;

/// The bits of `ext` on the wire.
fn extent_bits(ext: RelExtent) -> u8 {
    (if ext.macro_expanded { EXTENT_MACRO } else { 0 })
        | (if ext.scanned { EXTENT_SCANNED } else { 0 })
}

const BODY_PRUNED: u8 = 0;
const BODY_FULL_TREE: u8 = 1;

const MERKLE_PRUNED: u8 = 0;
const MERKLE_BRANCH: u8 = 1;
const MERKLE_LEAF: u8 = 2;

/// Hard decode limit on total nodes / Merkle entries to prevent `DoS` allocations.
/// Child reads a `FullTree` head announces count against it before they are
/// read (MF2, fix round 2).
pub const MAX_DECODE_ITEMS: usize = 2_000_000;

/// Minimum encoded size of one `TreeNode` (MF2, fix round 2): a `NodeHead`
/// with no extent and no `expr_info` is `shallow` (32 B), `flags` (1 B), the
/// extent option tag (1 B) and `child_count` (a `uv`, at least 1 B), so 35 B.
/// A `FullTree` head announcing `k` children is refused when the bytes left
/// cannot hold `k` such nodes.
pub(crate) const MIN_TREE_NODE_BYTES: usize = 35;

/// Minimum encoded size of one place (two `uv`s).
const MIN_PLACE_BYTES: usize = 2;

/// Encoded size of one entry of the types table (a digest).
const TYPE_BYTES: usize = 32;

/// Hard decode limit on nesting depth (AST node + Merkle branch levels) so
/// hostile linear chains cannot trigger pathological depth even under
/// `MAX_DECODE_ITEMS`. Genuine chains of 20k+ operators remain well below this.
pub const MAX_DECODE_DEPTH: usize = 65_536;

/// The decode limits: [`Spine::decode`] uses [`LIMITS`]; unit tests pass
/// small ones to reach each bound with small inputs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub depth: usize,
    pub items: usize,
}

/// [`MAX_DECODE_DEPTH`] and [`MAX_DECODE_ITEMS`].
pub(crate) const LIMITS: Limits = Limits { depth: MAX_DECODE_DEPTH, items: MAX_DECODE_ITEMS };

impl Spine {
    /// Encodes this spine in its unique canonical binary form.
    pub fn encode(&self) -> Vec<u8> {
        let body = match &self.body {
            SpineBody::Pruned(root) => BodyRef::Pruned(root),
            SpineBody::FullTree(root) => BodyRef::FullTree(root),
        };
        encode_parts(&self.places, &self.ident, body)
    }

    /// Decodes a spine from canonical binary bytes, rejecting any truncation,
    /// trailing garbage, non-canonical ordering, unknown flags, invalid `SL_2`
    /// matrix, or out-of-range type index.
    pub fn decode(bytes: &[u8]) -> Result<Spine, TreeError> {
        decode_limited(bytes, LIMITS)
    }
}

/// [`Spine::decode`] under `lim`.
pub(crate) fn decode_limited(bytes: &[u8], lim: Limits) -> Result<Spine, TreeError> {
    let mut dec = Decoder::new(bytes);
    let version = dec.u8().map_err(|_| TreeError::Malformed("missing version"))?;
    if version != SPINE_WIRE_VERSION {
        return Err(TreeError::Version(version));
    }
    let owner = if dec.bool().map_err(|_| TreeError::Malformed("owner opt"))? {
        Some(dec.digest().map_err(|_| TreeError::Malformed("owner"))?)
    } else {
        None
    };
    let kind = match dec.u8().map_err(|_| TreeError::Malformed("tree kind"))? {
        0 => TreeKind::Entity,
        1 => TreeKind::Definition,
        _ => return Err(TreeError::Malformed("unknown tree kind")),
    };
    let ident = TreeIdent { owner, kind };

    // Places: strictly ascending.
    let place_count = dec.count().map_err(|_| TreeError::Malformed("places count"))?;
    if place_count > lim.items || place_count > dec.remaining() / MIN_PLACE_BYTES {
        return Err(TreeError::Malformed("too many places"));
    }
    let mut places = Vec::with_capacity(place_count);
    for i in 0..place_count {
        let offset = decode_u32(&mut dec, "place offset")?;
        let len = decode_u32(&mut dec, "place len")?;
        let p = ByteRange { offset, len };
        if i > 0 && places[i - 1] >= p {
            return Err(TreeError::Malformed("places not strictly ascending"));
        }
        places.push(p);
    }

    // Types table: strictly ascending.
    let type_count = dec.count().map_err(|_| TreeError::Malformed("types count"))?;
    if type_count > lim.items || type_count > dec.remaining() / TYPE_BYTES {
        return Err(TreeError::Malformed("too many types"));
    }
    let mut types = Vec::with_capacity(type_count);
    for i in 0..type_count {
        let d = dec.digest().map_err(|_| TreeError::Malformed("type digest"))?;
        if i > 0 && types[i - 1] >= d {
            return Err(TreeError::Malformed("types table not strictly ascending"));
        }
        types.push(d);
    }

    let kind = dec.u8().map_err(|_| TreeError::Malformed("body kind"))?;
    let body = match kind {
        BODY_PRUNED => SpineBody::Pruned(decode_spine_node(&mut dec, &types, lim)?),
        BODY_FULL_TREE => SpineBody::FullTree(decode_tree_node(&mut dec, &types, lim)?),
        _ => return Err(TreeError::Malformed("unknown body kind")),
    };

    dec.finish().map_err(|_| TreeError::Malformed("trailing bytes after spine"))?;
    Ok(Spine { places, ident, body })
}

fn collect_spine_types(root: &SpineNode, set: &mut BTreeSet<Digest>) {
    let mut n_stack = vec![root];
    while let Some(n) = n_stack.pop() {
        if let Some(info) = n.expr_info {
            set.insert(info.ty);
        }
        if let Some(m) = n.children.as_deref() {
            let mut m_stack = vec![m];
            while let Some(cur) = m_stack.pop() {
                match cur {
                    SpineMerkle::Pruned { .. } => {}
                    SpineMerkle::Branch { left, right } => {
                        m_stack.push(right);
                        m_stack.push(left);
                    }
                    SpineMerkle::Leaf(c) => n_stack.push(c),
                }
            }
        }
    }
}

fn collect_tree_types(root: &TreeNode, set: &mut BTreeSet<Digest>) {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if let Some(info) = n.expr_info {
            set.insert(info.ty);
        }
        for c in &n.children {
            stack.push(c);
        }
    }
}

fn encode_node_head(
    enc: &mut Encoder,
    shallow: &Digest,
    flags: NodeFlags,
    extent: Option<RelExtent>,
    expr_info: Option<ExprHoleInfo>,
    child_count: u32,
    types: &[Digest],
) {
    enc.digest(shallow).u8(flags.0);
    match extent {
        Some(ext) => {
            enc.bool(true).uv(u64::from(ext.offset)).uv(u64::from(ext.len)).u8(extent_bits(ext));
        }
        None => {
            enc.bool(false);
        }
    }
    if let Some(info) = expr_info {
        let idx = types.binary_search(&info.ty).expect("type collected in table");
        enc.uv(idx as u64).u8(info.value_category as u8);
    }
    enc.uv(u64::from(child_count));
}

fn encode_spine_node(enc: &mut Encoder, root: &SpineNode, types: &[Digest]) {
    enum Step<'a> {
        Node(&'a SpineNode),
        Merkle(&'a SpineMerkle, bool),
    }

    let mut stack = vec![Step::Node(root)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Node(n) => {
                encode_node_head(
                    enc,
                    &n.shallow,
                    n.flags,
                    n.extent,
                    n.expr_info,
                    n.child_count,
                    types,
                );
                if let Some(m) = n.children.as_deref() {
                    stack.push(Step::Merkle(m, n.flags.is_list()));
                }
            }
            Step::Merkle(m, is_list) => match m {
                SpineMerkle::Pruned { count, t, a, bounds, any_unknown } => {
                    enc.u8(MERKLE_PRUNED).uv(u64::from(*count));
                    match t {
                        MerkleT::Hash(h) => {
                            enc.digest(h);
                        }
                        MerkleT::Sl2(mat) => mat.encode(enc),
                    }
                    enc.digest(a);
                    match bounds {
                        Some((lo, hi)) => {
                            enc.bool(true).uv(u64::from(*lo)).uv(u64::from(*hi));
                        }
                        None => {
                            enc.bool(false);
                        }
                    }
                    enc.bool(*any_unknown);
                }
                SpineMerkle::Branch { left, right } => {
                    enc.u8(MERKLE_BRANCH);
                    stack.push(Step::Merkle(right, is_list));
                    stack.push(Step::Merkle(left, is_list));
                }
                SpineMerkle::Leaf(c) => {
                    enc.u8(MERKLE_LEAF);
                    stack.push(Step::Node(c));
                }
            },
        }
    }
}

fn encode_tree_node(enc: &mut Encoder, root: &TreeNode, types: &[Digest]) {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        encode_node_head(
            enc,
            &n.shallow,
            n.flags,
            n.extent,
            n.expr_info,
            u32::try_from(n.children.len()).unwrap_or(u32::MAX),
            types,
        );
        for c in n.children.iter().rev() {
            stack.push(c);
        }
    }
}

struct DecodedHead {
    shallow: Digest,
    flags: NodeFlags,
    extent: Option<RelExtent>,
    expr_info: Option<ExprHoleInfo>,
    child_count: u32,
}

fn decode_u32(dec: &mut Decoder<'_>, what: &'static str) -> Result<u32, TreeError> {
    let v = dec.uv().map_err(|_| TreeError::Malformed(what))?;
    u32::try_from(v).map_err(|_| TreeError::Malformed(what))
}

fn decode_node_head(dec: &mut Decoder<'_>, types: &[Digest]) -> Result<DecodedHead, TreeError> {
    let shallow = dec.digest().map_err(|_| TreeError::Malformed("node shallow"))?;
    let raw_flags = dec.u8().map_err(|_| TreeError::Malformed("node flags"))?;
    // Every bit of the byte is known from version 2 (`NodeFlags::KNOWN_MASK`
    // is `0xFF`); a new flag needs a new byte and a new version.
    let flags = NodeFlags(raw_flags);
    let has_extent = dec.bool().map_err(|_| TreeError::Malformed("extent opt"))?;
    let extent = if has_extent {
        let offset = decode_u32(dec, "extent offset")?;
        let len = decode_u32(dec, "extent len")?;
        let bits = dec.u8().map_err(|_| TreeError::Malformed("extent bits"))?;
        if bits & !(EXTENT_MACRO | EXTENT_SCANNED) != 0 {
            return Err(TreeError::Malformed("unknown extent bits"));
        }
        Some(RelExtent {
            offset,
            len,
            macro_expanded: bits & EXTENT_MACRO != 0,
            scanned: bits & EXTENT_SCANNED != 0,
        })
    } else {
        None
    };
    let expr_info = if flags.is_expr() {
        let idx = decode_u32(dec, "type idx")? as usize;
        let &ty = types.get(idx).ok_or(TreeError::Malformed("type idx out of bounds"))?;
        let vc_raw = dec.u8().map_err(|_| TreeError::Malformed("value category"))?;
        let value_category =
            ValueCategoryTag::from_u8(vc_raw).ok_or(TreeError::Malformed("bad value category"))?;
        Some(ExprHoleInfo { ty, value_category })
    } else {
        None
    };
    let child_count = decode_u32(dec, "child_count")?;
    Ok(DecodedHead { shallow, flags, extent, expr_info, child_count })
}

#[allow(clippy::too_many_lines, reason = "iterative stack machine decoding SpineNode/SpineMerkle")]
fn decode_spine_node(
    dec: &mut Decoder<'_>,
    types: &[Digest],
    lim: Limits,
) -> Result<SpineNode, TreeError> {
    enum Task {
        ReadNode(usize),
        BuildNode(DecodedHead),
        ReadMerkle(bool, usize),
        BuildBranch,
        BuildLeaf,
    }
    enum Val {
        Node(SpineNode),
        Merkle(SpineMerkle),
    }

    let mut tasks = vec![Task::ReadNode(0)];
    let mut vals: Vec<Val> = Vec::new();
    let mut items = 0usize;

    while let Some(task) = tasks.pop() {
        match task {
            Task::ReadNode(depth) => {
                if depth > lim.depth {
                    return Err(TreeError::Malformed("spine exceeds max depth"));
                }
                items += 1;
                if items > lim.items {
                    return Err(TreeError::Malformed("spine exceeds max items"));
                }
                let head = decode_node_head(dec, types)?;
                if head.child_count == 0 {
                    vals.push(Val::Node(SpineNode {
                        shallow: head.shallow,
                        flags: head.flags,
                        extent: head.extent,
                        expr_info: head.expr_info,
                        child_count: 0,
                        children: None,
                    }));
                } else {
                    let is_list = head.flags.is_list();
                    tasks.push(Task::BuildNode(head));
                    tasks.push(Task::ReadMerkle(is_list, depth + 1));
                }
            }
            Task::BuildNode(head) => {
                let Some(Val::Merkle(m)) = vals.pop() else {
                    return Err(TreeError::Malformed("missing merkle child"));
                };
                vals.push(Val::Node(SpineNode {
                    shallow: head.shallow,
                    flags: head.flags,
                    extent: head.extent,
                    expr_info: head.expr_info,
                    child_count: head.child_count,
                    children: Some(Box::new(m)),
                }));
            }
            Task::ReadMerkle(is_list, depth) => {
                if depth > lim.depth {
                    return Err(TreeError::Malformed("spine exceeds max depth"));
                }
                items += 1;
                if items > lim.items {
                    return Err(TreeError::Malformed("spine exceeds max items"));
                }
                let tag = dec.u8().map_err(|_| TreeError::Malformed("merkle tag"))?;
                match tag {
                    MERKLE_PRUNED => {
                        let count = decode_u32(dec, "pruned count")?;
                        if count == 0 {
                            return Err(TreeError::Malformed("zero pruned count"));
                        }
                        let t = if is_list {
                            MerkleT::Sl2(
                                Sl2::decode(dec)
                                    .map_err(|_| TreeError::Malformed("invalid SL_2 matrix"))?,
                            )
                        } else {
                            MerkleT::Hash(
                                dec.digest()
                                    .map_err(|_| TreeError::Malformed("pruned t digest"))?,
                            )
                        };
                        let a =
                            dec.digest().map_err(|_| TreeError::Malformed("pruned a digest"))?;
                        let has_bounds =
                            dec.bool().map_err(|_| TreeError::Malformed("pruned bounds opt"))?;
                        let bounds = if has_bounds {
                            let lo = decode_u32(dec, "bounds lo")?;
                            let hi = decode_u32(dec, "bounds hi")?;
                            if lo > hi {
                                return Err(TreeError::Malformed("reversed bounds"));
                            }
                            Some((lo, hi))
                        } else {
                            None
                        };
                        let any_unknown =
                            dec.bool().map_err(|_| TreeError::Malformed("pruned unknown flag"))?;
                        vals.push(Val::Merkle(SpineMerkle::Pruned {
                            count,
                            t,
                            a,
                            bounds,
                            any_unknown,
                        }));
                    }
                    MERKLE_BRANCH => {
                        tasks.push(Task::BuildBranch);
                        tasks.push(Task::ReadMerkle(is_list, depth + 1));
                        tasks.push(Task::ReadMerkle(is_list, depth + 1));
                    }
                    MERKLE_LEAF => {
                        tasks.push(Task::BuildLeaf);
                        tasks.push(Task::ReadNode(depth + 1));
                    }
                    _ => return Err(TreeError::Malformed("unknown merkle tag")),
                }
            }
            Task::BuildBranch => {
                let Some(Val::Merkle(right)) = vals.pop() else {
                    return Err(TreeError::Malformed("missing right branch"));
                };
                let Some(Val::Merkle(left)) = vals.pop() else {
                    return Err(TreeError::Malformed("missing left branch"));
                };
                vals.push(Val::Merkle(SpineMerkle::Branch {
                    left: Box::new(left),
                    right: Box::new(right),
                }));
            }
            Task::BuildLeaf => {
                let Some(Val::Node(node)) = vals.pop() else {
                    return Err(TreeError::Malformed("missing leaf node"));
                };
                vals.push(Val::Merkle(SpineMerkle::Leaf(Box::new(node))));
            }
        }
    }

    match vals.pop() {
        Some(Val::Node(n)) if vals.is_empty() => Ok(n),
        _ => Err(TreeError::Malformed("unexpected decode end state")),
    }
}

fn decode_tree_node(
    dec: &mut Decoder<'_>,
    types: &[Digest],
    lim: Limits,
) -> Result<TreeNode, TreeError> {
    // MF2 (fix round 2): a head's children are one `Children` task with a
    // counter, not one task per child, so the task stack is bounded by the
    // depth; and the announced children count against `MAX_DECODE_ITEMS`
    // (`pending`) and must fit in the bytes left before anything is pushed.
    enum Task {
        Read(usize),
        Children { depth: usize, left: usize },
        Build(DecodedHead),
    }

    let mut tasks = vec![Task::Read(0)];
    let mut vals: Vec<TreeNode> = Vec::new();
    let mut items = 0usize;
    let mut pending = 0usize;

    while let Some(task) = tasks.pop() {
        match task {
            Task::Children { depth, left } => {
                if left > 0 {
                    tasks.push(Task::Children { depth, left: left - 1 });
                    pending -= 1;
                    tasks.push(Task::Read(depth));
                }
            }
            Task::Read(depth) => {
                if depth > lim.depth {
                    return Err(TreeError::Malformed("full tree exceeds max depth"));
                }
                items += 1;
                if items > lim.items {
                    return Err(TreeError::Malformed("full tree exceeds max items"));
                }
                let head = decode_node_head(dec, types)?;
                let k = head.child_count as usize;
                // Every announced child not yet read, these included, needs
                // at least `MIN_TREE_NODE_BYTES` of what is left.
                if pending.saturating_add(k) > dec.remaining() / MIN_TREE_NODE_BYTES {
                    return Err(TreeError::Malformed("child count exceeds the bytes left"));
                }
                if items + pending + k > lim.items {
                    return Err(TreeError::Malformed("child count exceeds limit"));
                }
                if k == 0 {
                    vals.push(finalize_tree_node(
                        head.shallow,
                        head.flags,
                        head.extent,
                        head.expr_info,
                        Vec::new(),
                    ));
                } else {
                    pending += k;
                    tasks.push(Task::Build(head));
                    tasks.push(Task::Children { depth: depth + 1, left: k });
                }
            }
            Task::Build(head) => {
                let k = head.child_count as usize;
                if vals.len() < k {
                    return Err(TreeError::Malformed("tree child stack underflow"));
                }
                let start = vals.len() - k;
                let children: Vec<TreeNode> = vals.drain(start..).collect();
                vals.push(finalize_tree_node(
                    head.shallow,
                    head.flags,
                    head.extent,
                    head.expr_info,
                    children,
                ));
            }
        }
    }

    match vals.pop() {
        Some(n) if vals.is_empty() => Ok(n),
        _ => Err(TreeError::Malformed("unexpected tree decode state")),
    }
}

/// What [`Spine::decode`] would count for a body: the deepest `depth` it
/// checks against [`MAX_DECODE_DEPTH`] and the `items` it checks against
/// [`MAX_DECODE_ITEMS`]. [`super::spine::spine`] uses it so it never emits a
/// spine its own decoder refuses (SF-A, fix round 2). Iterative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodeCost {
    pub depth: usize,
    pub items: usize,
}

impl DecodeCost {
    pub(crate) const fn fits(self) -> bool {
        self.depth <= MAX_DECODE_DEPTH && self.items <= MAX_DECODE_ITEMS
    }
}

/// [`DecodeCost`] of a pruned body, counted as `decode_spine_node` counts:
/// a node at depth `d` reads its Merkle at `d + 1`; a `Branch` at `d` reads
/// both halves at `d + 1`; a `Leaf` at `d` reads its node at `d + 1`.
pub(crate) fn pruned_decode_cost(root: &SpineNode) -> DecodeCost {
    enum Item<'a> {
        Node(&'a SpineNode, usize),
        Merkle(&'a SpineMerkle, usize),
    }
    let mut cost = DecodeCost { depth: 0, items: 0 };
    let mut stack = vec![Item::Node(root, 0)];
    while let Some(item) = stack.pop() {
        cost.items += 1;
        match item {
            Item::Node(n, d) => {
                cost.depth = cost.depth.max(d);
                if let Some(m) = n.children.as_deref() {
                    stack.push(Item::Merkle(m, d + 1));
                }
            }
            Item::Merkle(m, d) => {
                cost.depth = cost.depth.max(d);
                match m {
                    SpineMerkle::Pruned { .. } => {}
                    SpineMerkle::Branch { left, right } => {
                        stack.push(Item::Merkle(left, d + 1));
                        stack.push(Item::Merkle(right, d + 1));
                    }
                    SpineMerkle::Leaf(c) => stack.push(Item::Node(c, d + 1)),
                }
            }
        }
    }
    cost
}

/// [`DecodeCost`] of a full-tree body: one item per node, a child one level
/// below its parent.
pub(crate) fn tree_decode_cost(root: &TreeNode) -> DecodeCost {
    let mut cost = DecodeCost { depth: 0, items: 0 };
    let mut stack = vec![(root, 0usize)];
    while let Some((n, d)) = stack.pop() {
        cost.items += 1;
        cost.depth = cost.depth.max(d);
        for c in &n.children {
            stack.push((c, d + 1));
        }
    }
    cost
}

/// The body of a spine by reference, so a full tree can be encoded (and
/// measured) in place without cloning it (MF3, fix round 2).
#[derive(Clone, Copy)]
pub(crate) enum BodyRef<'a> {
    Pruned(&'a SpineNode),
    FullTree(&'a TreeNode),
}

/// Encodes `places`, the tree's identity, and `body` in the canonical form
/// of [`Spine::encode`].
pub(crate) fn encode_parts(places: &[ByteRange], ident: &TreeIdent, body: BodyRef<'_>) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u8(SPINE_WIRE_VERSION);
    match ident.owner {
        Some(k) => {
            enc.bool(true).digest(&k);
        }
        None => {
            enc.bool(false);
        }
    }
    enc.u8(ident.kind as u8);

    // Canonical sorted, deduplicated places.
    let mut places = places.to_vec();
    places.sort();
    places.dedup();
    enc.count(places.len());
    for p in &places {
        enc.uv(u64::from(p.offset)).uv(u64::from(p.len));
    }

    // Collect canonical sorted, deduplicated expression type table.
    let mut type_set = BTreeSet::new();
    match body {
        BodyRef::Pruned(root) => collect_spine_types(root, &mut type_set),
        BodyRef::FullTree(root) => collect_tree_types(root, &mut type_set),
    }
    let types: Vec<Digest> = type_set.into_iter().collect();
    enc.count(types.len());
    for d in &types {
        enc.digest(d);
    }

    match body {
        BodyRef::Pruned(root) => {
            enc.u8(BODY_PRUNED);
            encode_spine_node(&mut enc, root, &types);
        }
        BodyRef::FullTree(root) => {
            enc.u8(BODY_FULL_TREE);
            encode_tree_node(&mut enc, root, &types);
        }
    }

    enc.into_bytes()
}
