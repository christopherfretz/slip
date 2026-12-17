//! Linkage evidence for one side of a namespace migration (WP-453).
use std::collections::{BTreeMap, BTreeSet};

use crate::Digest;

/// Key of one ABI symbol group: `(entity_key, member_key, variant)`.
/// `member_key` is `None` for the entity's own direct symbols and `Some(...)`
/// for nested declarations and distinct auxiliary members (Kiln WP-5388).
pub type GroupKey = (Digest, Option<Digest>, String);

/// The digest of a projected Kiln key, optional move-normalized member key, and
/// Kiln's ABI entry-point variant.
pub type Groups = BTreeMap<GroupKey, Group>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent Kiln linkage facts of one group")]
pub struct Group {
    /// Original-image Kiln key. The post-image is joined by the projected key.
    pub original: Option<Digest>,
    pub names: BTreeSet<String>,
    /// A symbol may require a definition in a different object.
    pub provided: BTreeSet<String>,
    /// External ABI identities referenced inside the emitted object data of
    /// this symbol (e.g. base-class `TypeInfo` symbols referenced by a derived
    /// class's `TypeInfo`/`VTable`). A change here requires this symbol's own
    /// provider to be rebuilt in the closed world even if its own name stayed.
    pub content_deps: BTreeSet<String>,
    pub emission: Emission,
    pub c_linkage: bool,
    /// Post-image unit identity explicitly listed in DECL.created.
    pub created: bool,
    /// Every entry point in the group is an `OnUse` symbol whose declaration
    /// is not ODR-used in this translation unit (e.g. speculative overload
    /// candidate instantiation); produces no object symbol or relocation.
    pub unused_on_use: bool,
    /// Every entry point in the group belongs to an owned function or
    /// variable that this translation unit neither defines nor ODR-uses: no
    /// visible definition, no provider, Kiln emission `NoDefinition`, and no
    /// `USED` flag on the declaration. Nothing in this object refers to it.
    pub unreferenced_declaration: bool,
    /// Fold subjects from the pre-image dependency index.
    pub subjects: BTreeSet<Digest>,
}

/// Independent properties accumulated over all entry points of a variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Emission {
    /// A local definition exists, but its source is outside the rebuilt world.
    pub outside: bool,
    /// A spelling is known but Kiln could not prove its provider.
    pub uncertain: bool,
    /// At least one entry point is emitted only when used in this command.
    pub conditional: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub groups: Groups,
    /// Disjoint rows with known spellings but no projected comparison key.
    /// Pair on the parsed Kiln key, which is invariant for these movers.
    pub independent: BTreeMap<Digest, Vec<String>>,
    pub movers: BTreeSet<Digest>,
}
