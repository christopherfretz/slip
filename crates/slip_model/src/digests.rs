//! The `digests` section of a shard (`spec/digest.md` §11): the semantic
//! digest of one translation unit, as groups of units.
//!
//! Plain data, and the two hashes that define a group's and a translation
//! unit's digest. The binary and JSON forms are implemented in `formats`.

use crate::Digest;
use crate::hash::tagged_digest;
use crate::wire::Encoder;

/// The digest scheme this crate reads and writes (`Digests::scheme`).
pub const SCHEME: u64 = 11;

/// Tag of a group's digest: `H("slip.group.v1", list<Unit>)`.
pub const GROUP_TAG: &str = "slip.group.v1";
/// Tag of a translation unit's digest: `H("slip.tu.v1", list<GroupSum>)`.
pub const TU_TAG: &str = "slip.tu.v1";

/// Which units a group holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GroupClass {
    /// Units of entities declared in the group's file.
    Declared = 0,
    /// Units derived from entities declared in the group's file.
    Derived = 1,
    /// The order unit and the namespaces; one group, with an empty file.
    Tu = 2,
}

/// One unit: an entity's key and the digest of what it is.
///
/// Ordered by `(key, digest, flags)`. A group's list is strictly ascending
/// by `(key, digest)`: no two of its units share both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unit {
    /// The entity's mapped `KeyId` (`spec/digest.md` §3.4).
    pub key: Digest,
    pub digest: Digest,
    /// Bit 0: indeterminate. Bit 1: emitted unreferenced (WP-155). Bit 2:
    /// operand. Bit 3: failed or rejected substitution attempt (WP-318).
    /// Bit 4: a friend an instantiation defines (WP-631).
    /// Bit 5: defined by another entity's instantiation (WP-696).
    pub flags: u64,
}

impl Unit {
    /// The flag of a unit whose digest cannot be trusted (`spec/digest.md` §10).
    pub const INDETERMINATE: u64 = 1;
    /// The flag of a unit that holds the definition of an entity the
    /// translation unit emits whether or not anything refers to it
    /// (`spec/digest.md` §11, `spec/verify.md` §4 step 3; WP-155). Part
    /// of no unit's digest; part of its group's.
    pub const EMITTED: u64 = 2;
    /// The flag of an operand unit (`spec/digest.md` §2.4, WP-156 fix
    /// round 5): a unit whose key is of kind `operands`. A function of the
    /// key, so it adds nothing to what compares equal; it tells
    /// `spec/verify.md` §4 step 3 which one-sided derived keys are operand
    /// units, whose parent it then looks for.
    pub const OPERAND: u64 = 4;
    /// An attempt whose absence from either image is a finding (WP-318).
    pub const SUBSTITUTION_ATTEMPT: u64 = 8;
    /// The flag of a unit that says an instantiation defines a friend
    /// declared elsewhere too (`spec/digest.md` §2.1a, WP-631): a unit
    /// whose key is of kind `injected_friend`, always indeterminate. It
    /// tells `spec/verify.md` §4 step 1b which keys those are.
    pub const INJECTED_FRIEND: u64 = 16;
    /// The flag of the own unit of a function that an instantiation of
    /// another entity defines (`spec/digest.md` §11 "Defined by another
    /// instantiation", `spec/verify.md` §4 step 3; WP-696). Part of no
    /// unit's digest, part of its group's: two images that differ in it
    /// alone still have a differing group, whose units verify reads.
    pub const INSTANTIATION_DEFINED: u64 = 32;
    /// Every flag bit a unit may carry.
    pub const FLAGS: u64 = Unit::INDETERMINATE
        | Unit::EMITTED
        | Unit::OPERAND
        | Unit::SUBSTITUTION_ATTEMPT
        | Unit::INJECTED_FRIEND
        | Unit::INSTANTIATION_DEFINED;

    pub fn is_indeterminate(&self) -> bool {
        self.flags & Unit::INDETERMINATE != 0
    }

    /// Whether the unit carries [`Unit::EMITTED`].
    pub fn is_emitted(&self) -> bool {
        self.flags & Unit::EMITTED != 0
    }

    /// Whether the unit carries [`Unit::OPERAND`].
    pub fn is_operand(&self) -> bool {
        self.flags & Unit::OPERAND != 0
    }

    /// Whether the unit carries [`Unit::SUBSTITUTION_ATTEMPT`].
    pub fn is_substitution_attempt(&self) -> bool {
        self.flags & Unit::SUBSTITUTION_ATTEMPT != 0
    }

    /// Whether a unit in a group of `class` may carry these flags: known
    /// bits only, and [`Unit::INJECTED_FRIEND`] on an indeterminate unit of
    /// the `tu` group only.
    pub fn flags_allowed(&self, class: GroupClass) -> bool {
        self.flags & !Unit::FLAGS == 0
            && (!self.is_injected_friend() || (self.is_indeterminate() && class == GroupClass::Tu))
    }

    /// Whether the unit carries [`Unit::INJECTED_FRIEND`].
    pub fn is_injected_friend(&self) -> bool {
        self.flags & Unit::INJECTED_FRIEND != 0
    }

    /// Whether the unit carries [`Unit::INSTANTIATION_DEFINED`].
    pub fn is_instantiation_defined(&self) -> bool {
        self.flags & Unit::INSTANTIATION_DEFINED != 0
    }
}

/// The units of one class that belong to one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub class: GroupClass,
    /// The subject path of the file; empty for `GroupClass::Tu` and for builtins.
    pub file: Vec<u8>,
    /// Units in the group.
    pub count: u64,
    /// Units in the group with the indeterminate flag (`spec/digest.md` §11).
    pub indeterminate: u64,
    /// `group_digest` of the group's units.
    pub digest: Digest,
    /// Strictly ascending by `(key, digest)`; present when detail was asked for.
    pub units: Option<Vec<Unit>>,
}

/// The sum of a group (`spec/digest.md` §11 `GroupSum`): everything of it
/// but its unit list. Ordered by `(class, file, count, indeterminate,
/// digest)`, so that a sorted list of sums can be searched.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupSum {
    pub class: GroupClass,
    pub file: Vec<u8>,
    pub count: u64,
    pub indeterminate: u64,
    pub digest: Digest,
}

impl Group {
    /// The group's sum: `(class, file, count, indeterminate, digest)`.
    pub fn sum(&self) -> GroupSum {
        GroupSum {
            class: self.class,
            file: self.file.clone(),
            count: self.count,
            indeterminate: self.indeterminate,
            digest: self.digest,
        }
    }
}

/// The `digests` section. `groups` is sorted by `(class, file)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digests {
    pub scheme: u64,
    /// `tu_digest` of `groups`.
    pub tu: Digest,
    pub groups: Vec<Group>,
    /// Alternates of owned whole-namespace references (`spec/digest.md` §3.4,
    /// §11; WP-143): present only when some unit of the image has an
    /// alternate (never under the empty table or a table that gives no
    /// namespace a second view key).
    pub alt: Option<AltDigests>,
}

/// The alternates of a translation unit's `digests` section (`spec/digest.md`
/// §3.4, §11; WP-143).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AltDigests {
    /// [`tu_alt_digest`] of the section's `groups` with `self.groups`: each
    /// group with an alternate sum contributes its alternate sum, every
    /// other group its written sum.
    pub tu: Digest,
    /// The alternate sum of every group that has at least one alternate in
    /// `alternates` and `indeterminate == 0`; strictly ascending by
    /// `(class, file)`.
    pub groups: Vec<AltGroupSum>,
    /// Every alternate `(written -> alt)` of the image; non-empty, strictly
    /// ascending by `(class, file, written_key, written_digest, alt_key,
    /// alt_digest)`.
    pub alternates: Vec<Alternate>,
}

/// A group's alternate sum (`spec/digest.md` §11): the sum of the group with
/// every alternate of that group put in place of its written unit, over the
/// set (`(Qg − {a}) ∪ {b}`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AltGroupSum {
    pub class: GroupClass,
    pub file: Vec<u8>,
    pub count: u64,
    pub digest: Digest,
}

/// One alternate of a declared (or `tu`) unit (`spec/digest.md` §3.4, §11):
/// the unit `(written_key, written_digest)` in group `(class, file)` may
/// also be compared as `(alt_key, alt_digest)` (`spec/verify.md` §4 step 1a).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Alternate {
    pub class: GroupClass,
    pub file: Vec<u8>,
    pub written_key: Digest,
    pub written_digest: Digest,
    pub alt_key: Digest,
    pub alt_digest: Digest,
}

/// `H("slip.group.v1", list<Unit>)` over units sorted and without
/// duplicates, which the caller ensures. A unit's flags are hashed
/// without bit 1 (`Unit::EMITTED`, WP-155): the mark is part of no digest.
pub fn group_digest(units: &[Unit]) -> Digest {
    // Stream directly into BLAKE3 via a 1 KiB stack buffer instead of
    // allocating a multi-megabyte intermediate `Encoder` (WP-210).
    let mut h = crate::hash::Hasher::new();
    let mut buf = [0u8; 1024];
    let mut pos = 0usize;
    let flush = |h: &mut crate::hash::Hasher, buf: &mut [u8; 1024], pos: &mut usize| {
        if *pos > 0 {
            h.update(&buf[..*pos]);
            *pos = 0;
        }
    };
    let push_bytes =
        |h: &mut crate::hash::Hasher, buf: &mut [u8; 1024], pos: &mut usize, bytes: &[u8]| {
            if *pos + bytes.len() > buf.len() {
                flush(h, buf, pos);
            }
            buf[*pos..*pos + bytes.len()].copy_from_slice(bytes);
            *pos += bytes.len();
        };
    let push_uv =
        |h: &mut crate::hash::Hasher, buf: &mut [u8; 1024], pos: &mut usize, mut v: u64| {
            if *pos + 10 > buf.len() {
                flush(h, buf, pos);
            }
            loop {
                let low = (v & 0x7f) as u8;
                v >>= 7;
                if v == 0 {
                    buf[*pos] = low;
                    *pos += 1;
                    break;
                }
                buf[*pos] = low | 0x80;
                *pos += 1;
            }
        };
    push_bytes(&mut h, &mut buf, &mut pos, GROUP_TAG.as_bytes());
    push_bytes(&mut h, &mut buf, &mut pos, &[0]);
    push_uv(&mut h, &mut buf, &mut pos, units.len() as u64);
    for unit in units {
        push_bytes(&mut h, &mut buf, &mut pos, &unit.key.0);
        push_bytes(&mut h, &mut buf, &mut pos, &unit.digest.0);
        push_uv(&mut h, &mut buf, &mut pos, unit.flags & !Unit::EMITTED);
    }
    flush(&mut h, &mut buf, &mut pos);
    h.finalize()
}

/// The unit list of a group with every alternate in `alts` (belonging to
/// that group) put in place of its written unit, as a set (`(Qg − {a}) ∪ {b}`):
/// sorted and deduplicated by `(key, digest)`. Used to compute a group's
/// [`AltGroupSum`] (`spec/digest.md` §11, WP-143).
pub fn alt_group_units(units: &[Unit], alts: &[Alternate]) -> Vec<Unit> {
    let mut out: Vec<Unit> = units
        .iter()
        .copied()
        .filter(|u| !alts.iter().any(|a| a.written_key == u.key && a.written_digest == u.digest))
        .collect();
    for a in alts {
        out.push(Unit { key: a.alt_key, digest: a.alt_digest, flags: 0 });
    }
    out.sort_unstable_by_key(|u| (u.key, u.digest));
    out.dedup_by(|b, a| {
        if a.key == b.key && a.digest == b.digest {
            a.flags |= b.flags;
            true
        } else {
            false
        }
    });
    out
}

/// `H("slip.tu.v1", list<GroupSum>)` over groups sorted by `(class, file)`,
/// which the caller ensures. A group's sum is `(class, file, count,
/// indeterminate, digest)`; its unit list is not part of it.
pub fn tu_digest(groups: &[Group]) -> Digest {
    let mut e = Encoder::new();
    e.count(groups.len());
    for group in groups {
        e.uv(group.class as u64)
            .bytes(&group.file)
            .uv(group.count)
            .uv(group.indeterminate)
            .digest(&group.digest);
    }
    tagged_digest(TU_TAG, e.as_bytes())
}

/// `H("slip.tu.v1", list<GroupSum>)` taking each group's alternate sum from
/// `alt_groups` (strictly ascending by `(class, file)`) where present
/// (`indeterminate` 0) and its written sum otherwise (`spec/digest.md` §11,
/// `spec/verify.md` §4.1; WP-143).
pub fn tu_alt_digest(groups: &[Group], alt_groups: &[AltGroupSum]) -> Digest {
    let mut e = Encoder::new();
    e.count(groups.len());
    let mut at = 0usize;
    for group in groups {
        if let Some(a) = alt_groups.get(at)
            && a.class == group.class
            && a.file == group.file
        {
            at += 1;
            e.uv(a.class as u64).bytes(&a.file).uv(a.count).uv(0).digest(&a.digest);
        } else {
            e.uv(group.class as u64)
                .bytes(&group.file)
                .uv(group.count)
                .uv(group.indeterminate)
                .digest(&group.digest);
        }
    }
    tagged_digest(TU_TAG, e.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(byte: u8) -> Digest {
        Digest([byte; 32])
    }

    // spec/digest.md §11: a group's digest covers key, digest and flags of
    // every unit; the translation unit's covers each group's sum and not its
    // unit list.
    #[test]
    fn digests_cover_what_the_spec_says() {
        let a = Unit { key: d(1), digest: d(2), flags: 0 };
        let b = Unit { key: d(3), digest: d(4), flags: 0 };
        let base = group_digest(&[a, b]);
        assert_ne!(base, group_digest(&[a]));
        assert_ne!(base, group_digest(&[a, Unit { key: d(5), ..b }]));
        assert_ne!(base, group_digest(&[a, Unit { digest: d(5), ..b }]));
        assert_ne!(base, group_digest(&[a, Unit { flags: Unit::INDETERMINATE, ..b }]));
        assert_ne!(group_digest(&[]), group_digest(&[a]));

        let g = Group {
            class: GroupClass::Declared,
            file: b"/s/a.h".to_vec(),
            count: 2,
            indeterminate: 0,
            digest: base,
            units: None,
        };
        let tu = tu_digest(std::slice::from_ref(&g));
        assert_eq!(tu, tu_digest(&[Group { units: Some(vec![a, b]), ..g.clone() }]));
        assert_ne!(tu, tu_digest(&[Group { class: GroupClass::Derived, ..g.clone() }]));
        assert_ne!(tu, tu_digest(&[Group { file: b"/s/b.h".to_vec(), ..g.clone() }]));
        assert_ne!(tu, tu_digest(&[Group { count: 3, ..g.clone() }]));
        assert_ne!(tu, tu_digest(&[Group { indeterminate: 1, ..g.clone() }]));
        assert_ne!(tu, tu_digest(&[Group { digest: d(9), ..g.clone() }]));
        assert_ne!(tu, tu_digest(&[]));
    }

    // spec/digest.md §11 `GroupSum`: every field of the group but `units`.
    #[test]
    fn a_sum_is_the_group_without_its_units() {
        let g = Group {
            class: GroupClass::Derived,
            file: b"/s/a.h".to_vec(),
            count: 3,
            indeterminate: 1,
            digest: d(7),
            units: Some(vec![Unit { key: d(1), digest: d(2), flags: 0 }]),
        };
        let s = g.sum();
        assert_eq!(
            s,
            GroupSum {
                class: GroupClass::Derived,
                file: b"/s/a.h".to_vec(),
                count: 3,
                indeterminate: 1,
                digest: d(7),
            }
        );
        assert_eq!(s, Group { units: None, ..g.clone() }.sum());
        assert_ne!(s, Group { count: 4, ..g.clone() }.sum());
        assert_ne!(s, Group { indeterminate: 0, ..g.clone() }.sum());
        assert_ne!(s, Group { digest: d(8), ..g.clone() }.sum());
        assert_ne!(s, Group { file: Vec::new(), ..g.clone() }.sum());
        assert_ne!(s, Group { class: GroupClass::Tu, ..g }.sum());
    }
}
