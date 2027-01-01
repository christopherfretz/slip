//! The edit set, kind `EDTS` (`spec/edits.md` §6): what reduce decided
//! from the claims of every observer. Work package WP-061.
//!
//! Plain data, [`basis_id`], and the geometry of `spec/edits.md` §5.4
//! ([`share_byte`], [`within`], [`properly_inside`], [`cross`]): the one
//! definition the format's reader, reduce and apply use. The binary and
//! JSON forms and the invariants (§6.1) are in `formats`
//! (`spec/landed/edits/WP-061.md`).

use crate::edits::{
    Failure, GroupMember, Instance, KeyId, MacroSite, Piece, Place, Reason, Report, Side, Subject,
    TokenRange,
};
pub use crate::edits::{PinEntry, PinSite};
use crate::hash::{BASIS_TAG, tagged_digest};
use crate::keys::Rule;
use crate::overlay::ResidueSite;
use crate::wire::Encoder;
use crate::{Counter, Digest, FileRef};

/// The scheme of the edit set this crate reads and writes (§6).
pub const SCHEME: u64 = 1;

/// The most entries of a `first` list and of an edit's `notes` (§6, §5.3).
pub const FIRST_MAX: usize = 8;

/// One shard an edit set was reduced from (§6): the observer and the
/// content id of its shard, absent if it is unparsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Basis {
    pub observer: Digest,
    pub shard: Option<Digest>,
}

/// `H("slip.basis.v1", list<Basis>)` (`spec/model.md` §3, `spec/edits.md`
/// §6): `basis` in plan order, each `observer: digest, shard:
/// opt<digest>`.
pub fn basis_id(basis: &[Basis]) -> Digest {
    let mut e = Encoder::new();
    e.count(basis.len());
    for b in basis {
        e.digest(&b.observer);
        match &b.shard {
            None => e.u8(0),
            Some(s) => e.u8(1).digest(s),
        };
    }
    tagged_digest(BASIS_TAG, e.as_bytes())
}

/// Whether reduce accepted the edits (§6, §5.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SetState {
    Accepted = 0,
    Refused = 1,
}

/// An accepted edit: a collapsed `replace` claim (§5.3, §6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Edit {
    /// Index into the set's `files`.
    pub file: u64,
    pub lo: u64,
    /// `lo < hi <=` the file's size.
    pub hi: u64,
    /// A copy's file is an index of the set's `files`.
    pub pieces: Vec<Piece>,
    /// Sorted, no two equal.
    pub subjects: Vec<KeyId>,
    /// `edits::tiers`: tier 0, 1 or 2 bits, not 0.
    pub tiers: u64,
    /// Absent if `tiers` is tier 0 alone. `macro` in the spec.
    pub macro_site: Option<MacroSite>,
    /// Sorted, no two equal, at most [`FIRST_MAX`].
    pub notes: Vec<Vec<u8>>,
    /// The observers that made the claim.
    pub observers: u64,
    pub votes: u64,
    /// The observers of the least 8 indices that made the claim, in plan order.
    pub first: Vec<Digest>,
}

impl Edit {
    /// No observer claims it: [`crate::edits::UNJUDGED_NOTE`] is among its
    /// notes. `observers` and `first` are then those that read the file.
    pub fn is_unjudged(&self) -> bool {
        self.notes.iter().any(|n| n == crate::edits::UNJUDGED_NOTE)
    }

    /// A macro also pastes the argument it edits:
    /// [`crate::edits::PASTED_NOTE`] is among its notes.
    pub fn is_pasted(&self) -> bool {
        self.notes.iter().any(|n| n == crate::edits::PASTED_NOTE)
    }
}

/// A joined `changed` entry (§4.5, §6.2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Exempt {
    pub key: KeyId,
    /// Within its file. Only a flat projection may be a point, always inactive.
    pub place: Place,
    pub reason: Vec<u8>,
    /// An accepted edit shares a byte with `place` (§6.2).
    pub in_force: bool,
    pub observers: u64,
    pub first: Vec<Digest>,
}

/// A joined report (§4.5): its place is in the set's `files`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reported {
    pub report: Report,
    pub observers: u64,
    pub first: Vec<Digest>,
}

/// A joined instance (§4.5, §6): what one specialisation bound a dependent
/// name to, over the observers that made it. Added by `docs/wp/WP-139.md`
/// (items 3 and 5): its place is the range of an edit or of a refusal of a
/// site of the set, in the set's `files`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Seen {
    pub instance: Instance,
    pub observers: u64,
    pub first: Vec<Digest>,
}

/// A joined failure (§4.6): `rendered` and `refusal` those of the first observer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Failed {
    pub failure: Failure,
    pub observers: u64,
    pub first: Vec<Digest>,
}

/// Why something was refused (§5.2, §5.4, §5.5, §6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cause {
    NoObserver = 0,
    NoSubject = 1,
    SubjectReadOnly = 2,
    SubjectUnsupported = 3,
    SubjectUnreachable = 4,
    NameTaken = 5,
    MixedFollower = 6,
    MixedSet = 7,
    SiteRefused = 8,
    Contested = 9,
    Divergent = 10,
    Overlap = 11,
    FileDiffers = 12,
    Cyclic = 13,
    Buried = 14,
    RuleConflict = 15,
    NoEdit = 16,
    /// The site's edit was rejected with its group (§5.5): `other` is the
    /// site of the member whose rejection took the group down, absent when
    /// a refusal of a subject did.
    WithGroup = 17,
    /// Guard G1 (§4.2, design 10 §3, WP-174 I0): the set would have an
    /// insertion edit and an observer of the plan, selected or not, has a
    /// command-line argument or a main file by which clang may know a
    /// header unit. Of the set; no subject; `observers` and `first` count
    /// those observers.
    HeaderUnits = 18,
}

impl Cause {
    /// Every value, in code order.
    pub const ALL: [Cause; 19] = [
        Cause::NoObserver,
        Cause::NoSubject,
        Cause::SubjectReadOnly,
        Cause::SubjectUnsupported,
        Cause::SubjectUnreachable,
        Cause::NameTaken,
        Cause::MixedFollower,
        Cause::MixedSet,
        Cause::SiteRefused,
        Cause::Contested,
        Cause::Divergent,
        Cause::Overlap,
        Cause::FileDiffers,
        Cause::Cyclic,
        Cause::Buried,
        Cause::RuleConflict,
        Cause::NoEdit,
        Cause::WithGroup,
        Cause::HeaderUnits,
    ];

    /// A refusal of a site (§5.2, §5.4, §5.5): `mixed_set`, `site_refused`,
    /// `contested`, `divergent`, `overlap`, `file_differs`, `cyclic`,
    /// `buried`, `with_group`. Its `file` is present; every other cause's is
    /// absent (§6).
    pub fn is_of_site(self) -> bool {
        matches!(
            self,
            Cause::MixedSet
                | Cause::SiteRefused
                | Cause::Contested
                | Cause::Divergent
                | Cause::Overlap
                | Cause::FileDiffers
                | Cause::Cyclic
                | Cause::Buried
                | Cause::WithGroup
        )
    }

    /// A refusal of a subject (§5.2 rule 3): `no_subject` to `mixed_follower`.
    pub fn is_of_subject(self) -> bool {
        matches!(
            self,
            Cause::NoSubject
                | Cause::SubjectReadOnly
                | Cause::SubjectUnsupported
                | Cause::SubjectUnreachable
                | Cause::NameTaken
                | Cause::MixedFollower
        )
    }

    /// Whether the cause can be admitted as migration residue after its pin
    /// and placement checks are exhausted (`spec/migrate.md` §8.3).
    pub fn is_residue_eligible(self) -> bool {
        matches!(self, Self::SiteRefused | Self::Contested | Self::Divergent)
    }
}

/// A refusal (§6). Sorted by `(cause, file, lo, hi, subject)`, an absent
/// `file` or `subject` first ([`Refusal::cmp_key`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Refusal {
    pub cause: Cause,
    /// Absent for a refusal that is not of a site.
    pub file: Option<u64>,
    /// 0 when `file` is absent.
    pub lo: u64,
    /// 0 when `file` is absent.
    pub hi: u64,
    /// For `site_refused`; else `none`.
    pub reason: Reason,
    pub subject: Option<KeyId>,
    /// The subject's display name (§6), when `subject` is present.
    pub display: Option<String>,
    /// `macro` in the spec.
    pub macro_site: Option<MacroSite>,
    /// For `contested` by another range, `overlap` and `buried`: the least
    /// other range involved. For `with_group`: the site of the member that
    /// took the group down.
    pub other: Option<Place>,
    pub observers: u64,
    pub first: Vec<Digest>,
}

impl Refusal {
    /// The sort key of §6, `(cause, file, lo, hi, subject)`, an absent
    /// `file` or `subject` before any present one.
    pub fn cmp_key(&self, other: &Refusal) -> std::cmp::Ordering {
        (self.cause, self.file, self.lo, self.hi, self.subject).cmp(&(
            other.cause,
            other.file,
            other.lo,
            other.hi,
            other.subject,
        ))
    }
}

/// An insertion site `(file, at, side, rank)` in an edit set (§6, WP-174).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InsertSite {
    /// Index into the set's `files`.
    pub file: u64,
    /// Byte offset in `file` (`at <=` the file's size).
    pub at: u64,
    pub side: Side,
    pub rank: u32,
}

/// An accepted insertion: a collapsed `insert` claim (§5.3, §6, WP-174).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InsertEdit {
    /// Index into the set's `files`.
    pub file: u64,
    /// Byte offset in `file` (`at <=` the file's size).
    pub at: u64,
    pub side: Side,
    pub rank: u32,
    /// The bound token's range in `file` (`lo < hi <=` file size).
    pub token: TokenRange,
    /// Non-empty replacement pieces; a copy's file is an index of `files`.
    pub pieces: Vec<Piece>,
    /// Sorted, no two equal.
    pub subjects: Vec<KeyId>,
    /// `edits::tiers::T0`.
    pub tiers: u64,
    /// Absent (tier 0 alone). `macro` in the spec.
    pub macro_site: Option<MacroSite>,
    /// Sorted, no two equal, at most [`FIRST_MAX`].
    pub notes: Vec<Vec<u8>>,
    /// The observers that made the claim.
    pub observers: u64,
    pub votes: u64,
    /// The observers of the least 8 indices that made the claim, in plan order.
    pub first: Vec<Digest>,
}

/// A refusal of an insertion site (§6, WP-174). Sorted by
/// `(cause, file, at, side, rank, subject)` ([`InsertRefusal::cmp_key`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InsertRefusal {
    /// Always a site cause (`cause.is_of_site()`).
    pub cause: Cause,
    /// Index into the set's `files`.
    pub file: u64,
    /// Byte offset in `file`.
    pub at: u64,
    pub side: Side,
    pub rank: u32,
    /// For `site_refused`; else `none`.
    pub reason: Reason,
    pub subject: Option<KeyId>,
    /// The subject's display name, when `subject` is present.
    pub display: Option<String>,
    /// `macro` in the spec.
    pub macro_site: Option<MacroSite>,
    /// For `contested` by a range, `overlap`, `buried`, or `with_group`
    /// caused by a `replace` member.
    pub other: Option<Place>,
    /// For `with_group` caused by an `insert` member.
    pub other_insert: Option<InsertSite>,
    pub observers: u64,
    pub first: Vec<Digest>,
}

impl InsertRefusal {
    /// The sort key `(cause, file, at, side, rank, subject)`, an absent
    /// `subject` before any present one.
    pub fn cmp_key(&self, other: &InsertRefusal) -> std::cmp::Ordering {
        (self.cause, self.file, self.at, self.side, self.rank, self.subject).cmp(&(
            other.cause,
            other.file,
            other.at,
            other.side,
            other.rank,
            other.subject,
        ))
    }
}

/// The insertion records of an edit set (section 2 of `EDTS`, omitted when
/// empty so edit sets without insertions keep their exact bytes; WP-174).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetInsertions {
    /// Sorted by `(file, at, side, rank)`, no two equal; empty unless accepted.
    pub edits: Vec<InsertEdit>,
    /// Atomic groups of two or more accepted edits that include at least one
    /// insertion (§4.4); empty unless accepted.
    pub groups: Vec<Vec<GroupMember>>,
    /// Sorted, no two equal.
    pub kept: Vec<InsertSite>,
    /// Sorted, no two equal.
    pub unresolved: Vec<InsertSite>,
    /// Sorted by [`InsertRefusal::cmp_key`], no two equal in it.
    pub refusals: Vec<InsertRefusal>,
}

impl SetInsertions {
    /// Whether every insertion list is empty (section 2 is omitted when true).
    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
            && self.groups.is_empty()
            && self.kept.is_empty()
            && self.unresolved.is_empty()
            && self.refusals.is_empty()
    }
}

/// Why an `unresolved` site was left (`spec/landed/edits/WP-154.md` §5.2,
/// §5.6): carried in `EDTS` version 4 when non-empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UnresolvedReason {
    /// One of the set's `unresolved` places.
    pub place: Place,
    /// Currently only [`Reason::OutcomeOnly`].
    pub reason: Reason,
    /// Reason text for reports (the specialisation and optional context).
    pub text: String,
    pub observers: u64,
    /// The observers of the least 8 indices that gave this reason, in plan order.
    pub first: Vec<Digest>,
}

/// Insertion metadata preserved when an [`InsertEdit`] is settled into a flat
/// edit (`spec/edits.md` §8, M4; WP-464).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InsertionOrigin {
    /// Insertion byte offset in the pass's base image `T(pass - 1)`.
    pub at: u64,
    pub side: Side,
    pub rank: u32,
    /// Bound token range in `T(pass - 1)` from Kiln's parse of that base image.
    pub token: TokenRange,
    /// Whether `compose::settle` wrote this insertion inline (on its bound
    /// token's line) or on its own line(s).
    pub inline: bool,
}

/// One originating pass site `(pass, site, rung)` that contributed to a flat
/// edit (`spec/edits.md` §8, M4; WP-464).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProvenanceSite {
    /// 1-based pass number (`pass >= 1`).
    pub pass: u64,
    /// Index into `EditSet::files`.
    pub file: u64,
    /// Start byte offset in `T(pass - 1)`.
    pub lo: u64,
    /// End byte offset in `T(pass - 1)` (`lo <= hi`; equal for an insertion).
    pub hi: u64,
    /// Ladder rung selected for this site (0 for single-rung / legacy passes).
    pub rung: u64,
    /// Present iff this originating site was an [`InsertEdit`].
    pub insertion: Option<InsertionOrigin>,
}

/// Provenance of one flat edit (`spec/edits.md` §8, M4; WP-464), parallel to
/// `EditSet::edits`. Merging edits unions every field without loss or
/// duplication.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct EditProvenance {
    /// Originating `(pass, site, rung)` entries: non-empty, strictly ascending.
    pub origins: Vec<ProvenanceSite>,
    /// Union of subjects of all merged edits: strictly ascending.
    pub subjects: Vec<KeyId>,
    /// Bitwise OR union of `tiers` of all merged edits (`!= 0`, valid bits).
    pub tiers: u64,
    /// Union of `macro_site`s of all merged edits: strictly ascending.
    pub macro_sites: Vec<MacroSite>,
    /// Union of `notes` of all merged edits: strictly ascending (uncapped).
    pub notes: Vec<Vec<u8>>,
}

impl EditProvenance {
    /// Provenance of one replace edit from `pass` at `rung`.
    pub fn from_edit(pass: u64, rung: u64, edit: &Edit) -> Self {
        let mut macro_sites = Vec::new();
        if let Some(m) = &edit.macro_site {
            macro_sites.push(m.clone());
        }
        Self {
            origins: vec![ProvenanceSite {
                pass,
                file: edit.file,
                lo: edit.lo,
                hi: edit.hi,
                rung,
                insertion: None,
            }],
            subjects: edit.subjects.clone(),
            tiers: edit.tiers,
            macro_sites,
            notes: edit.notes.clone(),
        }
    }

    /// Provenance of one insertion edit from `pass` at `rung`, with whether
    /// `compose::settle` wrote it inline.
    pub fn from_insert_edit(pass: u64, rung: u64, edit: &InsertEdit, inline: bool) -> Self {
        let mut macro_sites = Vec::new();
        if let Some(m) = &edit.macro_site {
            macro_sites.push(m.clone());
        }
        Self {
            origins: vec![ProvenanceSite {
                pass,
                file: edit.file,
                lo: edit.at,
                hi: edit.at,
                rung,
                insertion: Some(InsertionOrigin {
                    at: edit.at,
                    side: edit.side,
                    rank: edit.rank,
                    token: edit.token,
                    inline,
                }),
            }],
            subjects: edit.subjects.clone(),
            tiers: edit.tiers,
            macro_sites,
            notes: edit.notes.clone(),
        }
    }

    /// Unions `other` into `self` without losing or duplicating any origin,
    /// subject, tier bit, macro site, or note.
    pub fn merge(&mut self, other: &EditProvenance) {
        merge_sorted(&mut self.origins, &other.origins);
        merge_sorted(&mut self.subjects, &other.subjects);
        self.tiers |= other.tiers;
        merge_sorted(&mut self.macro_sites, &other.macro_sites);
        merge_sorted(&mut self.notes, &other.notes);
    }

    /// Returns a copy of `self` with every origin's `file` remapped through
    /// `remap`.
    #[must_use]
    pub fn remap_files(&self, remap: &[u64]) -> Self {
        let mut origins: Vec<ProvenanceSite> = self
            .origins
            .iter()
            .map(|o| ProvenanceSite { file: remap[o.file as usize], ..*o })
            .collect();
        origins.sort();
        origins.dedup();
        Self {
            origins,
            subjects: self.subjects.clone(),
            tiers: self.tiers,
            macro_sites: self.macro_sites.clone(),
            notes: self.notes.clone(),
        }
    }
}

fn merge_sorted<T: Ord + Clone>(dst: &mut Vec<T>, src: &[T]) {
    if src.is_empty() {
        return;
    }
    dst.extend_from_slice(src);
    dst.sort();
    dst.dedup();
}

/// Flat edit set marker and per-edit provenance (section 5 `flat` of `EDTS`,
/// omitted on non-flat sets so one-pass `EDTS` bytes are unchanged;
/// `spec/edits.md` §8, M4; WP-464).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FlatSet {
    /// Provenance of each edit in `EditSet::edits`, in parallel
    /// (`provenance.len() == edits.len()`).
    pub provenance: Vec<EditProvenance>,
    /// Fully cancelled sites, in composition order. Each records the
    /// original contributors and the later pass that removed their bytes.
    /// History only, with no live landing, obligation or insertion count.
    pub cancelled: Vec<EditProvenance>,
}
/// The edit set (§6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditSet {
    /// [`SCHEME`].
    pub scheme: u64,
    pub plan: Digest,
    pub round: u64,
    /// The request id.
    pub transform: Digest,
    /// [`basis_id`] of the shards reduced; not checked by the format.
    pub basis: Digest,
    pub state: SetState,
    /// Canonical real paths of files; sorted by path, no two equal;
    /// exactly the files the records below name.
    pub files: Vec<FileRef>,
    /// Sorted by id, no two equal.
    pub subjects: Vec<Subject>,
    /// A rule table (`spec/verify.md` §2).
    pub rules: Vec<Rule>,
    /// Sorted by `(file, lo, hi)`, no two with one range, disjoint or
    /// nested; empty unless accepted.
    pub edits: Vec<Edit>,
    /// Atomic groups of two or more of `edits` (§4.4).
    pub groups: Vec<Vec<u64>>,
    /// Sorted by `(key, place, reason)`, no two equal.
    pub changed: Vec<Exempt>,
    /// Sorted, no two equal.
    pub kept: Vec<Place>,
    /// Sorted, no two equal.
    pub unresolved: Vec<Place>,
    /// Sorted by [`Refusal::cmp_key`], no two equal in it.
    pub refusals: Vec<Refusal>,
    /// Sorted by the report, no two equal.
    pub reports: Vec<Reported>,
    /// Sorted by `(kind, message, place)`, no two equal in that key.
    pub failures: Vec<Failed>,
    /// Observers without an `ok` shard; in plan order.
    pub unparsed: Vec<Digest>,
    /// §6.3; sorted by name.
    pub counters: Vec<Counter>,
    /// Sorted by the instance, no two equal in it; each at the range of an
    /// edit or of a refusal of a site. Since version 2 (WP-139).
    pub instances: Vec<Seen>,
    /// Reasons carried on `unresolved` sites, sorted by `(place, reason, text)`.
    /// Written in version 4 exactly when non-empty (WP-154).
    pub unresolved_reasons: Vec<UnresolvedReason>,
    /// Insertion edits, mixed/insertion groups, and insertion site outcomes
    /// (section 2 of `EDTS`, omitted when empty; WP-174).
    pub insertions: SetInsertions,
    /// Pin sets of the edit set's site refusals, sorted strictly ascending by
    /// `site` (section 3 of `EDTS`, omitted when empty; WP-193).
    pub pins: Vec<PinEntry>,
    /// Accepted migration residue, strictly ascending by `(path, lo, hi)`.
    pub residue: Vec<ResidueSite>,
    /// Flat edit set marker and per-edit provenance (section 5 of `EDTS`,
    /// omitted on non-flat sets so one-pass `EDTS` bytes are unchanged;
    /// `spec/edits.md` §8, M4; WP-464).
    pub flat: Option<FlatSet>,
}

impl EditSet {
    /// F(0) has no edits or file references. Its input is the working tree.
    pub fn original_image(plan: Digest, transform: Digest) -> EditSet {
        EditSet {
            scheme: SCHEME,
            plan,
            transform,
            round: 0,
            basis: basis_id(&[]),
            state: SetState::Accepted,
            files: Vec::new(),
            subjects: Vec::new(),
            rules: Vec::new(),
            edits: Vec::new(),
            groups: Vec::new(),
            changed: Vec::new(),
            kept: Vec::new(),
            unresolved: Vec::new(),
            unresolved_reasons: Vec::new(),
            refusals: Vec::new(),
            reports: Vec::new(),
            failures: Vec::new(),
            unparsed: Vec::new(),
            counters: Vec::new(),
            instances: Vec::new(),
            insertions: SetInsertions::default(),
            pins: Vec::new(),
            residue: Vec::new(),
            flat: Some(FlatSet::default()),
        }
    }

    /// Raw instances name exactly one edit. After composition its
    /// original range may be contained in a wider flat edit (§8.7).
    pub fn edited_instance(&self, place: &Place) -> bool {
        if !self.is_flat() {
            return self
                .edits
                .binary_search_by_key(&(place.file, place.lo, place.hi), |e| (e.file, e.lo, e.hi))
                .is_ok();
        }
        let n = self.edits.partition_point(|e| (e.file, e.lo) <= (place.file, place.lo));
        n > 0
            && self.edits[n - 1].file == place.file
            && place.lo <= place.hi
            && place.hi <= self.edits[n - 1].hi
    }

    /// Returns the pin set for refused site `site`, if recorded in section 3 (`pins`).
    /// `Some(&[])` means `pin none` (`09` §11.3).
    pub fn pins_of(&self, site: PinSite) -> Option<&[KeyId]> {
        self.pins.binary_search_by_key(&site, |e| e.site).ok().map(|i| self.pins[i].pins.as_slice())
    }
    /// Every reason the refusal at `site` was given (`spec/migrate.md` §8;
    /// WP-193 FR2), if the site has a pin entry.
    pub fn pin_reasons_of(&self, site: PinSite) -> Option<&[Reason]> {
        self.pins
            .binary_search_by_key(&site, |e| e.site)
            .ok()
            .map(|i| self.pins[i].reasons.as_slice())
    }
    /// The index in `files` of the file at `real_path` (a binary search:
    /// `files` is sorted by path).
    pub fn file_index(&self, real_path: &[u8]) -> Option<u64> {
        self.files.binary_search_by(|f| f.path.as_slice().cmp(real_path)).ok().map(|i| i as u64)
    }

    /// The edits of the file at index `file` of `files` (they are sorted by
    /// file); empty if it has none.
    pub fn edits_of(&self, file: u64) -> &[Edit] {
        let lo = self.edits.partition_point(|e| e.file < file);
        let hi = self.edits.partition_point(|e| e.file <= file);
        &self.edits[lo..hi]
    }

    /// The accepted insertions of the file at index `file` of `files` (they
    /// are sorted by `(file, at, side, rank)`); empty if it has none.
    pub fn insertions_of(&self, file: u64) -> &[InsertEdit] {
        let lo = self.insertions.edits.partition_point(|e| e.file < file);
        let hi = self.insertions.edits.partition_point(|e| e.file <= file);
        &self.insertions.edits[lo..hi]
    }

    /// Whether the set has at least one accepted replacement or insertion edit.
    pub fn has_edits(&self) -> bool {
        !self.edits.is_empty() || !self.insertions.edits.is_empty()
    }

    /// Whether this edit set is marked flat (produced by `flatten`, M4).
    pub fn is_flat(&self) -> bool {
        self.flat.is_some()
    }

    /// Number of insertion edits in this set: unsettled `insertions.edits`
    /// plus distinct settled insertion origins across all destinations.
    pub fn insertion_count(&self) -> usize {
        let settled = self.flat.as_ref().map_or(0, |f| {
            f.provenance
                .iter()
                .flat_map(|p| p.origins.iter())
                // Inline placement is a property of the destination.
                .filter_map(|o| {
                    o.insertion.map(|i| (o.pass, o.file, o.rung, i.at, i.side, i.rank, i.token))
                })
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        });
        self.insertions.edits.len() + settled
    }

    /// Whether the set carries any insertion edit (unsettled or settled in a
    /// flat edit's provenance).
    pub fn has_insertions(&self) -> bool {
        self.insertion_count() > 0
    }

    /// Whether the set has any refusal (range, subject, set-level, or insertion).
    pub fn has_refusals(&self) -> bool {
        !self.refusals.is_empty() || !self.insertions.refusals.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Geometry (spec/edits.md §5.4)
//
// A range `(lo, hi)` is the bytes `lo..hi` of one file. A range with
// `lo >= hi` has no byte: it shares a byte with no range, is within no
// range, no range is within it, and it crosses none. So for any two
// ranges exactly one holds: they are disjoint (share no byte), one is
// within the other, or they cross (`spec/landed/edits/WP-061.md` §1).

/// `a` and `b` have a byte in common.
pub fn share_byte(a: (u64, u64), b: (u64, u64)) -> bool {
    a.0 < a.1 && b.0 < b.1 && a.0 < b.1 && b.0 < a.1
}

/// `a` is `b`, or inside it: every byte of `a` is a byte of `b`, and `a`
/// has a byte.
pub fn within(a: (u64, u64), b: (u64, u64)) -> bool {
    a.0 < a.1 && b.0 <= a.0 && a.1 <= b.1
}

/// `a` is within `b` and is not `b`.
pub fn properly_inside(a: (u64, u64), b: (u64, u64)) -> bool {
    within(a, b) && a != b
}

/// `a` and `b` share a byte and neither is within the other.
pub fn cross(a: (u64, u64), b: (u64, u64)) -> bool {
    share_byte(a, b) && !within(a, b) && !within(b, a)
}
