//! Tree digest, authentication tree, holed digest, hole location, and spine
//! (`spec/digest.md`, `docs/design/08-transform-api-v1.md` §9.2, WP-185).
//!
//! All functions are computed on demand for entities explicitly requested; no
//! existing entity digest stream or `scheme` is modified.

mod build;
mod extents;
mod locate;
mod merkle;
mod site;
mod sl2;
mod spine;
mod verdict;
mod wire;

pub use build::TreeContext;
pub use locate::{locate_in_spine, locate_in_tree};
pub use merkle::{
    ByteRange, CopySource, EntityTree, ExprHoleInfo, Hole, MerkleT, NodeFlags, NodePath, RelExtent,
    Spine, SpineBody, SpineMerkle, SpineNode, TreeError, TreeIdent, TreeKind, TreeNode,
    ValueCategoryTag, auth_root, expr_hole_digest, hole_digest, spine_key,
};
pub use site::{
    DeclaredSite, NoSide, PlaceRefusal, PostToPre, SiteSide, site_place, site_sides, site_verdict,
};
pub use sl2::Sl2;
pub use spine::{
    check, copy_source_from_spine, copy_source_from_tree, holed, holed_at_places, holed_from_spine,
    spine,
};
pub use verdict::{
    FlatSide, FlatUnits, Image, Mispair, Refusal, Side, Verdict, edit_verdict, image_id,
};
pub use wire::{MAX_DECODE_DEPTH, MAX_DECODE_ITEMS, SPINE_WIRE_VERSION};

#[cfg(test)]
mod tests;

#[cfg(test)]
thread_local! {
    static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts one unit of summary work (a Merkle summary computed, or one entry
/// visited while summarising a spine) for the linear-work tests (SF-B, fix
/// round 2). Does nothing outside unit tests.
#[inline]
pub(crate) fn tick() {
    #[cfg(test)]
    WORK.with(|w| w.set(w.get() + 1));
}

/// The work counted on this thread since the last call.
#[cfg(test)]
pub(crate) fn take_work() -> usize {
    WORK.with(|w| w.replace(0))
}
