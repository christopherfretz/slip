//! Core types, hash definitions, and Merkle tree primitives for the tree digest,
//! authentication tree, and spine (`spec/digest.md`, WP-185).

use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;

use super::sl2::Sl2;
use crate::Cause;

/// Tagged digest domains (all ASCII without NUL).
/// The shallow-digest domain, versioned with [`super::SPINE_WIRE_VERSION`]
/// (WP-185 fix round 4, N-d4): any change to what a node's shallow stream
/// holds bumps both, so roots from another build are never equal and its
/// spines are refused by name ([`TreeError::Version`]).
pub(crate) const TAG_SHALLOW: &str = "slip.tree.shallow.v4";
pub(crate) const TAG_NODE: &str = "slip.tree.node.v1";
pub(crate) const TAG_LIST: &str = "slip.tree.list.v1";
pub(crate) const TAG_MERKLE_T: &str = "slip.tree.merkle.v1";
pub(crate) const TAG_EMPTY_T: &str = "slip.tree.empty.v1";
pub(crate) const TAG_HOLE: &str = "slip.tree.hole.v1";
pub(crate) const TAG_HOLE_EXPR: &str = "slip.tree.hole.expr.v1";
pub(crate) const TAG_RUN_COPY: &str = "slip.tree.run.v1";
pub(crate) const TAG_AUTH_NODE: &str = "slip.auth.node.v1";
pub(crate) const TAG_AUTH_EMPTY: &str = "slip.auth.empty.v1";
pub(crate) const TAG_AUTH_LEAF: &str = "slip.auth.leaf.v1";
pub(crate) const TAG_AUTH_MERKLE: &str = "slip.auth.merkle.v1";
pub(crate) const TAG_SPINE_KEY: &str = "slip.spine.key.v1";
/// The authentication root's binding of the tree's identity (WP-185 fix
/// round 6, SF-F1): `a_root = H("slip.auth.root.v1", kind, owner,
/// a(root))`.
pub(crate) const TAG_AUTH_ROOT: &str = "slip.auth.root.v1";
/// The image a tree or a flat walk was made from ([`super::image_id`]).
pub(crate) const TAG_IMAGE: &str = "slip.tree.image.v1";

/// A byte range relative to an entity's first byte (`[offset, offset + len)`).
///
/// `len == 0` represents a zero-length insertion point at `offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteRange {
    pub offset: u32,
    pub len: u32,
}

impl ByteRange {
    pub const fn new(offset: u32, len: u32) -> ByteRange {
        ByteRange { offset, len }
    }

    pub const fn end(self) -> u32 {
        self.offset.saturating_add(self.len)
    }

    pub const fn is_empty(self) -> bool {
        self.len == 0
    }
}

/// An authenticated extent of a node relative to the entity's first byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RelExtent {
    pub offset: u32,
    pub len: u32,
    /// `true` when the node came from a macro expansion (its extent is the
    /// written invocation or macro argument that spells it).
    pub macro_expanded: bool,
    /// `true` when a bound of the extent was found by Slip scanning raw
    /// bytes, not read from a record Kiln made while parsing (WP-185 fix
    /// round 6, `spec/digest.md` §15.5 rule (g)): a function's parameter
    /// list parentheses, a call's or construction's opening bracket, a
    /// ctor initialiser's closing bracket, a `goto`'s label and `;`.
    /// `locate` never makes such an extent a hole's boundary.
    pub scanned: bool,
}

impl RelExtent {
    pub const fn range(self) -> ByteRange {
        ByteRange { offset: self.offset, len: self.len }
    }

    pub const fn end(self) -> u32 {
        self.offset.saturating_add(self.len)
    }

    pub const fn bounds(self) -> (u32, u32) {
        (self.offset, self.end())
    }
}

/// Value category of an expression hole (`08` §9.2 rule 2 & 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ValueCategoryTag {
    LValue = 0,
    XValue = 1,
    PrValue = 2,
}

impl ValueCategoryTag {
    pub const fn from_u8(v: u8) -> Option<ValueCategoryTag> {
        match v {
            0 => Some(ValueCategoryTag::LValue),
            1 => Some(ValueCategoryTag::XValue),
            2 => Some(ValueCategoryTag::PrValue),
            _ => None,
        }
    }
}

/// Type and value category of an expression node, used when that node becomes
/// an expression hole (`08` §9.2 rule 2 & 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExprHoleInfo {
    pub ty: Digest,
    pub value_category: ValueCategoryTag,
}

/// Packed per-node flags authenticated in `a(n)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NodeFlags(pub u8);

impl NodeFlags {
    /// Node is written in source (as opposed to compiler-implicit).
    pub const WRITTEN: u8 = 1 << 0;
    /// Node's children form a variable-length list (hashed with `SL_2(F_p)`).
    pub const IS_LIST: u8 = 1 << 1;
    /// Redundant `ParenExpr`: transparent in `t(n)` (`t(paren) = t(child)`),
    /// while carrying its extent in `a(n)` so `locate` can target `(x)`.
    pub const TRANSPARENT_PAREN: u8 = 1 << 2;
    /// `ImplicitCastExpr(LValueToRValue)` of a scalar type: absorbed into a
    /// direct child expression hole (`08` §9.2 rule 5).
    pub const L2R_SCALAR: u8 = 1 << 3;
    /// Node is an expression (carries `ExprHoleInfo`).
    pub const IS_EXPR: u8 = 1 << 4;
    /// Synthetic list wrapper (e.g. call argument list): when `locate` stops
    /// here, it always yields a `Hole::ListRun`.
    pub const SYNTHETIC_LIST: u8 = 1 << 5;
    /// Entity tree is indeterminate (`EntityTree::cause.is_some()`): set on
    /// the root node so `check` refuses even a manually constructed spine.
    pub const INDETERMINATE: u8 = 1 << 6;
    /// The node's extent spells source the node does not hold (WP-185 fix
    /// round 4, `spec/digest.md` §15.5 rule (b)): an instantiated
    /// declaration whose extent is its pattern's (an uninstantiated body,
    /// initialiser or member), a definition-class declaration whose
    /// definition is in its `definition` tree, an instantiated field's
    /// default member initialiser. `locate` stops at such a node only for a
    /// range equal to its extent.
    pub const PARTIAL: u8 = 1 << 7;

    /// The flag bits a node may carry: all eight from version 2
    /// ([`super::SPINE_WIRE_VERSION`]). A new flag needs a new byte and a
    /// new version.
    pub const KNOWN_MASK: u8 = 0xFF;

    pub const fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    pub const fn written(self) -> bool {
        self.has(Self::WRITTEN)
    }

    pub const fn is_list(self) -> bool {
        self.has(Self::IS_LIST)
    }

    pub const fn transparent_paren(self) -> bool {
        self.has(Self::TRANSPARENT_PAREN)
    }

    pub const fn l2r_scalar(self) -> bool {
        self.has(Self::L2R_SCALAR)
    }

    pub const fn is_expr(self) -> bool {
        self.has(Self::IS_EXPR)
    }

    pub const fn synthetic_list(self) -> bool {
        self.has(Self::SYNTHETIC_LIST)
    }

    pub const fn indeterminate(self) -> bool {
        self.has(Self::INDETERMINATE)
    }

    pub const fn partial(self) -> bool {
        self.has(Self::PARTIAL)
    }
}

/// Path from the entity's root to a node (child indices at each level).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodePath(pub Vec<u32>);

/// What `locate` returns: either a whole node or a contiguous run of children
/// in a list (`start == end` for a zero-length gap).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hole {
    Node { path: NodePath },
    ListRun { path: NodePath, start: u32, end: u32 },
}

/// Errors returned by `locate`, `check`, `holed`, `spine`, and wire decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TreeError {
    /// The byte range does not lie inside the entity's authenticated extent.
    OutOfBounds,
    /// The byte range spells more than one node (e.g. macro argument expanded
    /// twice or pack expansion), lands on an implicit node, or cannot align.
    Unaligned,
    /// The spine stopped above the node `locate` must reach.
    SpineTooShallow,
    /// Recomputed `t`-root differs from stored `t`-root.
    TreeRootMismatch,
    /// Recomputed `a`-root differs from stored `a`-root.
    AuthRootMismatch,
    /// Serialised spine bytes are malformed or non-canonical.
    Malformed(&'static str),
    /// The spine was written by a build whose tree encoding version (the
    /// value, the spine's first byte) is not [`super::SPINE_WIRE_VERSION`]:
    /// its shallow digests and flags are another encoding's (N-d4).
    Version(u8),
    /// Entity tree is indeterminate or exceeded structural bounds.
    Indeterminate(Cause),
    /// `spine` cannot emit a spine that [`Spine::decode`] accepts: both the
    /// pruned form and the full tree exceed a decode limit (SF-A). The text
    /// names the limit.
    SpineLimit(&'static str),
}

impl std::fmt::Display for TreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TreeError::OutOfBounds => f.write_str("byte range outside entity extent"),
            TreeError::Unaligned => f.write_str("byte range is unaligned"),
            TreeError::SpineTooShallow => f.write_str("spine stops above the edit"),
            TreeError::TreeRootMismatch => f.write_str("spine tree-digest root mismatch"),
            TreeError::AuthRootMismatch => f.write_str("spine authentication root mismatch"),
            TreeError::Malformed(why) => write!(f, "malformed spine: {why}"),
            TreeError::Version(v) => write!(
                f,
                "spine written by tree encoding version {v}; this build reads version {}",
                super::SPINE_WIRE_VERSION
            ),
            TreeError::Indeterminate(c) => write!(f, "indeterminate entity tree: {c}"),
            TreeError::SpineLimit(why) => write!(f, "no decodable spine: {why}"),
        }
    }
}

impl std::error::Error for TreeError {}

/// Authenticated information about a copy source read from a tree or spine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopySource {
    pub hole: Hole,
    pub node_digest: Digest,
    pub extent: Option<RelExtent>,
    pub expr_info: Option<ExprHoleInfo>,
}

/// The `t`-side summary of a Merkle subtree over children:
/// a 32-byte BLAKE3 digest for non-list parents, or an `SL_2(F_p)` matrix for
/// list parents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MerkleT {
    Hash(Digest),
    Sl2(Sl2),
}

/// One node of an authenticated entity tree (in-memory, also stored in
/// `SpineBody::FullTree`).
///
/// `Clone`, `PartialEq`, `Debug` and `Drop` are written by hand and are
/// iterative (MF3, fix round 2): the derived ones recurse once per level and
/// overflow the stack on deep honest trees. `Debug` prints this node's own
/// fields and the number of children, not the subtree.
pub struct TreeNode {
    /// Hash of this node's shallow properties (`H("slip.tree.shallow.v4", ...)`).
    pub shallow: Digest,
    pub flags: NodeFlags,
    /// Extent relative to the entity's first byte, if this node has a file extent.
    pub extent: Option<RelExtent>,
    /// Present iff `flags.is_expr()` (and for `L2R_SCALAR`, holds the converted type).
    pub expr_info: Option<ExprHoleInfo>,
    /// Children in source / AST walk order.
    pub children: Vec<TreeNode>,
    /// Cached unholed tree digest `t(n)`.
    pub t_digest: Digest,
    /// Cached authentication digest `a(n)`.
    pub a_digest: Digest,
    /// Bounding byte extent `[min_lo, max_hi)` of this subtree, if any node has an extent.
    pub bounds: Option<(u32, u32)>,
    /// Whether any written node in this subtree lacks a file extent.
    pub any_unknown: bool,
}

impl Drop for TreeNode {
    fn drop(&mut self) {
        let mut stack = std::mem::take(&mut self.children);
        while let Some(mut node) = stack.pop() {
            stack.extend(std::mem::take(&mut node.children));
        }
    }
}

/// Which unit a tree stands for (WP-185 fix round 6, SF-F1): an entity's
/// own unit ([`super::TreeContext::entity_tree`]) or its resolved
/// `definition` unit ([`super::TreeContext::definition_tree`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TreeKind {
    Entity = 0,
    Definition = 1,
}

/// What a tree is of (WP-185 fix round 6, SF-F1): the entity and which of
/// its units. [`super::edit_verdict`] refuses a flat side whose identity is
/// not its tree's ([`super::FlatSide::ident`]). Both are the same in every
/// translation unit that sees the entity, so `a_root`, which binds them,
/// stays content-addressed; the image a tree was built from is not part of
/// it ([`EntityTree::image`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TreeIdent {
    /// The key of the entity the tree is of ([`super::TreeContext::entity_key`]);
    /// `None` when it has none (the tree is then indeterminate, `key/none`).
    pub owner: Option<Digest>,
    /// Whether the tree is the entity's or its definition's.
    pub kind: TreeKind,
}

/// The authenticated tree of one entity, computed on demand in one bottom-up pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityTree {
    pub base_file: Option<FileId>,
    pub base_offset: u32,
    pub root: TreeNode,
    pub t_root: Digest,
    /// [`auth_root`] of `ident` and the root's `a(n)`.
    pub a_root: Digest,
    pub cause: Option<Cause>,
    /// What the tree is of; bound into `a_root`.
    pub ident: TreeIdent,
    /// The image the tree was built from ([`super::image_id`] of its
    /// translation unit's buffers); in neither root. The verdict refuses a
    /// flat side of another image.
    pub image: Digest,
}

impl EntityTree {
    /// A tree over `root` built from `image`, with its two roots computed:
    /// `t_root` is the root's `t(n)`, `a_root` binds `ident` to its `a(n)`.
    pub fn new(
        root: TreeNode,
        base_file: Option<FileId>,
        base_offset: u32,
        (ident, image): (TreeIdent, Digest),
        cause: Option<Cause>,
    ) -> EntityTree {
        EntityTree {
            base_file,
            base_offset,
            t_root: root.t_digest,
            a_root: auth_root(&ident, &root.a_digest),
            root,
            cause,
            ident,
            image,
        }
    }
}

/// The authentication root of a tree (WP-185 fix round 6, SF-F1): its
/// root's `a(n)` bound to the tree's identity (the entity and its kind), so
/// a spine that passes [`super::check`] against a stored `a_root` carries
/// the identity the tree had, and [`super::edit_verdict`] can refuse a flat
/// side of another unit. `t_root` binds neither: it is the content's
/// digest.
pub fn auth_root(ident: &TreeIdent, a: &Digest) -> Digest {
    let mut e = Encoder::new();
    e.u8(ident.kind as u8);
    match ident.owner {
        Some(k) => {
            e.bool(true).digest(&k);
        }
        None => {
            e.bool(false);
        }
    }
    e.digest(a);
    tagged_digest(TAG_AUTH_ROOT, e.as_bytes())
}

/// One expanded node in a pruned spine.
///
/// `Clone`, `PartialEq`, `Debug` and `Drop` are hand-written and iterative
/// (see [`TreeNode`]).
pub struct SpineNode {
    pub shallow: Digest,
    pub flags: NodeFlags,
    pub extent: Option<RelExtent>,
    pub expr_info: Option<ExprHoleInfo>,
    pub child_count: u32,
    pub children: Option<Box<SpineMerkle>>,
}

/// A pruned balanced binary Merkle tree over a node's children `[lo..hi)`.
///
/// `Clone`, `PartialEq`, `Debug` and `Drop` are hand-written and iterative
/// (see [`TreeNode`]).
pub enum SpineMerkle {
    /// Pruned subtree covering `count` leaves (`count >= 1`).
    Pruned { count: u32, t: MerkleT, a: Digest, bounds: Option<(u32, u32)>, any_unknown: bool },
    /// Internal binary split of `[lo..hi)` at `mid = lo + (hi - lo) / 2`.
    Branch { left: Box<SpineMerkle>, right: Box<SpineMerkle> },
    /// Expanded single child leaf (`count == 1`).
    Leaf(Box<SpineNode>),
}

const fn dummy_pruned_merkle() -> SpineMerkle {
    SpineMerkle::Pruned {
        count: 0,
        t: MerkleT::Hash(Digest([0; 32])),
        a: Digest([0; 32]),
        bounds: None,
        any_unknown: false,
    }
}

fn drain_spine_merkle_children(m: &mut SpineMerkle, stack: &mut Vec<SpineMerkle>) {
    match m {
        SpineMerkle::Pruned { .. } => {}
        SpineMerkle::Branch { left, right } => {
            if !matches!(**left, SpineMerkle::Pruned { .. }) {
                stack.push(std::mem::replace(&mut **left, dummy_pruned_merkle()));
            }
            if !matches!(**right, SpineMerkle::Pruned { .. }) {
                stack.push(std::mem::replace(&mut **right, dummy_pruned_merkle()));
            }
        }
        SpineMerkle::Leaf(node) => {
            if let Some(child_m) = node.children.take() {
                stack.push(*child_m);
            }
        }
    }
}

impl Drop for SpineNode {
    fn drop(&mut self) {
        if let Some(m) = self.children.take() {
            drop(m);
        }
    }
}

impl Drop for SpineMerkle {
    fn drop(&mut self) {
        let mut stack: Vec<SpineMerkle> = Vec::new();
        drain_spine_merkle_children(self, &mut stack);
        while let Some(mut m) = stack.pop() {
            drain_spine_merkle_children(&mut m, &mut stack);
        }
    }
}

// ---------------------------------------------------------------------------
// Iterative Clone / PartialEq / Debug (MF3, fix round 2). The derived forms
// recurse once per tree level; these use an explicit heap stack.

impl TreeNode {
    /// A copy of this node's own fields with `children` given.
    fn with_children(&self, children: Vec<TreeNode>) -> TreeNode {
        TreeNode {
            shallow: self.shallow,
            flags: self.flags,
            extent: self.extent,
            expr_info: self.expr_info,
            children,
            t_digest: self.t_digest,
            a_digest: self.a_digest,
            bounds: self.bounds,
            any_unknown: self.any_unknown,
        }
    }

    fn own_fields_eq(&self, other: &TreeNode) -> bool {
        self.shallow == other.shallow
            && self.flags == other.flags
            && self.extent == other.extent
            && self.expr_info == other.expr_info
            && self.children.len() == other.children.len()
            && self.t_digest == other.t_digest
            && self.a_digest == other.a_digest
            && self.bounds == other.bounds
            && self.any_unknown == other.any_unknown
    }
}

impl Clone for TreeNode {
    fn clone(&self) -> TreeNode {
        struct Frame<'a> {
            src: &'a TreeNode,
            next: usize,
            kids: Vec<TreeNode>,
        }
        let mut stack =
            vec![Frame { src: self, next: 0, kids: Vec::with_capacity(self.children.len()) }];
        loop {
            let top = stack.last_mut().expect("clone stack non-empty");
            let src = top.src;
            if top.next < src.children.len() {
                let c = &src.children[top.next];
                top.next += 1;
                stack.push(Frame { src: c, next: 0, kids: Vec::with_capacity(c.children.len()) });
                continue;
            }
            let f = stack.pop().expect("clone stack non-empty");
            let node = f.src.with_children(f.kids);
            match stack.last_mut() {
                Some(parent) => parent.kids.push(node),
                None => return node,
            }
        }
    }
}

impl PartialEq for TreeNode {
    fn eq(&self, other: &TreeNode) -> bool {
        let mut stack = vec![(self, other)];
        while let Some((a, b)) = stack.pop() {
            if !a.own_fields_eq(b) {
                return false;
            }
            stack.extend(a.children.iter().zip(&b.children));
        }
        true
    }
}

impl Eq for TreeNode {}

impl std::fmt::Debug for TreeNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TreeNode")
            .field("shallow", &self.shallow)
            .field("flags", &self.flags)
            .field("extent", &self.extent)
            .field("expr_info", &self.expr_info)
            .field("children", &format_args!("[{} children]", self.children.len()))
            .field("t_digest", &self.t_digest)
            .field("a_digest", &self.a_digest)
            .field("bounds", &self.bounds)
            .field("any_unknown", &self.any_unknown)
            .finish()
    }
}

impl SpineNode {
    fn own_fields_eq(&self, other: &SpineNode) -> bool {
        self.shallow == other.shallow
            && self.flags == other.flags
            && self.extent == other.extent
            && self.expr_info == other.expr_info
            && self.child_count == other.child_count
            && self.children.is_some() == other.children.is_some()
    }
}

/// One side of an iterative walk over a spine: a node or a Merkle entry.
#[derive(Clone, Copy)]
enum SpineRef<'a> {
    Node(&'a SpineNode),
    Merkle(&'a SpineMerkle),
}

/// Iterative deep copy of the spine part rooted at `root`.
fn clone_spine_part(root: SpineRef<'_>) -> SpineOwned {
    enum Task<'a> {
        Enter(SpineRef<'a>),
        FinishNode(&'a SpineNode),
        FinishBranch,
        FinishLeaf,
    }
    let mut tasks = vec![Task::Enter(root)];
    let mut outs: Vec<SpineOwned> = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Enter(SpineRef::Node(n)) => {
                tasks.push(Task::FinishNode(n));
                if let Some(m) = n.children.as_deref() {
                    tasks.push(Task::Enter(SpineRef::Merkle(m)));
                }
            }
            Task::Enter(SpineRef::Merkle(m)) => match m {
                SpineMerkle::Pruned { count, t, a, bounds, any_unknown } => {
                    outs.push(SpineOwned::Merkle(SpineMerkle::Pruned {
                        count: *count,
                        t: *t,
                        a: *a,
                        bounds: *bounds,
                        any_unknown: *any_unknown,
                    }));
                }
                SpineMerkle::Branch { left, right } => {
                    tasks.push(Task::FinishBranch);
                    tasks.push(Task::Enter(SpineRef::Merkle(right)));
                    tasks.push(Task::Enter(SpineRef::Merkle(left)));
                }
                SpineMerkle::Leaf(c) => {
                    tasks.push(Task::FinishLeaf);
                    tasks.push(Task::Enter(SpineRef::Node(c)));
                }
            },
            Task::FinishNode(n) => {
                let children = if n.children.is_some() {
                    let Some(SpineOwned::Merkle(m)) = outs.pop() else {
                        unreachable!("clone: merkle pushed before its node finishes")
                    };
                    Some(Box::new(m))
                } else {
                    None
                };
                outs.push(SpineOwned::Node(SpineNode {
                    shallow: n.shallow,
                    flags: n.flags,
                    extent: n.extent,
                    expr_info: n.expr_info,
                    child_count: n.child_count,
                    children,
                }));
            }
            Task::FinishBranch => {
                let Some(SpineOwned::Merkle(right)) = outs.pop() else {
                    unreachable!("clone: right branch pushed")
                };
                let Some(SpineOwned::Merkle(left)) = outs.pop() else {
                    unreachable!("clone: left branch pushed")
                };
                outs.push(SpineOwned::Merkle(SpineMerkle::Branch {
                    left: Box::new(left),
                    right: Box::new(right),
                }));
            }
            Task::FinishLeaf => {
                let Some(SpineOwned::Node(n)) = outs.pop() else {
                    unreachable!("clone: leaf node pushed")
                };
                outs.push(SpineOwned::Merkle(SpineMerkle::Leaf(Box::new(n))));
            }
        }
    }
    outs.pop().expect("clone yields one value")
}

enum SpineOwned {
    Node(SpineNode),
    Merkle(SpineMerkle),
}

/// Iterative structural equality of two spine parts.
fn spine_parts_eq(a: SpineRef<'_>, b: SpineRef<'_>) -> bool {
    let mut stack = vec![(a, b)];
    while let Some(pair) = stack.pop() {
        match pair {
            (SpineRef::Node(x), SpineRef::Node(y)) => {
                if !x.own_fields_eq(y) {
                    return false;
                }
                if let (Some(mx), Some(my)) = (x.children.as_deref(), y.children.as_deref()) {
                    stack.push((SpineRef::Merkle(mx), SpineRef::Merkle(my)));
                }
            }
            (SpineRef::Merkle(x), SpineRef::Merkle(y)) => match (x, y) {
                (
                    SpineMerkle::Pruned { count: c1, t: t1, a: a1, bounds: b1, any_unknown: u1 },
                    SpineMerkle::Pruned { count: c2, t: t2, a: a2, bounds: b2, any_unknown: u2 },
                ) => {
                    if c1 != c2 || t1 != t2 || a1 != a2 || b1 != b2 || u1 != u2 {
                        return false;
                    }
                }
                (
                    SpineMerkle::Branch { left: l1, right: r1 },
                    SpineMerkle::Branch { left: l2, right: r2 },
                ) => {
                    stack.push((SpineRef::Merkle(r1), SpineRef::Merkle(r2)));
                    stack.push((SpineRef::Merkle(l1), SpineRef::Merkle(l2)));
                }
                (SpineMerkle::Leaf(n1), SpineMerkle::Leaf(n2)) => {
                    stack.push((SpineRef::Node(n1), SpineRef::Node(n2)));
                }
                _ => return false,
            },
            _ => return false,
        }
    }
    true
}

impl Clone for SpineNode {
    fn clone(&self) -> SpineNode {
        match clone_spine_part(SpineRef::Node(self)) {
            SpineOwned::Node(n) => n,
            SpineOwned::Merkle(_) => unreachable!("node clone yields a node"),
        }
    }
}

impl Clone for SpineMerkle {
    fn clone(&self) -> SpineMerkle {
        match clone_spine_part(SpineRef::Merkle(self)) {
            SpineOwned::Merkle(m) => m,
            SpineOwned::Node(_) => unreachable!("merkle clone yields a merkle"),
        }
    }
}

impl PartialEq for SpineNode {
    fn eq(&self, other: &SpineNode) -> bool {
        spine_parts_eq(SpineRef::Node(self), SpineRef::Node(other))
    }
}

impl Eq for SpineNode {}

impl PartialEq for SpineMerkle {
    fn eq(&self, other: &SpineMerkle) -> bool {
        spine_parts_eq(SpineRef::Merkle(self), SpineRef::Merkle(other))
    }
}

impl Eq for SpineMerkle {}

impl std::fmt::Debug for SpineNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpineNode")
            .field("shallow", &self.shallow)
            .field("flags", &self.flags)
            .field("extent", &self.extent)
            .field("expr_info", &self.expr_info)
            .field("child_count", &self.child_count)
            .field(
                "children",
                &format_args!("{}", if self.children.is_some() { "[merkle]" } else { "None" }),
            )
            .finish()
    }
}

impl std::fmt::Debug for SpineMerkle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpineMerkle::Pruned { count, t, a, bounds, any_unknown } => f
                .debug_struct("Pruned")
                .field("count", count)
                .field("t", t)
                .field("a", a)
                .field("bounds", bounds)
                .field("any_unknown", any_unknown)
                .finish(),
            SpineMerkle::Branch { .. } => f.write_str("Branch { .. }"),
            SpineMerkle::Leaf(n) => f.debug_tuple("Leaf").field(n).finish(),
        }
    }
}

/// The body of a [`Spine`]: either a pruned Merkle spine or the full
/// authenticated tree when the pruned form would be larger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpineBody {
    Pruned(SpineNode),
    FullTree(TreeNode),
}

/// A content-addressed, self-authenticating spine for an entity and a set of
/// places (sites and copy sources inside sites).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spine {
    /// Canonical sorted, deduplicated set of places this spine was built for.
    pub places: Vec<ByteRange>,
    /// The tree's [`EntityTree::ident`], authenticated by `a_root`
    /// ([`auth_root`]).
    pub ident: TreeIdent,
    pub body: SpineBody,
}

impl Spine {
    /// Whether this spine used the full-tree fallback.
    pub fn is_full_tree(&self) -> bool {
        matches!(self.body, SpineBody::FullTree(_))
    }

    /// Content key: `H("slip.spine.key.v1", t_root, a_root, places)`.
    pub fn key(&self, t_root: Digest, a_root: Digest) -> Digest {
        spine_key(t_root, a_root, &self.places)
    }

    /// Maximum number of `Pruned` sibling pairs at any single node's Merkle
    /// tree in this spine (0 for `FullTree`).
    pub fn max_sibling_pairs_at_any_level(&self) -> usize {
        match &self.body {
            SpineBody::FullTree(_) => 0,
            SpineBody::Pruned(root) => max_pruned_siblings_in_node(root),
        }
    }
}

fn max_pruned_siblings_in_node(root: &SpineNode) -> usize {
    let mut best = 0usize;
    let mut node_stack = vec![root];
    while let Some(node) = node_stack.pop() {
        let Some(merkle) = node.children.as_deref() else { continue };
        let mut pruned_here = 0usize;
        let mut m_stack = vec![merkle];
        while let Some(m) = m_stack.pop() {
            match m {
                SpineMerkle::Pruned { .. } => pruned_here += 1,
                SpineMerkle::Branch { left, right } => {
                    m_stack.push(right);
                    m_stack.push(left);
                }
                SpineMerkle::Leaf(child) => node_stack.push(child),
            }
        }
        best = best.max(pruned_here);
    }
    best
}

// ---------------------------------------------------------------------------
// Hash functions

/// Non-expression hole marker `H("slip.tree.hole.v1", "")`.
pub fn hole_digest() -> Digest {
    tagged_digest(TAG_HOLE, b"")
}

/// `SL_2(F_p)` matrix for a list hole (0, 1, or many elements).
pub fn hole_sl2() -> Sl2 {
    Sl2::from_digest(&hole_digest())
}

/// Expression hole marker `H("slip.tree.hole.expr.v1", ty, valcat)`.
pub fn expr_hole_digest(info: ExprHoleInfo) -> Digest {
    let mut e = Encoder::new();
    e.digest(&info.ty).u8(info.value_category as u8);
    tagged_digest(TAG_HOLE_EXPR, e.as_bytes())
}

/// Digest of a list-run copy source (`H("slip.tree.run.v1", sl2_bytes)`).
pub(crate) fn run_copy_digest(m: &Sl2) -> Digest {
    tagged_digest(TAG_RUN_COPY, &m.to_bytes())
}

/// Empty children root for a non-list node's `t`.
pub(crate) fn empty_t_root() -> Digest {
    tagged_digest(TAG_EMPTY_T, b"")
}

/// Empty children root for `a`.
pub(crate) fn empty_a_root() -> Digest {
    tagged_digest(TAG_AUTH_EMPTY, b"")
}

/// `t(n)` of a non-list node: `H("slip.tree.node.v1", shallow, children_t_root)`.
pub(crate) fn node_t_hash(shallow: &Digest, children_t_root: &Digest) -> Digest {
    let mut e = Encoder::new();
    e.digest(shallow).digest(children_t_root);
    tagged_digest(TAG_NODE, e.as_bytes())
}

/// `t(n)` of a list node: `H("slip.tree.list.v1", shallow, sl2_bytes)`.
pub(crate) fn list_t_hash(shallow: &Digest, product: &Sl2) -> Digest {
    let mut e = Encoder::new();
    e.digest(shallow);
    product.encode(&mut e);
    tagged_digest(TAG_LIST, e.as_bytes())
}

/// Internal binary Merkle node for non-list `t`: `H("slip.tree.merkle.v1", left, right)`.
pub(crate) fn merkle_t_hash(left: &Digest, right: &Digest) -> Digest {
    let mut e = Encoder::new();
    e.digest(left).digest(right);
    tagged_digest(TAG_MERKLE_T, e.as_bytes())
}

/// Encodes a child/block `t`-summary (`Hash` or `SL_2` matrix) into `e` so
/// `a_leaf` and `a_merkle` bind every pruned block's `t`-summary (preventing
/// associative `SL_2` malleability across pruned siblings).
fn encode_merkle_t(e: &mut Encoder, t: &MerkleT) {
    match t {
        MerkleT::Hash(h) => {
            e.u8(0).digest(h);
        }
        MerkleT::Sl2(m) => {
            e.u8(1);
            m.encode(e);
        }
    }
}

/// Authentication hash of a single child leaf in a parent's Merkle tree.
pub(crate) fn auth_leaf_hash(
    t: &MerkleT,
    a: &Digest,
    bounds: Option<(u32, u32)>,
    any_unknown: bool,
) -> Digest {
    let mut e = Encoder::new();
    encode_merkle_t(&mut e, t);
    e.digest(a);
    encode_bounds(&mut e, bounds);
    e.bool(any_unknown);
    tagged_digest(TAG_AUTH_LEAF, e.as_bytes())
}

/// Recomputed `(t_digest, a_digest, bounds, any_unknown)` summary of a node.
pub(crate) type NodeSummary = (Digest, Digest, Option<(u32, u32)>, bool);

/// Result of verifying and recomputing a [`TreeNode`] or [`SpineNode`] for [`super::spine::check`].
pub(crate) struct CheckedSummary {
    pub t_digest: Digest,
    pub a_digest: Digest,
    pub any_indeterminate: bool,
    pub caches_valid: bool,
}

/// One child's authenticated metadata input to [`auth_merkle_hash`].
#[derive(Clone, Copy)]
pub(crate) struct AuthBranchHalf<'a> {
    pub t: &'a MerkleT,
    pub a: &'a Digest,
    pub bounds: Option<(u32, u32)>,
    pub any_unknown: bool,
    pub count: u32,
}

/// Internal binary Merkle node for `a`.
pub(crate) fn auth_merkle_hash(left: AuthBranchHalf<'_>, right: AuthBranchHalf<'_>) -> Digest {
    let mut e = Encoder::new();
    encode_merkle_t(&mut e, left.t);
    encode_merkle_t(&mut e, right.t);
    e.digest(left.a).digest(right.a);
    encode_bounds(&mut e, left.bounds);
    encode_bounds(&mut e, right.bounds);
    e.bool(left.any_unknown).bool(right.any_unknown);
    e.uv(u64::from(left.count)).uv(u64::from(right.count));
    tagged_digest(TAG_AUTH_MERKLE, e.as_bytes())
}

/// The children summary a node's `a(n)` commits (MF1, fix round 2): the
/// Merkle root `a` over the children, and the children's union `bounds` and
/// `any_unknown`. Committing the last two here (and not only in a parent's
/// `a_leaf`) authenticates a whole-children `SpineMerkle::Pruned` block's
/// `bounds` and `any_unknown`, which nothing else binds, and with them the
/// root's own `bounds` and `any_unknown` (derived from its extent and these).
#[derive(Clone, Copy)]
pub(crate) struct AuthChildren<'a> {
    pub root: &'a Digest,
    pub bounds: Option<(u32, u32)>,
    pub any_unknown: bool,
}

/// Authentication hash `a(n)` of a node.
pub(crate) fn auth_node_hash(
    shallow: &Digest,
    flags: NodeFlags,
    extent: Option<RelExtent>,
    expr_info: Option<ExprHoleInfo>,
    child_count: u32,
    children: AuthChildren<'_>,
) -> Digest {
    let mut e = Encoder::new();
    e.digest(shallow).u8(flags.0);
    match extent {
        Some(ext) => {
            e.bool(true)
                .uv(u64::from(ext.offset))
                .uv(u64::from(ext.len))
                .bool(ext.macro_expanded)
                .bool(ext.scanned);
        }
        None => {
            e.bool(false);
        }
    }
    match expr_info {
        Some(info) => {
            e.bool(true).digest(&info.ty).u8(info.value_category as u8);
        }
        None => {
            e.bool(false);
        }
    }
    e.uv(u64::from(child_count));
    encode_bounds(&mut e, children.bounds);
    e.bool(children.any_unknown).digest(children.root);
    tagged_digest(TAG_AUTH_NODE, e.as_bytes())
}

/// Content key of a spine: `H("slip.spine.key.v1", t_root, a_root, places)`.
pub fn spine_key(t_root: Digest, a_root: Digest, places: &[ByteRange]) -> Digest {
    let mut sorted = places.to_vec();
    sorted.sort();
    sorted.dedup();
    let mut e = Encoder::new();
    e.digest(&t_root).digest(&a_root).count(sorted.len());
    for p in &sorted {
        e.uv(u64::from(p.offset)).uv(u64::from(p.len));
    }
    tagged_digest(TAG_SPINE_KEY, e.as_bytes())
}

fn encode_bounds(e: &mut Encoder, bounds: Option<(u32, u32)>) {
    match bounds {
        Some((lo, hi)) => {
            e.bool(true).uv(u64::from(lo)).uv(u64::from(hi));
        }
        None => {
            e.bool(false);
        }
    }
}

/// Union of two optional byte intervals `[lo, hi)`.
pub(crate) fn union_bounds(a: Option<(u32, u32)>, b: Option<(u32, u32)>) -> Option<(u32, u32)> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some((a_lo, a_hi)), Some((b_lo, b_hi))) => Some((a_lo.min(b_lo), a_hi.max(b_hi))),
    }
}

/// Computes `t_digest`, `a_digest`, `bounds`, and `any_unknown` of a `TreeNode`
/// whose children already have their digests and bounds filled in.
pub(crate) fn finalize_tree_node(
    shallow: Digest,
    flags: NodeFlags,
    extent: Option<RelExtent>,
    expr_info: Option<ExprHoleInfo>,
    children: Vec<TreeNode>,
) -> TreeNode {
    let child_count = u32::try_from(children.len()).unwrap_or(u32::MAX);
    let (t_digest, auth_children_root, children_bounds, children_unknown) = if children.is_empty() {
        let t = if flags.is_list() {
            list_t_hash(&shallow, &Sl2::IDENTITY)
        } else {
            node_t_hash(&shallow, &empty_t_root())
        };
        (t, empty_a_root(), None, false)
    } else if flags.transparent_paren() && children.len() == 1 {
        let c = &children[0];
        let a_leaf =
            auth_leaf_hash(&MerkleT::Hash(c.t_digest), &c.a_digest, c.bounds, c.any_unknown);
        (c.t_digest, a_leaf, c.bounds, c.any_unknown)
    } else {
        let summary = merkle_summary(&children, flags.is_list());
        let t = match summary.t {
            MerkleT::Hash(h) => node_t_hash(&shallow, &h),
            MerkleT::Sl2(m) => list_t_hash(&shallow, &m),
        };
        (t, summary.a, summary.bounds, summary.any_unknown)
    };

    let own_bounds = extent.map(RelExtent::bounds);
    let bounds = union_bounds(own_bounds, children_bounds);
    let any_unknown = children_unknown || (flags.written() && extent.is_none());
    let a_digest = auth_node_hash(
        &shallow,
        flags,
        extent,
        expr_info,
        child_count,
        AuthChildren {
            root: &auth_children_root,
            bounds: children_bounds,
            any_unknown: children_unknown,
        },
    );

    TreeNode {
        shallow,
        flags,
        extent,
        expr_info,
        children,
        t_digest,
        a_digest,
        bounds,
        any_unknown,
    }
}

/// Summary of a balanced binary Merkle tree over a slice of `TreeNode`s.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MerkleSummary {
    pub t: MerkleT,
    pub a: Digest,
    pub bounds: Option<(u32, u32)>,
    pub any_unknown: bool,
}

/// Computes the balanced binary Merkle summary of `slice` (non-empty), splitting
/// at `mid = len / 2`.
pub(crate) fn merkle_summary(slice: &[TreeNode], is_list: bool) -> MerkleSummary {
    debug_assert!(!slice.is_empty());
    if slice.len() == 1 {
        return merkle_leaf_summary(&slice[0], is_list);
    }
    let mid = slice.len() / 2;
    let left = merkle_summary(&slice[..mid], is_list);
    let right = merkle_summary(&slice[mid..], is_list);
    merkle_merge_summary(&left, mid, &right, slice.len() - mid)
}

/// The summary of the one-child Merkle leaf over `c`.
pub(crate) fn merkle_leaf_summary(c: &TreeNode, is_list: bool) -> MerkleSummary {
    super::tick();
    let t = if is_list {
        MerkleT::Sl2(Sl2::from_digest(&c.t_digest))
    } else {
        MerkleT::Hash(c.t_digest)
    };
    let a = auth_leaf_hash(&t, &c.a_digest, c.bounds, c.any_unknown);
    MerkleSummary { t, a, bounds: c.bounds, any_unknown: c.any_unknown }
}

/// The summary of a Merkle branch over halves `left` (`left_count` leaves)
/// and `right` (`right_count` leaves).
pub(crate) fn merkle_merge_summary(
    left: &MerkleSummary,
    left_count: usize,
    right: &MerkleSummary,
    right_count: usize,
) -> MerkleSummary {
    super::tick();
    let t = match (left.t, right.t) {
        (MerkleT::Hash(lh), MerkleT::Hash(rh)) => MerkleT::Hash(merkle_t_hash(&lh, &rh)),
        (MerkleT::Sl2(lm), MerkleT::Sl2(rm)) => MerkleT::Sl2(lm.mul(&rm)),
        _ => unreachable!("is_list is uniform across Merkle tree"),
    };
    let a = auth_merkle_hash(
        AuthBranchHalf {
            t: &left.t,
            a: &left.a,
            bounds: left.bounds,
            any_unknown: left.any_unknown,
            count: u32::try_from(left_count).unwrap_or(u32::MAX),
        },
        AuthBranchHalf {
            t: &right.t,
            a: &right.a,
            bounds: right.bounds,
            any_unknown: right.any_unknown,
            count: u32::try_from(right_count).unwrap_or(u32::MAX),
        },
    );
    MerkleSummary {
        t,
        a,
        bounds: union_bounds(left.bounds, right.bounds),
        any_unknown: left.any_unknown || right.any_unknown,
    }
}

/// Recomputes and validates a `TreeNode` iteratively (used by `check` on
/// `FullTree` so a chain of 5,000+ `+` never recurses deeply on the Rust call
/// stack, and every in-memory cache field is checked against its recomputed
/// value).
pub(crate) fn recompute_tree_node(root: &TreeNode) -> Result<CheckedSummary, TreeError> {
    struct Frame<'a> {
        node: &'a TreeNode,
        next_child: usize,
        child_results: Vec<NodeSummary>,
    }

    let mut stack = vec![Frame {
        node: root,
        next_child: 0,
        child_results: Vec::with_capacity(root.children.len()),
    }];
    let mut caches_valid = true;
    let mut any_indeterminate = false;

    while let Some(top) = stack.last_mut() {
        if top.next_child < top.node.children.len() {
            let child = &top.node.children[top.next_child];
            top.next_child += 1;
            stack.push(Frame {
                node: child,
                next_child: 0,
                child_results: Vec::with_capacity(child.children.len()),
            });
            continue;
        }
        let frame = stack.pop().expect("stack non-empty");
        let n = frame.node;
        // Every bit of the flags byte is known from version 2
        // (`NodeFlags::KNOWN_MASK`); there is no unknown bit to refuse.
        if n.flags.is_expr() != n.expr_info.is_some() {
            return Err(TreeError::Malformed("expr_info presence disagrees with IS_EXPR"));
        }
        if n.flags.indeterminate() {
            any_indeterminate = true;
        }
        let child_count = u32::try_from(frame.child_results.len()).unwrap_or(u32::MAX);
        let (t_digest, auth_children_root, children_bounds, children_unknown) =
            if frame.child_results.is_empty() {
                let t = if n.flags.is_list() {
                    list_t_hash(&n.shallow, &Sl2::IDENTITY)
                } else {
                    node_t_hash(&n.shallow, &empty_t_root())
                };
                (t, empty_a_root(), None, false)
            } else if n.flags.transparent_paren() && frame.child_results.len() == 1 {
                let (ct, ca, cb, cu) = frame.child_results[0];
                (ct, auth_leaf_hash(&MerkleT::Hash(ct), &ca, cb, cu), cb, cu)
            } else {
                let s = merkle_summary_from_parts(&frame.child_results, n.flags.is_list());
                let t = match s.t {
                    MerkleT::Hash(h) => node_t_hash(&n.shallow, &h),
                    MerkleT::Sl2(m) => list_t_hash(&n.shallow, &m),
                };
                (t, s.a, s.bounds, s.any_unknown)
            };
        let bounds = union_bounds(n.extent.map(RelExtent::bounds), children_bounds);
        let any_unknown = children_unknown || (n.flags.written() && n.extent.is_none());
        let a_digest = auth_node_hash(
            &n.shallow,
            n.flags,
            n.extent,
            n.expr_info,
            child_count,
            AuthChildren {
                root: &auth_children_root,
                bounds: children_bounds,
                any_unknown: children_unknown,
            },
        );
        if n.t_digest != t_digest
            || n.a_digest != a_digest
            || n.bounds != bounds
            || n.any_unknown != any_unknown
        {
            caches_valid = false;
        }
        let res = (t_digest, a_digest, bounds, any_unknown);
        if let Some(parent) = stack.last_mut() {
            parent.child_results.push(res);
        } else {
            return Ok(CheckedSummary { t_digest, a_digest, any_indeterminate, caches_valid });
        }
    }
    unreachable!("root always produces a result")
}

fn merkle_summary_from_parts(slice: &[NodeSummary], is_list: bool) -> MerkleSummary {
    if slice.len() == 1 {
        let (ct, ca, cb, cu) = slice[0];
        let t = if is_list { MerkleT::Sl2(Sl2::from_digest(&ct)) } else { MerkleT::Hash(ct) };
        return MerkleSummary {
            t,
            a: auth_leaf_hash(&t, &ca, cb, cu),
            bounds: cb,
            any_unknown: cu,
        };
    }
    let mid = slice.len() / 2;
    let left = merkle_summary_from_parts(&slice[..mid], is_list);
    let right = merkle_summary_from_parts(&slice[mid..], is_list);
    let t = match (left.t, right.t) {
        (MerkleT::Hash(lh), MerkleT::Hash(rh)) => MerkleT::Hash(merkle_t_hash(&lh, &rh)),
        (MerkleT::Sl2(lm), MerkleT::Sl2(rm)) => MerkleT::Sl2(lm.mul(&rm)),
        _ => unreachable!(),
    };
    let a = auth_merkle_hash(
        AuthBranchHalf {
            t: &left.t,
            a: &left.a,
            bounds: left.bounds,
            any_unknown: left.any_unknown,
            count: mid as u32,
        },
        AuthBranchHalf {
            t: &right.t,
            a: &right.a,
            bounds: right.bounds,
            any_unknown: right.any_unknown,
            count: (slice.len() - mid) as u32,
        },
    );
    MerkleSummary {
        t,
        a,
        bounds: union_bounds(left.bounds, right.bounds),
        any_unknown: left.any_unknown || right.any_unknown,
    }
}

/// Recomputes `(t_digest, a_digest, bounds, any_unknown)` on a `SpineNode`
/// iteratively (safe on deep chains). Validates structural invariants
/// (child count matches Merkle leaf count, `MerkleT` matches `is_list`).
pub(crate) fn recompute_spine_node(root: &SpineNode) -> Result<NodeSummary, TreeError> {
    let (summary, _) = recompute_spine_node_checked(root)?;
    Ok(summary)
}

/// Same as [`recompute_spine_node`], also reporting whether any expanded node
/// carried [`NodeFlags::INDETERMINATE`].
#[allow(clippy::too_many_lines, reason = "iterative stack machine over SpineNode/SpineMerkle")]
pub(crate) fn recompute_spine_node_checked(
    root: &SpineNode,
) -> Result<(NodeSummary, bool), TreeError> {
    enum Task<'a> {
        EnterNode(&'a SpineNode),
        FinishNode(&'a SpineNode),
        EnterMerkle(&'a SpineMerkle, bool),
        FinishBranch(bool),
        FinishLeaf(bool),
    }

    #[derive(Clone, Copy)]
    enum Val {
        Node(Digest, Digest, Option<(u32, u32)>, bool),
        Merkle(u32, MerkleT, Digest, Option<(u32, u32)>, bool),
    }

    let mut tasks = vec![Task::EnterNode(root)];
    let mut vals: Vec<Val> = Vec::new();
    let mut any_indeterminate = false;

    while let Some(task) = tasks.pop() {
        match task {
            Task::EnterNode(n) => {
                // Every flag bit is known (`NodeFlags::KNOWN_MASK`).
                if n.flags.is_expr() != n.expr_info.is_some() {
                    return Err(TreeError::Malformed("expr_info presence disagrees with IS_EXPR"));
                }
                if n.flags.indeterminate() {
                    any_indeterminate = true;
                }
                tasks.push(Task::FinishNode(n));
                if let Some(m) = n.children.as_deref() {
                    if n.child_count == 0 {
                        return Err(TreeError::Malformed("non-empty merkle for zero children"));
                    }
                    tasks.push(Task::EnterMerkle(m, n.flags.is_list()));
                } else if n.child_count != 0 {
                    return Err(TreeError::Malformed("missing merkle for non-zero children"));
                }
            }
            Task::FinishNode(n) => {
                let (t_digest, auth_children_root, children_bounds, children_unknown) = if n
                    .child_count
                    == 0
                {
                    let t = if n.flags.is_list() {
                        list_t_hash(&n.shallow, &Sl2::IDENTITY)
                    } else {
                        node_t_hash(&n.shallow, &empty_t_root())
                    };
                    (t, empty_a_root(), None, false)
                } else {
                    let Some(Val::Merkle(count, mt, ma, mb, mu)) = vals.pop() else {
                        return Err(TreeError::Malformed("merkle stack underflow"));
                    };
                    if count != n.child_count {
                        return Err(TreeError::Malformed("merkle count disagrees with node"));
                    }
                    let t = if n.flags.transparent_paren() && n.child_count == 1 {
                        match mt {
                            MerkleT::Hash(h) => h,
                            MerkleT::Sl2(_) => {
                                return Err(TreeError::Malformed(
                                    "transparent paren cannot be a list",
                                ));
                            }
                        }
                    } else {
                        match mt {
                            MerkleT::Hash(h) if !n.flags.is_list() => node_t_hash(&n.shallow, &h),
                            MerkleT::Sl2(m) if n.flags.is_list() => list_t_hash(&n.shallow, &m),
                            _ => {
                                return Err(TreeError::Malformed(
                                    "merkle variant disagrees with IS_LIST",
                                ));
                            }
                        }
                    };
                    (t, ma, mb, mu)
                };
                let bounds = union_bounds(n.extent.map(RelExtent::bounds), children_bounds);
                let any_unknown = children_unknown || (n.flags.written() && n.extent.is_none());
                let a_digest = auth_node_hash(
                    &n.shallow,
                    n.flags,
                    n.extent,
                    n.expr_info,
                    n.child_count,
                    AuthChildren {
                        root: &auth_children_root,
                        bounds: children_bounds,
                        any_unknown: children_unknown,
                    },
                );
                vals.push(Val::Node(t_digest, a_digest, bounds, any_unknown));
            }
            Task::EnterMerkle(m, is_list) => match m {
                SpineMerkle::Pruned { count, t, a, bounds, any_unknown } => {
                    if *count == 0 {
                        return Err(TreeError::Malformed("pruned merkle count is zero"));
                    }
                    match t {
                        MerkleT::Hash(_) if !is_list => {}
                        MerkleT::Sl2(mat) if is_list => {
                            if !mat.is_valid() {
                                return Err(TreeError::Malformed("invalid SL_2 matrix in spine"));
                            }
                        }
                        _ => {
                            return Err(TreeError::Malformed(
                                "pruned merkle variant disagrees with IS_LIST",
                            ));
                        }
                    }
                    vals.push(Val::Merkle(*count, *t, *a, *bounds, *any_unknown));
                }
                SpineMerkle::Branch { left, right } => {
                    tasks.push(Task::FinishBranch(is_list));
                    tasks.push(Task::EnterMerkle(right, is_list));
                    tasks.push(Task::EnterMerkle(left, is_list));
                }
                SpineMerkle::Leaf(child) => {
                    tasks.push(Task::FinishLeaf(is_list));
                    tasks.push(Task::EnterNode(child));
                }
            },
            Task::FinishLeaf(is_list) => {
                let Some(Val::Node(ct, ca, cb, cu)) = vals.pop() else {
                    return Err(TreeError::Malformed("leaf stack underflow"));
                };
                let mt =
                    if is_list { MerkleT::Sl2(Sl2::from_digest(&ct)) } else { MerkleT::Hash(ct) };
                vals.push(Val::Merkle(1, mt, auth_leaf_hash(&mt, &ca, cb, cu), cb, cu));
            }
            Task::FinishBranch(is_list) => {
                let Some(Val::Merkle(rc, rt, ra, rb, ru)) = vals.pop() else {
                    return Err(TreeError::Malformed("branch right stack underflow"));
                };
                let Some(Val::Merkle(lc, lt, la, lb, lu)) = vals.pop() else {
                    return Err(TreeError::Malformed("branch left stack underflow"));
                };
                let total =
                    lc.checked_add(rc).ok_or(TreeError::Malformed("merkle leaf count overflow"))?;
                if lc != total / 2 {
                    return Err(TreeError::Malformed("non-canonical balanced merkle split"));
                }
                let mt = match (lt, rt) {
                    (MerkleT::Hash(lh), MerkleT::Hash(rh)) if !is_list => {
                        MerkleT::Hash(merkle_t_hash(&lh, &rh))
                    }
                    (MerkleT::Sl2(lm), MerkleT::Sl2(rm)) if is_list => MerkleT::Sl2(lm.mul(&rm)),
                    _ => return Err(TreeError::Malformed("branch variant mismatch")),
                };
                let a = auth_merkle_hash(
                    AuthBranchHalf { t: &lt, a: &la, bounds: lb, any_unknown: lu, count: lc },
                    AuthBranchHalf { t: &rt, a: &ra, bounds: rb, any_unknown: ru, count: rc },
                );
                vals.push(Val::Merkle(total, mt, a, union_bounds(lb, rb), lu || ru));
            }
        }
    }

    match vals.pop() {
        Some(Val::Node(t, a, b, u)) if vals.is_empty() => Ok(((t, a, b, u), any_indeterminate)),
        _ => Err(TreeError::Malformed("unexpected root stack state")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_merkle_commits_t_bounds_unknown_and_counts() {
        let t1 = MerkleT::Sl2(Sl2::from_digest(&Digest([1; 32])));
        let t2 = MerkleT::Sl2(Sl2::from_digest(&Digest([2; 32])));
        let t3 = MerkleT::Sl2(Sl2::from_digest(&Digest([3; 32])));
        let a1 = Digest([10; 32]);
        let a2 = Digest([20; 32]);

        let base = auth_merkle_hash(
            AuthBranchHalf { t: &t1, a: &a1, bounds: Some((0, 10)), any_unknown: false, count: 2 },
            AuthBranchHalf { t: &t2, a: &a2, bounds: Some((10, 20)), any_unknown: false, count: 2 },
        );
        // WA1: changing `t` changes `a_merkle` and `a_leaf`.
        assert_ne!(
            base,
            auth_merkle_hash(
                AuthBranchHalf {
                    t: &t3,
                    a: &a1,
                    bounds: Some((0, 10)),
                    any_unknown: false,
                    count: 2,
                },
                AuthBranchHalf {
                    t: &t2,
                    a: &a2,
                    bounds: Some((10, 20)),
                    any_unknown: false,
                    count: 2,
                },
            )
        );
        assert_ne!(
            auth_leaf_hash(&t1, &a1, Some((0, 10)), false),
            auth_leaf_hash(&t3, &a1, Some((0, 10)), false),
        );
        // R1: changing `bounds` changes `a_merkle`.
        assert_ne!(
            base,
            auth_merkle_hash(
                AuthBranchHalf {
                    t: &t1,
                    a: &a1,
                    bounds: Some((0, 11)),
                    any_unknown: false,
                    count: 2,
                },
                AuthBranchHalf {
                    t: &t2,
                    a: &a2,
                    bounds: Some((10, 20)),
                    any_unknown: false,
                    count: 2,
                },
            )
        );
        // R2: changing `count` changes `a_merkle`.
        assert_ne!(
            base,
            auth_merkle_hash(
                AuthBranchHalf {
                    t: &t1,
                    a: &a1,
                    bounds: Some((0, 10)),
                    any_unknown: false,
                    count: 3,
                },
                AuthBranchHalf {
                    t: &t2,
                    a: &a2,
                    bounds: Some((10, 20)),
                    any_unknown: false,
                    count: 2,
                },
            )
        );
        // R3: changing `any_unknown` changes `a_merkle`.
        assert_ne!(
            base,
            auth_merkle_hash(
                AuthBranchHalf {
                    t: &t1,
                    a: &a1,
                    bounds: Some((0, 10)),
                    any_unknown: true,
                    count: 2,
                },
                AuthBranchHalf {
                    t: &t2,
                    a: &a2,
                    bounds: Some((10, 20)),
                    any_unknown: false,
                    count: 2,
                },
            )
        );
    }
}
