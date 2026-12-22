//! The alignment verdict of one entity that holds a site (`08` §9.2 rule 3,
//! `spec/digest.md` §15.6; WP-185 fix rounds 5 and 6).
//!
//! The holed tree digest is half of the obligation. The tree hashes a
//! written type by its canonical form, so what a name inside an unevaluated
//! operand of a written type resolves to (`decltype(make(1))`,
//! `W<sizeof(make(1))>`) is in no node: it is in the flat walk's operand
//! unit (`spec/digest.md` §2.4), a derived unit keyed under the entity. The
//! same holds for every other derived unit under the entity's unit (its
//! resolved units, its `definition` among them, and their operand units),
//! and for every refusal the flat walk makes of the unit itself or of its
//! parts that the tree has no twin for (the operand ledger's
//! `operands/limit`, `UNWALKED_LOCAL`, `UNKEPT`; a collision; the reach
//! net). So the rule is: **an edited entity's flat derived units are equal
//! and determinate, its own flat unit is determinate, its holed digests
//! are equal, and its definition is aligned too**: by its definition tree
//! where that holds a site, else flat (the definition unit's own digests
//! and its derived units are equal; fix round 6, N-F5).
//!
//! [`edit_verdict`] is the one entry point that decides it, and it cannot
//! be called without the flat side, nor with the flat side of another unit
//! or image (fix round 6, SF-F1): a [`FlatSide`] is made only by
//! [`FlatUnits`] from a walk of an image, and records the identity of the
//! tree it stands for ([`TreeIdent`]: the entity's key, entity or
//! definition) and the [`image_id`] of the image walked; the verdict
//! refuses, by a
//! named [`Mispair`], every side whose flat identity is not its image's,
//! a pre and post side of different units, and a pre and post side of the
//! same image (WP-185 closing commit, SF-G1: an edit always changes bytes
//! of its translation unit, so an honest pre and post image differ; the
//! spine path's image is the caller's word, so this is what stops the
//! post side standing in for the pre side). [`super::holed`],
//! [`super::holed_at_places`] and [`super::holed_from_spine`] compute the
//! tree's half only and are no verdict.

use std::collections::BTreeMap;

use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::hash::{Hasher, tagged_digest};
use slip_model::wire::Encoder;

use super::merkle::{ByteRange, EntityTree, Spine, TAG_IMAGE, TreeError, TreeIdent, TreeKind};
use crate::units::Written;
use crate::{Cause, Input, Options, Output};

/// The identity of the image `input` is (WP-185 fix round 6, SF-F1): a
/// digest of every buffer of its translation unit, in [`FileId`] order, by
/// its subject path and the bytes it was read from (a lazy buffer never read
/// by its path alone). [`super::TreeContext`] stamps it on every tree it
/// builds and [`FlatUnits::walk`] on every flat side, so the verdict can
/// refuse a flat side of another image. One pass over the TU's bytes.
///
/// [`FileId`]: slip_kiln::kiln::source::FileId
pub fn image_id(input: &Input<'_>) -> Digest {
    let mut e = Encoder::new();
    e.count(input.sm.file_count());
    for f in input.sm.file_ids() {
        e.bytes(&(input.subject_path)(f));
        match input.sm.original_bytes(f) {
            Some(bytes) => {
                let mut h = Hasher::new();
                h.update(&bytes);
                e.bool(true).digest(&h.finalize());
            }
            None => {
                e.bool(false);
            }
        }
    }
    tagged_digest(TAG_IMAGE, e.as_bytes())
}

/// One unit of the flat walk, as the verdict reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FlatUnit {
    key: Digest,
    digest: Digest,
    class: GroupClass,
    cause: Option<Cause>,
    /// The key of the unit this one is keyed under (a resolved,
    /// `default_argument` or operand unit); `None` for an entity's unit.
    owner: Option<Digest>,
    /// Whether this is a resolved `definition` unit (not its operand unit).
    definition: bool,
}

/// The flat walk's units of one image, indexed by key and by owner, made
/// once per translation unit and image ([`FlatUnits::walk`]); the
/// [`FlatSide`] of each tree the verdict compares is read from it.
#[derive(Clone, Debug)]
pub struct FlatUnits {
    /// Every unit, sorted by key (a collision gives a key two units).
    units: Vec<FlatUnit>,
    /// For each owner key, the indices into `units` of the units keyed
    /// under it.
    parts: BTreeMap<Digest, Vec<usize>>,
    /// The image walked ([`image_id`]); the zero digest for
    /// `FlatUnits::default()`, which has no unit, so every side of it
    /// refuses (`tree/no-flat-unit`).
    image: Digest,
}

/// What the flat walk says of the unit a tree stands for: the tree's
/// identity (the entity's key, entity or definition), the image walked, the
/// unit's own digests and causes (every unit of its key), and the derived
/// units keyed under it, at any depth (operand units, resolved units,
/// `default_argument` units, and theirs), as `(key, digest, cause)` sorted.
/// An entity's side holds its `definition` unit's side apart. Made only by
/// [`FlatUnits`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatSide {
    key: Digest,
    ident: TreeIdent,
    image: Digest,
    own: Vec<Digest>,
    own_cause: Option<Cause>,
    derived: Vec<(Digest, Digest, Option<Cause>)>,
    /// An entity's side: its resolved `definition` unit's side, if the walk
    /// made one. Always `None` on a definition's side.
    definition: Option<Box<FlatSide>>,
}

impl FlatSide {
    /// The key of the unit this side stands for (an entity's key, or its
    /// `definition` unit's).
    pub fn key(&self) -> Digest {
        self.key
    }

    /// The identity of the tree this side stands for; the verdict refuses
    /// a side whose image's identity is another.
    pub fn ident(&self) -> TreeIdent {
        self.ident
    }

    /// The image walked ([`image_id`]); the verdict refuses a side whose
    /// tree is of another image.
    pub fn image(&self) -> Digest {
        self.image
    }

    /// The first cause of the unit's own flat units, or of a derived unit
    /// under it, or (an entity's side) of its definition's side; `None` when
    /// every one is determinate.
    pub fn cause(&self) -> Option<Cause> {
        self.own_cause
            .or_else(|| self.derived.iter().find_map(|&(_, _, c)| c))
            .or_else(|| self.definition.as_ref().and_then(|d| d.cause()))
    }

    /// How many derived units are keyed under the unit (an entity's side:
    /// not counting its definition's).
    pub fn derived_len(&self) -> usize {
        self.derived.len()
    }

    /// An entity's side: its `definition` unit's side.
    pub fn definition(&self) -> Option<&FlatSide> {
        self.definition.as_deref()
    }

    /// The derived units as `(key, digest)`, the multiset the verdict
    /// compares.
    fn keyed(&self) -> Vec<(Digest, Digest)> {
        self.derived.iter().map(|&(k, d, _)| (k, d)).collect()
    }
}

impl Default for FlatUnits {
    fn default() -> FlatUnits {
        FlatUnits { units: Vec::new(), parts: BTreeMap::new(), image: Digest([0; 32]) }
    }
}

/// The cause of a tree's unit whose key the flat walk has no unit for.
const NO_FLAT_UNIT: Cause = Cause::Unaccounted("tree/no-flat-unit");

impl FlatUnits {
    /// Walks `input` once under `options` (the flat digest, [`crate::digest`])
    /// and indexes its units; returns the walk's [`Output`] too, which is
    /// the one `digest` gives for the same arguments.
    pub fn walk(input: &Input<'_>, options: &Options<'_>) -> (FlatUnits, Output) {
        let image = image_id(input);
        crate::walk::run_with(input, options, |_, written, output| {
            (FlatUnits::from_written(written, image), output)
        })
    }

    pub(super) fn from_written(written: &[Written], image: Digest) -> FlatUnits {
        let mut units: Vec<FlatUnit> = written
            .iter()
            .map(|u| FlatUnit {
                key: u.key,
                digest: u.digest,
                class: u.class,
                cause: u.cause(),
                owner: u.owner(),
                definition: u.operands.is_none()
                    && u.resolved()
                        .is_some_and(|r| matches!(r.property, crate::demand::Property::Definition)),
            })
            .collect();
        units.sort_by_key(|a| (a.key, a.digest));
        let mut parts: BTreeMap<Digest, Vec<usize>> = BTreeMap::new();
        for (i, u) in units.iter().enumerate() {
            if let Some(o) = u.owner {
                parts.entry(o).or_default().push(i);
            }
        }
        FlatUnits { units, parts, image }
    }

    fn of_key(&self, key: Digest) -> &[FlatUnit] {
        let lo = self.units.partition_point(|u| u.key < key);
        let hi = self.units.partition_point(|u| u.key <= key);
        &self.units[lo..hi]
    }

    /// The flat side of the tree of the entity whose key is `key`
    /// ([`super::TreeContext::entity_key`]): its own units' digests and
    /// causes and every derived unit under it, at any depth, except the
    /// entity's resolved `definition` unit and the units under that, which
    /// are the side's [`FlatSide::definition`]: the verdict compares them by
    /// the definition tree where that holds a site, else flat (fix round 6,
    /// N-F5). Every derived unit is compared whole, so an edit inside a
    /// default argument, a `noexcept` operand or a constant's initialiser
    /// that changes the stream of that unit is not aligned (fail-closed).
    /// With no flat unit of `key`, the side is indeterminate
    /// (`tree/no-flat-unit`).
    pub fn entity(&self, key: Digest) -> FlatSide {
        let mut side = self.side(key, key, TreeKind::Entity);
        side.definition = self.definition(key).map(Box::new);
        side
    }

    /// The flat side of the definition tree of the entity whose key is
    /// `key` ([`super::TreeContext::definition_tree`]): the entity's
    /// resolved `definition` unit (keyed under the entity's key), and the
    /// derived units under that (its operand unit). `None` when the flat
    /// walk has no `definition` unit under `key` (the caller refuses: the
    /// tree stands for a unit the walk did not make). The verdict reads it
    /// through the entity's side ([`FlatSide::definition`]).
    pub fn definition(&self, key: Digest) -> Option<FlatSide> {
        let def = self
            .parts
            .get(&key)?
            .iter()
            .map(|&i| self.units[i])
            .find(|u| u.definition && u.owner == Some(key))?;
        Some(self.side(def.key, key, TreeKind::Definition))
    }

    /// The side of the unit of `key`, of the tree of kind `kind` of the
    /// entity `owner`; an entity's side leaves out the resolved `definition`
    /// unit keyed under it, and that unit's own derived units (the
    /// definition's side, [`FlatUnits::definition`]).
    fn side(&self, key: Digest, owner: Digest, kind: TreeKind) -> FlatSide {
        let own = self.of_key(key);
        let own_cause =
            if own.is_empty() { Some(NO_FLAT_UNIT) } else { own.iter().find_map(|u| u.cause) };
        let entity = kind == TreeKind::Entity;
        // Every unit keyed under `key`, at any depth (a part's operand unit
        // is keyed under the part). Owners are keys, so a key is expanded
        // once.
        let mut derived = Vec::new();
        let mut stack = vec![key];
        let mut seen = std::collections::BTreeSet::from([key]);
        while let Some(k) = stack.pop() {
            for &i in self.parts.get(&k).map_or(&[][..], Vec::as_slice) {
                let u = self.units[i];
                if entity && k == key && u.definition {
                    continue;
                }
                derived.push((u.key, u.digest, u.cause));
                if seen.insert(u.key) {
                    stack.push(u.key);
                }
            }
        }
        derived.sort();
        FlatSide {
            key,
            ident: TreeIdent { owner: Some(owner), kind },
            image: self.image,
            own: own.iter().map(|u| u.digest).collect(),
            own_cause,
            derived,
            definition: None,
        }
    }

    /// The first cause of any unit of `key` (no unit: `None`). For the
    /// determinacy tests: a tree whose unit's cause is `Some` must be
    /// indeterminate.
    pub fn unit_cause(&self, key: Digest) -> Option<Cause> {
        self.of_key(key).iter().find_map(|u| u.cause)
    }

    /// Whether the flat walk has a unit of `key` of class `Derived`.
    pub fn is_derived(&self, key: Digest) -> bool {
        self.of_key(key).iter().any(|u| u.class == GroupClass::Derived)
    }
}

/// The image a side's holed digest is computed from: its tree, or (on the
/// pre-image) a stored spine and the entity roots it is checked against.
///
/// On the spine path the pre side's [`FlatSide`] must come from a flat walk
/// of the pre-image ([`FlatUnits::walk`]); map stores no flat side yet. A
/// spine is content-addressed (one spine serves every translation unit
/// that sees the entity), so it holds no image: the caller states the
/// pre-image's [`image_id`] as it passes the roots, from what it stored
/// with the spine's key, and nothing binds that statement to anything. A
/// caller that holds only the spine and the post-image *can* call the
/// verdict, with the post flat side and the post image stated on the
/// spine (WP-185 re-check g, SF-G1). What refuses that call is
/// [`Mispair::SameImage`]: the pre and post sides are of the same image.
/// A flat side of another image than the one stated is refused
/// ([`Mispair::Image`]). The spine's owner and kind are authenticated by
/// `a_root`.
#[derive(Clone, Copy, Debug)]
pub enum Image<'a> {
    Tree(&'a EntityTree),
    Spine { spine: &'a Spine, t_root: Digest, a_root: Digest, image: Digest },
}

impl Image<'_> {
    /// The identity the image says it is of (a spine's is checked against
    /// `a_root` when its holed digest is computed), and its image.
    fn ident(&self) -> (TreeIdent, Digest) {
        match *self {
            Image::Tree(t) => (t.ident, t.image),
            Image::Spine { spine, image, .. } => (spine.ident, image),
        }
    }
}

/// One side of the alignment obligation for one entity.
#[derive(Clone, Copy, Debug)]
pub struct Side<'a> {
    /// The entity's tree (a definition side's: its definition tree).
    pub image: Image<'a>,
    /// The side's sites, relative to the entity (pre-image places on the
    /// pre side, post-image places on the post side). Empty: the tree holds
    /// no site and is compared whole.
    pub places: &'a [ByteRange],
    /// What the flat walk of the same image says of the tree's unit
    /// ([`FlatUnits::entity`]; a definition side's: [`FlatSide::definition`]
    /// of the entity's).
    pub flat: &'a FlatSide,
    /// An entity's side: its definition tree's side, when that tree holds a
    /// site (both sides give one or neither). `None`: the definition unit
    /// is compared flat. Always `None` on a definition side.
    pub definition: Option<&'a Side<'a>>,
}

/// How a verdict's inputs were paired wrongly (WP-185 fix round 6, SF-F1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mispair {
    /// The pre and post flat sides stand for different units.
    Keys,
    /// A side's flat side is of another kind of tree than its image (an
    /// entity's flat side with a definition tree, or the reverse), or an
    /// entity's side is a definition's.
    Kind,
    /// A side's flat side is of another entity than its image's tree.
    Owner,
    /// A side's flat side is of another image than its tree ([`image_id`]):
    /// the post flat side on the pre side, or the reverse.
    Image,
    /// The pre and post sides are of the same image (WP-185 closing commit,
    /// SF-G1): the post side given as both, or a spine whose stated image
    /// is the post-image's with the post flat side. An edit changes bytes
    /// of its own translation unit, so an honest call never has one image
    /// on both sides.
    SameImage,
    /// One side gives a definition side and the other does not, or a
    /// definition side's flat side is not its entity's
    /// [`FlatSide::definition`].
    Definition,
}

/// Why a side could not be compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The tree or the spine refused: locate, check or an indeterminate tree.
    Tree(TreeError),
    /// The tree's own flat unit, or a derived unit under it, is
    /// indeterminate, with this cause.
    Flat(Cause),
    /// The inputs were paired wrongly.
    Mispaired(Mispair),
}

/// The verdict of `08` §9.2 rule 3 for one entity that holds a site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The holed digests are equal, the derived units under the unit are
    /// equal, the definition is aligned, and both sides' flat units are
    /// determinate.
    Aligned,
    /// The holed digests differ: something outside the sites changed.
    HoledDiffers,
    /// The holed digests are equal but a derived unit under the entity
    /// differs or is on one side only (a name in an unevaluated operand of
    /// a written type now resolves to another entity), or the definition,
    /// compared flat, differs.
    DerivedDiffers,
    /// A side cannot be compared; never aligned.
    Refused(Refusal),
}

/// The holed digest of one side's image at its places.
fn holed_side(side: &Side<'_>) -> Result<Digest, TreeError> {
    match side.image {
        Image::Tree(t) => super::holed_at_places(t, side.places),
        Image::Spine { spine, t_root, a_root, .. } => {
            super::holed_from_spine(spine, t_root, a_root, side.places)
        }
    }
}

/// Whether `side`'s flat side is of its image's tree, of kind `kind`.
fn paired(side: &Side<'_>, kind: TreeKind) -> Result<(), Mispair> {
    let (flat, (tree, image)) = (side.flat.ident, side.image.ident());
    if flat.kind != kind || tree.kind != kind {
        return Err(Mispair::Kind);
    }
    if flat.owner != tree.owner {
        return Err(Mispair::Owner);
    }
    if side.flat.image != image {
        return Err(Mispair::Image);
    }
    Ok(())
}

/// The pairing checks of both sides of one tree, and of their definition
/// sides.
fn pairing(pre: &Side<'_>, post: &Side<'_>) -> Result<(), Mispair> {
    if pre.flat.key != post.flat.key {
        return Err(Mispair::Keys);
    }
    paired(pre, TreeKind::Entity)?;
    paired(post, TreeKind::Entity)?;
    // Each side's flat image is its image's (`paired`), and a definition
    // side's flat side is its entity's (below), so one test covers both.
    if pre.flat.image == post.flat.image {
        return Err(Mispair::SameImage);
    }
    match (pre.definition, post.definition) {
        (None, None) => Ok(()),
        (Some(dp), Some(dq)) => {
            for (d, e) in [(dp, pre), (dq, post)] {
                if d.definition.is_some() || e.flat.definition.as_deref() != Some(d.flat) {
                    return Err(Mispair::Definition);
                }
                paired(d, TreeKind::Definition)?;
            }
            Ok(())
        }
        _ => Err(Mispair::Definition),
    }
}

/// The holed and derived half of one tree's verdict (both sides paired and
/// determinate).
fn tree_half(pre: &Side<'_>, post: &Side<'_>) -> Result<Option<Verdict>, Refusal> {
    let (a, b) = match (holed_side(pre), holed_side(post)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return Err(Refusal::Tree(e)),
    };
    if a != b {
        return Ok(Some(Verdict::HoledDiffers));
    }
    if pre.flat.keyed() != post.flat.keyed() {
        return Ok(Some(Verdict::DerivedDiffers));
    }
    Ok(None)
}

/// The alignment verdict of `08` §9.2 rule 3 for one entity that holds a
/// site (in its tree, its definition tree, or both):
/// - refused ([`Refusal::Mispaired`]) if the two sides' flat sides stand
///   for different units, or a side's flat side is not of its image's tree
///   (another kind, entity or image), or both sides are of one image, or
///   the definition sides are given on one side only or are not the
///   entity's;
/// - refused if either side's flat unit, a derived unit under it, or its
///   definition's, is indeterminate, or if a holed digest is refused;
/// - [`Verdict::HoledDiffers`] if the entity's holed digests differ;
/// - [`Verdict::DerivedDiffers`] if the derived units under the entity
///   differ (keys and digests, as multisets);
/// - then the definition: with definition sides, the same two steps on its
///   tree; without, its unit compared flat: [`Verdict::DerivedDiffers`] if
///   it is on one side only, or its own digests or its derived units
///   differ (fix round 6, N-F5);
/// - else [`Verdict::Aligned`].
pub fn edit_verdict(pre: &Side<'_>, post: &Side<'_>) -> Verdict {
    if let Err(m) = pairing(pre, post) {
        return Verdict::Refused(Refusal::Mispaired(m));
    }
    for side in [pre, post] {
        if let Some(c) = side.flat.cause() {
            return Verdict::Refused(Refusal::Flat(c));
        }
    }
    match tree_half(pre, post) {
        Err(r) => return Verdict::Refused(r),
        Ok(Some(v)) => return v,
        Ok(None) => {}
    }
    if let (Some(dp), Some(dq)) = (pre.definition, post.definition) {
        match tree_half(dp, dq) {
            Err(r) => Verdict::Refused(r),
            Ok(Some(v)) => v,
            Ok(None) => Verdict::Aligned,
        }
    } else {
        let flat = |s: &FlatSide| s.definition().map(|d| (d.key, d.own.clone(), d.keyed()));
        if flat(pre.flat) == flat(post.flat) { Verdict::Aligned } else { Verdict::DerivedDiffers }
    }
}
