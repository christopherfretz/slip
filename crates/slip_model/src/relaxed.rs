//! The `relaxed` section of a verify shard (section 58, `spec/model.md` §8;
//! `docs/design/notes/m4-trusted-base-gaps.md` §1.1, §1.3; work package WP-187).
//!
//! Plain data for accepted relaxed-pair differences and the tagged
//! hashes that define a unit's relaxed digest, frame digest, site payload
//! digest and pattern digest. The binary and JSON forms are implemented in
//! `formats::relaxed`.

use crate::Digest;
use crate::digests::GroupClass;
use crate::hash::tagged_digest;
use crate::wire::Encoder;

/// Tag of a unit's relaxed digest:
/// `H("slip.relaxed.v1", lp(stream') ‖ lp(list') ‖ lp(sel))`.
pub const RELAXED_TAG: &str = "slip.relaxed.v1";

/// Tag of a unit's frame digest:
/// `H("slip.relaxed.frame.v1", lp(stream') ‖ lp(list'))`.
pub const RELAXED_FRAME_TAG: &str = "slip.relaxed.frame.v1";

/// Tag of a site's strict payload digest:
/// `H("slip.relaxed.payload.v1", strict_payload)`.
pub const RELAXED_PAYLOAD_TAG: &str = "slip.relaxed.payload.v1";

/// Tag of the digest of a callee's form ([`CallForm::spelling`]) and of a frame
/// with such forms ([`frame_with_forms`]).
pub const RELAXED_CALL_TAG: &str = "slip.relaxed.call.v1";

/// Tag of a literal's text digest: `H("slip.relaxed.text.v1", bytes)`.
pub const RELAXED_TEXT_TAG: &str = "slip.relaxed.text.v1";

/// Tag of an accepted pair's pattern digest:
/// `H("slip.relaxed.pattern.v1", class, key, frame, count, per set site: pre payload, post payload)`.
pub const RELAXED_PATTERN_TAG: &str = "slip.relaxed.pattern.v1";

/// Kind of a relaxed site (`spec/digest.md` §8, `m4-trusted-base-gaps.md` §1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SiteKind {
    /// Set site (byte `1` in `stream'` or `list'`; nothing follows).
    Set = 1,
    /// String site (byte `2` in `stream'`; marked content follows).
    String = 2,
    /// Same string payload and stream byte as `String`. The template pattern
    /// has a deferred observer and Kiln saw a concrete decay in this unit.
    DeferredString = 3,
    /// Same as `DeferredString`, with only deferred holders in this unit.
    UnwitnessedString = 4,
    /// The operator list of a dependent range-for (byte `4` in `stream'`;
    /// nothing follows; WP-876). A set whose elements have no class.
    Statement = 5,
    /// A `static_assert` in the member list of its class (byte `3` in
    /// `stream'`; the list follows, with the assertion's relaxed digest in
    /// place of its key; WP-877). `payload` is that key.
    Member = 6,
}

/// One element of a set site's found set (`spec/digest.md` §8,
/// `m4-trusted-base-gaps.md` §1.1, §3.1).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SetElem {
    /// The element's reference bytes as `write_ref` writes it.
    pub ref_bytes: Vec<u8>,
    /// Mapped key of the entity when the reference is a unit reference
    /// (checked against `Declared.created` in step 2r, §3.3).
    pub key: Option<Digest>,
    /// The element's class (`m4-trusted-base-gaps.md` §3.1; WP-189 FR2,
    /// FR4): [`SCOPED_RULE`], [`SCOPED_EXISTING`], [`SCOPED_STAYER`],
    /// [`SCOPED_NON_MOVING`], [`SCOPED_ENCLOSING`] or [`SCOPED_UNRELATED`].
    pub scoped: u64,
}

/// `scoped` 0: unrelated to every used namespace rule. A differing element of
/// this class never passes.
pub const SCOPED_UNRELATED: u64 = 0;
/// `scoped` 1: a member of a namespace that encloses a used rule's namespace
/// (the global one included). A differing element passes only with `hider`
/// true in the image that lacks it and `clear` true in the image that has it
/// (WP-189 FR5, WA-fr5-u), and none of the lacking image's `hider_refs` in
/// the having image's set (FR6).
pub const SCOPED_ENCLOSING: u64 = 1;
/// `scoped` 2: at a site whose context moved, a mover (pre-image: an owned
/// source-namespace member that moved; post-image: a destination member whose
/// key is a moved key). The edit made the difference (it moved the mover, or
/// reordered or added its declaration), so a differing element, lost (WP-189
/// FR3) or gained (FR4), passes only at a site in the observer's main file.
pub const SCOPED_RULE: u64 = 2;
/// `scoped` 3: a member of a used rule's namespace that does not move (a
/// read-only or pinned source-namespace member; in the pre-image, an existing
/// destination member). A differing element passes only when the pre-image
/// has it at a site in the observer's main file (WP-189 FR2 MF1, MF3).
pub const SCOPED_NON_MOVING: u64 = 3;
/// `scoped` 4: a mover or destination member at a site whose context did not
/// move (WP-189 FR2 MF2). A differing element never passes.
pub const SCOPED_STAYER: u64 = 4;
/// `scoped` 5: in the post-image, at a site whose context moved, a member of a
/// destination namespace that is not a mover (an existing destination member:
/// a dependency's, or one the edit did not move; WP-189 FR4). A gained element
/// passes (the §8 limit, `pattern_accepted`: a gain the edit did not create).
pub const SCOPED_EXISTING: u64 = 5;

/// A place in a printed macro argument where one of its tokens starts exactly
/// where the token before it ends, both spelled in one real file
/// (`spec/model.md` §8.11, WP-891). One space more there changes no token.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Gap {
    /// Subject path of the file.
    pub path: Vec<u8>,
    /// Byte offset in the image that the gap belongs to.
    pub offset: u64,
}

/// One site of a [`RelaxedUnit`] (`spec/digest.md` §8, `m4-trusted-base-gaps.md` §1.1).
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent per-site flags: keep, hider, clear, main"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelaxedSite {
    pub kind: SiteKind,
    /// `H("slip.relaxed.payload.v1", strict_payload_bytes)`.
    pub payload: Digest,
    /// Kind 1 (set): `true` for a G-dep admitted node (§2.2); never accepted with
    /// differing payloads.
    pub keep: bool,
    /// Kind 1 (set): count of selection rows of kind 1 or 2 (§3.2).
    pub rows: u64,
    /// Kind 1 (set): whether a used rule's namespace on the lexical chain declares
    /// a hider before the site (§3.1).
    pub hider: bool,
    /// Kind 1 (set): whether ordinary lookup from the site reaches the global
    /// namespace with no hider and no using on its lexical chain: no
    /// using-directive and no using-declaration of the site's name in any
    /// scope from the site up to (not including) the global namespace, and no
    /// used rule's namespace on the chain declaring the name, before the site
    /// (WP-189 FR5, WA-fr5-u). A differing [`SCOPED_ENCLOSING`] element passes
    /// only when the image that has it is `clear` and the image that lacks it
    /// has `hider`: the difference is the hider's and nothing else's.
    pub clear: bool,
    /// Kind 1 (set): with `hider`, the hider's declarations: the `ref_bytes`
    /// of every member of the hiding namespace with the site's name (not a
    /// using-shadow, not only an undeclared friend), ascending (WP-189 FR6,
    /// re-check e WE1). A differing [`SCOPED_ENCLOSING`] element passes only
    /// when none of these is in the set of the image that has it: that image
    /// must not reach the hider by a path the lexical chain does not show (a
    /// using-directive or using-declaration in the global namespace, say).
    /// Empty without `hider`; `hider` with none never passes. Like `clear`,
    /// in memory only: not part of any shard section.
    pub hider_refs: Vec<Vec<u8>>,
    /// Kind 1 (set): elements ascending by `ref_bytes` (§1.1, §3.1).
    pub elems: Vec<SetElem>,
    /// Kind 1 (set): `true` when the site is written in the observer's main
    /// file itself, not in an inclusion (WP-189 FR2 MF3). Every instantiation
    /// of a template defined there is in this translation unit, so `sel`
    /// covers them all and a lost `SCOPED_NON_MOVING` element may pass
    /// (`spec/verify.md` §4 step 2r, §8).
    pub main: bool,
    /// Kind 2 (string): claim indices of its markers, in order (§1.1, §4.2).
    pub marks: Vec<u64>,
    /// Kind 2 (string): the tokens inside a marked run that have white space
    /// before them, ascending: which run of the site, and how many tokens of the
    /// run follow the token. Not the first token of a run, whose white space is
    /// unmarked content. Part of no digest: `payload` has the bytes, and step 2r
    /// compares this apart (WP-929). In memory only.
    pub spaces: Vec<(u64, u64)>,
    /// Kind 2 (string): [`text_digest`] of the literal's bytes. Part of no
    /// digest.
    pub text: Option<Digest>,
    /// Kind 2 (string): the first gap of the printed argument. Part of no
    /// digest.
    pub gap: Option<Gap>,
    /// Kind 1 (set): the form of the callee, at the set of a call's callee.
    /// `stream'` has none of it, so step 2r compares it apart (WP-973). In
    /// memory only.
    pub call: Option<CallForm>,
}

/// How the callee of a dependent call is written, where the set that it found is
/// a site (`spec/digest.md` §8.1, WP-973).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallForm {
    /// Written with a path to a namespace, so that argument-dependent lookup
    /// adds nothing to the set; else bare, and it does.
    pub path: bool,
    /// The digest of what the strict stream has of the form, and `stream'` not.
    pub spelling: Digest,
    /// What the instantiations selected at the callee.
    pub picks: CallPicks,
}

/// What the instantiations selected at a callee, which the relaxed digest of its
/// unit has none of where the callee is a plain name (`spec/digest.md` §8.1,
/// WP-1038).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallPicks {
    /// The digest of the selection rows.
    pub rows: Digest,
    /// The set is one function that is no template, and every row selects it.
    /// With a path the front end has resolved such a callee at the definition, and
    /// there are no rows.
    pub sole: bool,
}

impl RelaxedSite {
    /// The site of the assertion `key` in the member list of its class.
    pub fn member(key: Digest) -> RelaxedSite {
        RelaxedSite {
            kind: SiteKind::Member,
            payload: key,
            keep: false,
            rows: 0,
            hider: false,
            clear: false,
            hider_refs: Vec::new(),
            elems: Vec::new(),
            main: false,
            marks: Vec::new(),
            spaces: Vec::new(),
            text: None,
            gap: None,
            call: None,
        }
    }
}

/// One unwitnessed changed site (set or string) folded over a verify run
/// (`spec/verify.md` §9.3, `m4-trusted-base-gaps.md` §3.3; WP-189).
///
/// Residue of category `dependent`, reason `pattern_unwitnessed`: causes a
/// transform run to conclude `verified_with_residue` (`--allow-residue`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnwitnessedPattern {
    /// Mapped `KeyId` of the pattern unit.
    pub key: Digest,
    /// File path of the unit's differing group, as in [`Accepted::file`].
    pub file: Vec<u8>,
    /// Display name of the unit (clipped to at most 4096 bytes).
    pub name: String,
    /// 0-based index of the changed site in the unit's `sites`.
    pub index: u64,
}

/// The relaxed digest record of a determinate unit with at least one site
/// (`spec/digest.md` §8, `m4-trusted-base-gaps.md` §1.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelaxedUnit {
    pub class: GroupClass,
    pub key: Digest,
    /// Strict unit digest.
    pub digest: Digest,
    /// `H("slip.relaxed.v1", lp(stream') ‖ lp(list') ‖ lp(sel))`.
    pub relaxed: Digest,
    /// The same with no row in `sel` for a callee that is a plain name (WP-1038): what
    /// a pair compares where such a callee is bare in one image and has a path in the
    /// other. Equal to `relaxed` in a unit without one.
    pub open: Digest,
    /// `H("slip.relaxed.frame.v1", lp(stream') ‖ lp(list'))`, through
    /// [`frame_with_forms`].
    pub frame: Digest,
    /// Sites in the order of `stream'`, then `list'`.
    pub sites: Vec<RelaxedSite>,
    /// See [`Accepted::entity`].
    pub entity: Option<Digest>,
    /// Display name of the unit (`spec/verify.md` §6.1), copied into
    /// [`Accepted::name`] (clipped to 4096 bytes) when step 2r accepts the pair.
    pub name: String,
}

/// One set site whose strict payload differed in an accepted relaxed pair,
/// or one string site accepted on the front end's answer for a pattern
/// ([`CHANGED_STRING`]) (`spec/model.md` §8, `spec/verify.md` §4 step 2r).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChangedSite {
    /// 0-based index into the unit's sites (in `stream'`, then `list'` order).
    pub index: u64,
    /// Number of selection rows of kind 1 or 2 in the post-image at this site.
    /// At a string site: 1 if an instantiation in this command decays the
    /// literal, else 0.
    pub rows: u64,
    /// [`CHANGED_EXPOSED`], [`CHANGED_MAIN_FILE`], [`CHANGED_OWNED`] and
    /// [`CHANGED_STRING`]; no other bit (`spec/model.md` §8.11; WP-189 FR2).
    pub flags: u64,
}

impl ChangedSite {
    /// Whether this is a string site ([`CHANGED_STRING`]), not a set site.
    pub fn is_string(&self) -> bool {
        self.flags & CHANGED_STRING != 0
    }
}

/// `ChangedSite::flags` bit 0: the site can select a user-defined function,
/// so §8's limit for an instantiation outside the run applies and the key
/// gets a `pattern_accepted` note (WP-189 FR2 N-d). Every changed set site
/// has it: the sites that had not (WP-189's `non_overloadable` and
/// `constraint_spine`) were retired at Kiln pin `fba458ceb`, where Kiln
/// records no set for them. Readers still honour a record without it.
pub const CHANGED_EXPOSED: u64 = 1;
/// `ChangedSite::flags` bit 1: a lost non-moving member of a source namespace
/// passed only because the site is written in the observer's main file
/// (WP-189 FR2 MF3; `spec/verify.md` §4 step 2r, §8).
pub const CHANGED_MAIN_FILE: u64 = 2;
/// Every bit `ChangedSite::flags` may have.
pub const CHANGED_FLAGS: u64 = CHANGED_EXPOSED | CHANGED_MAIN_FILE | CHANGED_OWNED | CHANGED_STRING;

/// Bit 2: both pattern groups are in owned files under the closed-world premise.
pub const CHANGED_OWNED: u64 = 4;

/// Bit 3: a string site of a template pattern whose use the front end defers
/// to the instantiations (WP-526). With no instantiation in the run it is
/// residue, like a set site without a selection row (`spec/verify.md` §9.3).
/// Never with [`CHANGED_EXPOSED`] or [`CHANGED_MAIN_FILE`].
pub const CHANGED_STRING: u64 = 8;

/// One pair of units accepted by step 2r (`spec/model.md` §8,
/// `spec/verify.md` §4 step 2r).
///
/// Ordered in a shard's `relaxed` section strictly ascending by `(class, key)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accepted {
    /// The group class of the unit (`declared`, `derived`, or `tu`).
    pub class: GroupClass,
    /// The unit's mapped `KeyId`.
    pub key: Digest,
    /// The unit's relaxed digest (equal on both sides).
    pub relaxed: Digest,
    /// `pattern_digest(class, key, frame, set_payloads)`: identifies the
    /// pattern across observers without its per-observer selection rows.
    pub pattern: Digest,
    /// Set sites whose strict payloads differed and the changed string sites
    /// that a pattern defers, strictly ascending by `index`.
    pub changed: Vec<ChangedSite>,
    /// Number of string sites whose strict payloads differed, those in
    /// `changed` included.
    pub strings: u64,
    /// [`text_digest`] of those literals in the source and in the image, in
    /// ascending order of the pairs: at most `strings`. One without a recorded
    /// text is not among them, so nothing may rest on its text.
    pub texts: Vec<(Digest, Digest)>,
    /// The first [`Gap`] of the argument that each of those literals prints, in
    /// the source and in the image, in ascending order of the pairs: at most
    /// `strings`. A literal that lacks a gap on one side is not among them.
    pub gaps: Vec<(Gap, Gap)>,
    /// The mapped `KeyId` of the entity whose definition or value the unit
    /// holds. `None` for any other part, as a default argument: the code of
    /// its caller holds that.
    pub entity: Option<Digest>,
    /// The file of the unit's differing group, as a finding's `file`
    /// (`spec/verify.md` §6.1).
    pub file: Vec<u8>,
    /// Display name of the unit, at most 4096 bytes (`spec/verify.md` §6.1).
    pub name: String,
}

/// `H("slip.relaxed.v1", lp(stream') ‖ lp(list') ‖ lp(sel))`
/// (`spec/digest.md` §8). Each of the three parts is length-prefixed with
/// `uv` (`Encoder::bytes`), so equal digests mean equal parts.
pub fn relaxed_digest(stream_prime: &[u8], list_prime: &[u8], sel: &[u8]) -> Digest {
    let mut e = Encoder::new();
    e.bytes(stream_prime).bytes(list_prime).bytes(sel);
    tagged_digest(RELAXED_TAG, e.as_bytes())
}

/// `H("slip.relaxed.frame.v1", lp(stream') ‖ lp(list'))`
/// (`spec/digest.md` §8).
pub fn frame_digest(stream_prime: &[u8], list_prime: &[u8]) -> Digest {
    let mut e = Encoder::new();
    e.bytes(stream_prime).bytes(list_prime);
    tagged_digest(RELAXED_FRAME_TAG, e.as_bytes())
}

/// The frame of a unit with these `sites`: `frame`, and where a site has a
/// [`CallForm`], `H("slip.relaxed.call.v1", frame ‖ each spelling)`, since
/// `stream'` has none of the form.
pub fn frame_with_forms(frame: Digest, sites: &[RelaxedSite]) -> Digest {
    let mut forms = sites.iter().filter_map(|s| s.call).peekable();
    if forms.peek().is_none() {
        return frame;
    }
    let mut e = Encoder::new();
    e.digest(&frame);
    for form in forms {
        e.digest(&form.spelling);
    }
    tagged_digest(RELAXED_CALL_TAG, e.as_bytes())
}

/// [`CallForm::spelling`]: the parts of the strict stream that say the form, in
/// order.
pub fn spelling_digest<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> Digest {
    let mut e = Encoder::new();
    for part in parts {
        e.bytes(part);
    }
    tagged_digest(RELAXED_CALL_TAG, e.as_bytes())
}

/// [`CallPicks::rows`] of the encoded selection rows of one site.
pub fn picks_digest(rows: &[u8]) -> Digest {
    tagged_digest(RELAXED_CALL_TAG, rows)
}

/// `H("slip.relaxed.payload.v1", strict_payload)` (`spec/digest.md` §8).
pub fn payload_digest(strict_payload: &[u8]) -> Digest {
    tagged_digest(RELAXED_PAYLOAD_TAG, strict_payload)
}

/// `H("slip.relaxed.text.v1", bytes)`: the value of a string literal without
/// its terminator (`spec/model.md` §8.11).
pub fn text_digest(bytes: &[u8]) -> Digest {
    tagged_digest(RELAXED_TEXT_TAG, bytes)
}

/// Recomputes a set site's [`payload_digest`] from its elements:
/// `payload_digest(count ‖ sorted, deduplicated elems.ref_bytes)`, matching
/// `slip_digest`'s `write_refs_sorted` encoding (`spec/digest.md` §8.1;
/// `spec/verify.md` §4 step 2r).
///
/// Returns `None` if `elems` contains duplicate `ref_bytes`.
pub fn set_payload_digest_checked(elems: &[SetElem]) -> Option<Digest> {
    let mut refs: Vec<&[u8]> = elems.iter().map(|e| e.ref_bytes.as_slice()).collect();
    refs.sort_unstable();
    if refs.windows(2).any(|w| w[0] == w[1]) {
        return None;
    }
    let mut e = Encoder::new();
    e.count(refs.len());
    for r in refs {
        for &b in r {
            e.u8(b);
        }
    }
    Some(payload_digest(e.as_bytes()))
}

/// Convenience wrapper over [`set_payload_digest_checked`] for deduplicated sets.
pub fn set_payload_digest(elems: &[SetElem]) -> Digest {
    let mut refs: Vec<&[u8]> = elems.iter().map(|e| e.ref_bytes.as_slice()).collect();
    refs.sort_unstable();
    refs.dedup();
    let mut e = Encoder::new();
    e.count(refs.len());
    for r in refs {
        for &b in r {
            e.u8(b);
        }
    }
    payload_digest(e.as_bytes())
}

/// `H("slip.relaxed.pattern.v1", class, key, frame, count, (pre, post)*)`
/// (`spec/model.md` §8, `spec/verify.md` §4 step 2r): groups accepted pairs
/// across observers by their non-site bytes and both sides' set payloads,
/// excluding per-observer selection rows (`sel`).
pub fn pattern_digest(
    class: GroupClass,
    key: &Digest,
    frame: &Digest,
    set_payloads: &[(Digest, Digest)],
) -> Digest {
    let mut e = Encoder::new();
    e.uv(class as u64).digest(key).digest(frame).count(set_payloads.len());
    for (pre, post) in set_payloads {
        e.digest(pre).digest(post);
    }
    tagged_digest(RELAXED_PATTERN_TAG, e.as_bytes())
}

/// A member of a class instance whose key is its content: a `static_assert`, a
/// friend, a `consteval` block (`spec/digest.md` §3.3; WP-908).
///
/// Another function selected in it gives another key, which has no counterpart to
/// compare; the class says what it belongs with. The walk gives one per such unit
/// (`slip_digest::Output::contents`), sorted. Part of no digest and of no shard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemberContent {
    /// The key of the class.
    pub class: Digest,
    /// The key of the member.
    pub key: Digest,
}

/// A unit of a successful substitution, and the digest of the same stream without the
/// candidates that the substitution tried and dropped (WP-937).
///
/// Two units of one key that differ, whose `kept` are equal, differ only in what was
/// tried. The walk gives one per such unit (`slip_digest::Output::kept_parts`), sorted.
/// Part of no digest and of no shard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeptPart {
    /// The unit's key.
    pub key: Digest,
    /// The unit's strict digest.
    pub digest: Digest,
    /// The digest of what the substitution keeps.
    pub kept: Digest,
}

/// What one failed substitution attempt's selection places prove
/// (`spec/verify.md` §4 step 3, "A failed substitution attempt"; WP-345).
///
/// The walk gives one per attempt unit it wrote (`slip_digest::Output::attempts`),
/// sorted by `(key, digest)`. It is part of no digest and of no shard: the
/// comparison reads it in the job that walked both images.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttemptFeed {
    /// The attempt unit's key.
    pub key: Digest,
    /// The attempt unit's strict digest.
    pub digest: Digest,
    /// The keys of every unit of each entity that holds one of the
    /// attempt's selection places, strictly ascending: the units whose
    /// equality in both images shows the selection the attempt fed
    /// unchanged. `Err` names why the places prove nothing.
    pub holders: Result<Vec<Digest>, &'static str>,
    /// The keys of the units of the substitutions the attempt was made in,
    /// strictly ascending: one per `Subst` place Kiln links the attempt to
    /// (Kiln §18.14.12, `subst:<outer key>`; WP-391). The attempt is the
    /// same in both images when each of these is (`spec/verify.md` §4
    /// step 3). Empty when `holders` is `Err`.
    pub outers: Vec<Digest>,
}
