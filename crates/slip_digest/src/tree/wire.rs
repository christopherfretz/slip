//! Canonical binary serialisation and decoding of [`Spine`] (`spec/digest.md`,
//! WP-185).
//!
//! Format (version 1):
//! ```text
//! Spine      := version: u8 (= 1)
//!               places:  list<(offset: uv, len: uv)>    // strictly ascending
//!               types:   list<digest>                   // strictly ascending
//!               kind:    u8                             // 0 = Pruned, 1 = FullTree
//!               body:    SpineNode (kind=0) | TreeNode (kind=1)
//!
//! NodeHead   := shallow:   digest
//!               flags:     u8
//!               extent:    opt<(offset: uv, len: uv, macro_expanded: bool)>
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
    SpineNode, TreeError, TreeNode, ValueCategoryTag, finalize_tree_node,
};
use super::sl2::Sl2;

/// Wire format version for serialised spines.
pub const SPINE_WIRE_VERSION: u8 = 1;

const BODY_PRUNED: u8 = 0;
const BODY_FULL_TREE: u8 = 1;

const MERKLE_PRUNED: u8 = 0;
const MERKLE_BRANCH: u8 = 1;
const MERKLE_LEAF: u8 = 2;

/// Hard decode limit on total nodes / Merkle entries to prevent `DoS` allocations.
const MAX_DECODE_ITEMS: usize = 2_000_000;

/// Hard decode limit on nesting depth (AST node + Merkle branch levels) so
/// hostile linear chains cannot trigger pathological depth even under
/// `MAX_DECODE_ITEMS`. Genuine chains of 20k+ operators remain well below this.
pub const MAX_DECODE_DEPTH: usize = 65_536;

impl Spine {
    /// Encodes this spine in its unique canonical binary form.
    pub fn encode(&self) -> Vec<u8> {
        let mut enc = Encoder::new();
        enc.u8(SPINE_WIRE_VERSION);

        // Canonical sorted, deduplicated places.
        let mut places = self.places.clone();
        places.sort();
        places.dedup();
        enc.count(places.len());
        for p in &places {
            enc.uv(u64::from(p.offset)).uv(u64::from(p.len));
        }

        // Collect canonical sorted, deduplicated expression type table.
        let mut type_set = BTreeSet::new();
        match &self.body {
            SpineBody::Pruned(root) => collect_spine_types(root, &mut type_set),
            SpineBody::FullTree(root) => collect_tree_types(root, &mut type_set),
        }
        let types: Vec<Digest> = type_set.into_iter().collect();
        enc.count(types.len());
        for d in &types {
            enc.digest(d);
        }

        match &self.body {
            SpineBody::Pruned(root) => {
                enc.u8(BODY_PRUNED);
                encode_spine_node(&mut enc, root, &types);
            }
            SpineBody::FullTree(root) => {
                enc.u8(BODY_FULL_TREE);
                encode_tree_node(&mut enc, root, &types);
            }
        }

        enc.into_bytes()
    }

    /// Decodes a spine from canonical binary bytes, rejecting any truncation,
    /// trailing garbage, non-canonical ordering, unknown flags, invalid `SL_2`
    /// matrix, or out-of-range type index.
    pub fn decode(bytes: &[u8]) -> Result<Spine, TreeError> {
        let mut dec = Decoder::new(bytes);
        let version = dec.u8().map_err(|_| TreeError::Malformed("missing version"))?;
        if version != SPINE_WIRE_VERSION {
            return Err(TreeError::Malformed("unsupported spine version"));
        }

        // Places: strictly ascending.
        let place_count = dec.count().map_err(|_| TreeError::Malformed("places count"))?;
        if place_count > MAX_DECODE_ITEMS {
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
        if type_count > MAX_DECODE_ITEMS {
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
            BODY_PRUNED => SpineBody::Pruned(decode_spine_node(&mut dec, &types)?),
            BODY_FULL_TREE => SpineBody::FullTree(decode_tree_node(&mut dec, &types)?),
            _ => return Err(TreeError::Malformed("unknown body kind")),
        };

        dec.finish().map_err(|_| TreeError::Malformed("trailing bytes after spine"))?;
        Ok(Spine { places, body })
    }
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
            enc.bool(true)
                .uv(u64::from(ext.offset))
                .uv(u64::from(ext.len))
                .bool(ext.macro_expanded);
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
    if raw_flags & !NodeFlags::KNOWN_MASK != 0 {
        return Err(TreeError::Malformed("unknown node flags"));
    }
    let flags = NodeFlags(raw_flags);
    let has_extent = dec.bool().map_err(|_| TreeError::Malformed("extent opt"))?;
    let extent = if has_extent {
        let offset = decode_u32(dec, "extent offset")?;
        let len = decode_u32(dec, "extent len")?;
        let macro_expanded = dec.bool().map_err(|_| TreeError::Malformed("macro flag"))?;
        Some(RelExtent { offset, len, macro_expanded })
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
fn decode_spine_node(dec: &mut Decoder<'_>, types: &[Digest]) -> Result<SpineNode, TreeError> {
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
                if depth > MAX_DECODE_DEPTH {
                    return Err(TreeError::Malformed("spine exceeds max depth"));
                }
                items += 1;
                if items > MAX_DECODE_ITEMS {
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
                if depth > MAX_DECODE_DEPTH {
                    return Err(TreeError::Malformed("spine exceeds max depth"));
                }
                items += 1;
                if items > MAX_DECODE_ITEMS {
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

fn decode_tree_node(dec: &mut Decoder<'_>, types: &[Digest]) -> Result<TreeNode, TreeError> {
    enum Task {
        Read(usize),
        Build(DecodedHead),
    }

    let mut tasks = vec![Task::Read(0)];
    let mut vals: Vec<TreeNode> = Vec::new();
    let mut items = 0usize;

    while let Some(task) = tasks.pop() {
        match task {
            Task::Read(depth) => {
                if depth > MAX_DECODE_DEPTH {
                    return Err(TreeError::Malformed("full tree exceeds max depth"));
                }
                items += 1;
                if items > MAX_DECODE_ITEMS {
                    return Err(TreeError::Malformed("full tree exceeds max items"));
                }
                let head = decode_node_head(dec, types)?;
                let k = head.child_count as usize;
                if k > MAX_DECODE_ITEMS {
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
                    tasks.push(Task::Build(head));
                    for _ in 0..k {
                        tasks.push(Task::Read(depth + 1));
                    }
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
