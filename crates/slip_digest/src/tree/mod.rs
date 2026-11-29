//! Tree digest, authentication tree, holed digest, hole location, and spine
//! (`spec/digest.md`, `docs/design/08-transform-api-v1.md` §9.2, WP-185).
//!
//! All functions are computed on demand for entities explicitly requested; no
//! existing entity digest stream or `scheme` is modified.

mod build;
mod extents;
mod locate;
mod merkle;
mod sl2;
mod spine;
mod wire;

pub use build::TreeContext;
pub use locate::{locate_in_spine, locate_in_tree};
pub use merkle::{
    ByteRange, CopySource, EntityTree, ExprHoleInfo, Hole, MerkleT, NodeFlags, NodePath, RelExtent,
    Spine, SpineBody, SpineMerkle, SpineNode, TreeError, TreeNode, ValueCategoryTag,
    expr_hole_digest, hole_digest, spine_key,
};
pub use sl2::Sl2;
pub use spine::{
    check, copy_source_from_spine, copy_source_from_tree, holed, holed_at_places, holed_from_spine,
    spine,
};
pub use wire::{MAX_DECODE_DEPTH, SPINE_WIRE_VERSION};
