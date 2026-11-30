//! The alignment verdict of one entity that holds a site (`08` §9.2 rule 3,
//! `spec/digest.md` §15.6; WP-185 fix round 5, WE-E2).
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
//! and determinate, its own flat unit is determinate, and its holed
//! digests are equal**. [`edit_verdict`] is the one entry point that
//! decides it, and it cannot be called without the flat side: a
//! [`FlatSide`] is made only by [`FlatUnits`] from a walk of the same
//! image. [`super::holed`], [`super::holed_at_places`] and
//! [`super::holed_from_spine`] compute the tree's half only and are no
//! verdict.

use std::collections::BTreeMap;

use slip_model::Digest;
use slip_model::digests::GroupClass;

use super::merkle::{ByteRange, EntityTree, Spine, TreeError};
use crate::units::Written;
use crate::{Cause, Input, Options, Output};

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
#[derive(Clone, Debug, Default)]
pub struct FlatUnits {
    /// Every unit, sorted by key (a collision gives a key two units).
    units: Vec<FlatUnit>,
    /// For each owner key, the indices into `units` of the units keyed
    /// under it.
    parts: BTreeMap<Digest, Vec<usize>>,
}

/// What the flat walk says of the unit a tree stands for: its own causes
/// (every unit of its key), and the derived units keyed under it, at any
/// depth (operand units, resolved units, `default_argument` units, and
/// theirs), as `(key, digest, cause)` sorted. Made only by [`FlatUnits`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatSide {
    key: Digest,
    own_cause: Option<Cause>,
    derived: Vec<(Digest, Digest, Option<Cause>)>,
}

impl FlatSide {
    /// The key of the unit this side stands for.
    pub fn key(&self) -> Digest {
        self.key
    }

    /// The first cause of the unit's own flat units, or of a derived unit
    /// under it; `None` when every one is determinate.
    pub fn cause(&self) -> Option<Cause> {
        self.own_cause.or_else(|| self.derived.iter().find_map(|&(_, _, c)| c))
    }

    /// How many derived units are keyed under the unit.
    pub fn derived_len(&self) -> usize {
        self.derived.len()
    }
}

/// The cause of a tree's unit whose key the flat walk has no unit for.
const NO_FLAT_UNIT: Cause = Cause::Unaccounted("tree/no-flat-unit");

impl FlatUnits {
    /// Walks `input` once under `options` (the flat digest, [`crate::digest`])
    /// and indexes its units; returns the walk's [`Output`] too, which is
    /// the one `digest` gives for the same arguments.
    pub fn walk(input: &Input<'_>, options: &Options<'_>) -> (FlatUnits, Output) {
        crate::walk::run_with(input, options, |_, written, output| {
            (FlatUnits::from_written(written), output)
        })
    }

    fn from_written(written: &[Written]) -> FlatUnits {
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
        FlatUnits { units, parts }
    }

    fn of_key(&self, key: Digest) -> &[FlatUnit] {
        let lo = self.units.partition_point(|u| u.key < key);
        let hi = self.units.partition_point(|u| u.key <= key);
        &self.units[lo..hi]
    }

    /// The flat side of the tree of the entity whose key is `key`
    /// ([`super::TreeContext::entity_key`]): its own units' causes and every
    /// derived unit under it, at any depth, except the entity's resolved
    /// `definition` unit and the units under that: the definition tree
    /// stands for those ([`FlatUnits::definition`]; where it holds no site,
    /// the definition unit is compared flat, as every unedited unit is).
    /// Every other derived unit is compared whole, so an edit inside a
    /// default argument, a `noexcept` operand or a constant's initialiser
    /// that changes the stream of that unit is not aligned (fail-closed).
    /// With no flat unit of `key`, the side is indeterminate
    /// (`tree/no-flat-unit`).
    pub fn entity(&self, key: Digest) -> FlatSide {
        self.side(key, true)
    }

    /// The flat side of the definition tree of the entity whose key is
    /// `key` ([`super::TreeContext::definition_tree`]): the entity's
    /// resolved `definition` unit (keyed under the entity's key), and the
    /// derived units under that (its operand unit). `None` when the flat walk has no `definition` unit
    /// under `key` (the caller refuses: the tree stands for a unit the walk
    /// did not make).
    pub fn definition(&self, key: Digest) -> Option<FlatSide> {
        let def = self
            .parts
            .get(&key)?
            .iter()
            .map(|&i| self.units[i])
            .find(|u| u.definition && u.owner == Some(key))?;
        Some(self.side(def.key, false))
    }

    /// The side of the unit of `key`; `entity`: leave out the resolved
    /// `definition` unit keyed under it, and its own derived units (the
    /// definition tree's side, [`FlatUnits::definition`]).
    fn side(&self, key: Digest, entity: bool) -> FlatSide {
        let own = self.of_key(key);
        let own_cause =
            if own.is_empty() { Some(NO_FLAT_UNIT) } else { own.iter().find_map(|u| u.cause) };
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
        FlatSide { key, own_cause, derived }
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
#[derive(Clone, Copy, Debug)]
pub enum Image<'a> {
    Tree(&'a EntityTree),
    Spine { spine: &'a Spine, t_root: Digest, a_root: Digest },
}

/// One side of the alignment obligation for one entity tree.
#[derive(Clone, Copy, Debug)]
pub struct Side<'a> {
    pub image: Image<'a>,
    /// The side's sites, relative to the entity (pre-image places on the
    /// pre side, post-image places on the post side).
    pub places: &'a [ByteRange],
    /// What the flat walk of the same image says of the tree's unit.
    pub flat: &'a FlatSide,
}

/// Why a side could not be compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The tree or the spine refused: locate, check or an indeterminate tree.
    Tree(TreeError),
    /// The tree's own flat unit, or a derived unit under it, is
    /// indeterminate, with this cause.
    Flat(Cause),
}

/// The verdict of `08` §9.2 rule 3 for one entity that holds a site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The holed digests are equal, the derived units under the unit are
    /// equal, and both sides' flat units are determinate.
    Aligned,
    /// The holed digests differ: something outside the sites changed.
    HoledDiffers,
    /// The holed digests are equal but a derived unit under the entity
    /// differs or is on one side only (a name in an unevaluated operand of
    /// a written type now resolves to another entity).
    DerivedDiffers,
    /// A side cannot be compared; never aligned.
    Refused(Refusal),
}

/// The holed digest of one side's image at its places.
fn holed_side(side: &Side<'_>) -> Result<Digest, TreeError> {
    match side.image {
        Image::Tree(t) => super::holed_at_places(t, side.places),
        Image::Spine { spine, t_root, a_root } => {
            super::holed_from_spine(spine, t_root, a_root, side.places)
        }
    }
}

/// The alignment verdict of `08` §9.2 rule 3 for one entity tree (or
/// definition tree) that holds a site: refused if either side's flat unit
/// or a derived unit under it is indeterminate, or if either holed digest
/// is refused; then [`Verdict::HoledDiffers`] if the holed digests differ,
/// [`Verdict::DerivedDiffers`] if the derived units under the unit differ
/// (keys and digests, as multisets); else [`Verdict::Aligned`].
pub fn edit_verdict(pre: &Side<'_>, post: &Side<'_>) -> Verdict {
    for side in [pre, post] {
        if let Some(c) = side.flat.cause() {
            return Verdict::Refused(Refusal::Flat(c));
        }
    }
    let (a, b) = match (holed_side(pre), holed_side(post)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return Verdict::Refused(Refusal::Tree(e)),
    };
    if a != b {
        return Verdict::HoledDiffers;
    }
    let keyed = |s: &FlatSide| s.derived.iter().map(|&(k, d, _)| (k, d)).collect::<Vec<_>>();
    if keyed(pre.flat) != keyed(post.flat) {
        return Verdict::DerivedDiffers;
    }
    Verdict::Aligned
}
