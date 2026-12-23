//! The `verdict` section of a verify shard (`spec/verify.md` §6): what the
//! comparison of one observer's pre- and post-image digests found.
//!
//! Plain data. The binary and JSON forms are implemented in `formats`.

use crate::Digest;

/// The outcome of comparing one observer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VerdictKind {
    Verified = 0,
    Mismatch = 1,
    Unverifiable = 2,
}

/// What a finding says about a unit. The derived order is that of the
/// kinds' numbers in the format, not the order of findings: findings are
/// ordered by [`FindingKind::rank`] (`spec/verify.md` §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FindingKind {
    /// In both images with different digests.
    Changed = 0,
    /// In the pre-image only.
    Removed = 1,
    /// In the post-image only.
    Added = 2,
    /// Flagged indeterminate in either image.
    Indeterminate = 3,
    /// A derived unit both images have, with different digests.
    DerivedChanged = 4,
    /// A derived unit both images have, indeterminate in either.
    DerivedIndeterminate = 5,
    /// A derived unit marked emitted unreferenced in the pre-image only
    /// (`spec/verify.md` §4 step 3; WP-155).
    DerivedOnlyPre = 6,
    /// A derived unit marked emitted unreferenced in the post-image only.
    DerivedOnlyPost = 7,
}

impl FindingKind {
    /// The place of the kind in the order of findings (`spec/verify.md` §6):
    /// `changed` 0, `removed` 1, `added` 2, `derived_changed` 3,
    /// `derived_only_pre` 4, `derived_only_post` 5, `indeterminate` 6,
    /// `derived_indeterminate` 7. Not the kind's number in the format.
    pub fn rank(self) -> u8 {
        match self {
            FindingKind::Changed => 0,
            FindingKind::Removed => 1,
            FindingKind::Added => 2,
            FindingKind::DerivedChanged => 3,
            FindingKind::DerivedOnlyPre => 4,
            FindingKind::DerivedOnlyPost => 5,
            FindingKind::Indeterminate => 6,
            FindingKind::DerivedIndeterminate => 7,
        }
    }
}

/// Kiln's expansion offset and the buffer in which it is meaningful.
/// The subject path is the enclosing site's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourcePoint {
    /// End of a file-spelled using-directive, from Kiln's semicolon.
    /// The flag says this image names only the moved part of the nominee.
    pub directive: Option<(u64, bool)>,
    pub offset: u64,
    pub buffer: crate::overlay::Content,
}

/// A place in one image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Site {
    /// Temporary ladder evidence carried separately from the stable SHRD
    /// display fields. Absent on ordinary verdicts and bare shard reads.
    pub source: Option<SourcePoint>,
    /// Subject path; empty if unknown.
    pub file: Vec<u8>,
    /// 1-based; 0 with `column` 0 if the node has no location.
    pub line: u64,
    pub column: u64,
    /// The node's kind, by name.
    pub node: String,
    /// The differing field, rendered.
    pub what: String,
}

/// Where two streams first differ (`spec/verify.md` §6.1). The display
/// coordinates never drive a verdict. The migration judge uses only a
/// separately bound source point to attribute an existing refutation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Where {
    pub pre: Site,
    pub post: Site,
}

/// One difference between the two images.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub kind: FindingKind,
    /// Absent only for an `Indeterminate` finding that could not be named.
    pub key: Option<Digest>,
    /// The group's file (the pre-image's group if there is one); empty if unknown.
    pub file: Vec<u8>,
    /// The unit's digest in each image.
    pub pre: Option<Digest>,
    pub post: Option<Digest>,
    /// The entity as a person would write it; for the report only.
    pub name: String,
    pub location: Option<Where>,
}

/// The `verdict` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub kind: VerdictKind,
    /// Content id of the pre shard compared against; all zero if there was none.
    pub pre: Digest,
    /// `rules_id` of the declared changes the post-image was digested with.
    pub rules: Digest,
    /// For `Unverifiable`; else empty.
    pub reason: String,
    /// Derived keys only one image has.
    pub only_pre: u64,
    pub only_post: u64,
    /// Exemptions that prevented a finding; sorted, no two equal.
    pub used: Vec<Digest>,
    /// The number of findings, of which `findings` holds the first ones.
    pub total: u64,
    /// Ordered by `(rank, file, key)`, the rank of [`FindingKind::rank`].
    pub findings: Vec<Finding>,
}

/// Section 49 (`by_outcome`) of a verify shard (`spec/verify.md` §4
/// step 5, §7.1; `spec/model.md` §8; WP-342): the observer is
/// `verified-by-outcome`, and what was waived. Present only with a
/// `mismatch` verdict whose findings are all waived. A tier beside
/// `verified`, never part of it: the verdict stays `mismatch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByOutcome {
    /// The waived keys: every finding of the verdict, so `Verdict::total`.
    pub keys: u64,
    /// The waived keys by cause and Kiln key kind: a key counts once
    /// under each of its causes. Strictly ascending by `(cause, kind)`.
    pub waived: Vec<Waived>,
    /// The templates with the most waived keys, at most
    /// [`ByOutcome::TEMPLATES_MAX`], by keys descending and then name.
    pub templates: Vec<WaivedTemplate>,
    /// How many templates with a waived key are not listed; 0 unless
    /// `templates` is full.
    pub templates_more: u64,
    /// R1's cleared pairs, strictly ascending by removed key. Every
    /// post-image occurrence is listed, independently of the findings cap.
    pub nominations: Vec<ClearedNomination>,
}

/// The two finding keys for a dropped nomination and all its occurrences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearedNomination {
    pub removed: Digest,
    pub added: Digest,
    /// Nonempty, ascending. Repeated inclusions can have the same site.
    pub sites: Vec<DirectiveSite>,
}

/// A written directive with an exact, empty Kiln witness list.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DirectiveSite {
    /// Post-image subject path and physical location, one-based.
    pub file: Vec<u8>,
    pub line: u64,
    pub column: u64,
}

impl ByOutcome {
    /// The most templates a section lists.
    pub const TEMPLATES_MAX: usize = 16;
}

/// Waived keys of one cause and one Kiln key kind ([`ByOutcome::waived`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Waived {
    /// The cause, as the walk names it (`substitution/unaccounted`, …).
    pub cause: String,
    /// Kiln's key kind (`partial_match`, `deduction`, …), or `sentinel`.
    pub kind: String,
    pub keys: u64,
}

/// Waived keys of one template ([`ByOutcome::templates`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaivedTemplate {
    /// The template substituted into, as a person would write it.
    pub name: String,
    pub keys: u64,
}

/// Section 66 (`causes`, ignorable) of a verify shard (`spec/verify.md`
/// §4 step 5 "Causes", §7.1; `spec/model.md` §8): the cause of each
/// listed indeterminate finding, and, when the tier of step 5 refused the
/// observer, what each rule did not waive. Informational: no verdict and
/// no state reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Causes {
    /// The causes `findings` names, strictly ascending, each 1 to 4096
    /// bytes and named by some entry of `findings`.
    pub names: Vec<String>,
    /// One entry per listed `indeterminate` or `derived_indeterminate`
    /// finding whose key a walk has indeterminate, strictly ascending by
    /// `finding`.
    pub findings: Vec<FindingCause>,
    /// When the tier refused: per rule, cause and kind, how many keys the
    /// rule did not waive. Strictly ascending by `(rule, cause, kind)`.
    pub not_waived: Vec<NotWaived>,
}

impl Causes {
    /// The rules a [`NotWaived`] names, ascending: the outcome rules and
    /// `inputs` (findings and walks that disagree).
    pub const RULES: [&'static str; 6] = ["inputs", "r1", "r2", "r3", "r4", "r5"];
}

/// Section 67 (`blame`, ignorable) of a verify shard (`spec/verify.md`
/// §4 step 5 "Blame", §7.1; `spec/model.md` §8; WP-287): for each listed
/// determinate finding the first field of its unit's stream where the two
/// images differ, for each listed attempt the rule of §4 step 3 left the
/// reason, and the classes of all the verdict's determinate findings.
/// Informational: no verdict and no state reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blame {
    /// Section 69, separate on the wire so older readers still read
    /// section 67. Strictly ascending by finding, a subset of reasons.
    pub attempts: Vec<AttemptBlame>,
    /// The fields and reasons `fields` and `reasons` name, strictly
    /// ascending, each 1 to 4096 bytes and named by some entry.
    pub names: Vec<String>,
    /// One entry per listed determinate finding with a key, strictly
    /// ascending by `finding`: its field.
    pub fields: Vec<FindingName>,
    /// One entry per listed `derived_changed` finding that is a failed
    /// attempt the rule of §4 step 3 did not prove, strictly ascending by
    /// `finding`: why.
    pub reasons: Vec<FindingName>,
    /// Per class (`<kind> <reason or field>`), how many of the verdict's
    /// determinate findings, listed or not, have it. Strictly ascending by
    /// `class`; not empty.
    pub classes: Vec<BlameClass>,
}

/// The first failed holder or outer check of a listed attempt (WP-493).
/// Exactly one key is present. Place and feed errors have no such row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptBlame {
    pub finding: u64,
    pub holder: Option<Digest>,
    pub outer: Option<Digest>,
}

/// One listed finding and a name ([`Blame::fields`], [`Blame::reasons`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FindingName {
    /// The finding, an index into the verdict's `findings`.
    pub finding: u64,
    /// An index into [`Blame::names`].
    pub name: u64,
}

/// How many determinate findings have one class ([`Blame::classes`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlameClass {
    /// The finding kind, a space, and the reason if the finding is an
    /// attempt left unproven, else the field; 1 to 4096 bytes.
    pub class: String,
    /// Not 0.
    pub keys: u64,
}

/// The cause of one listed finding ([`Causes::findings`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FindingCause {
    /// The finding, an index into the verdict's `findings`.
    pub finding: u64,
    /// Its cause, an index into [`Causes::names`].
    pub cause: u64,
}

/// What one outcome rule did not waive ([`Causes::not_waived`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NotWaived {
    /// One of [`Causes::RULES`].
    pub rule: String,
    /// The cause as the walk prints it, or what stands for one
    /// (`spec/verify.md` §4 step 5 "What was not waived").
    pub cause: String,
    /// What the cause sits on: a finding kind, key kinds, Kiln's key
    /// kind word, or an image side.
    pub kind: String,
    /// How many findings (keys) it holds back; not 0.
    pub keys: u64,
}

/// Which image holds an unmarked one-sided derived key counted by
/// `spec/verify.md` §4 step 3 (`Verdict::only_pre` / `Verdict::only_post`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OneSidedSide {
    /// In the pre-image only (`Verdict::only_pre`).
    Pre = 0,
    /// In the post-image only (`Verdict::only_post`).
    Post = 1,
}

impl OneSidedSide {
    /// Its name in JSON and text reports.
    pub fn name(self) -> &'static str {
        match self {
            OneSidedSide::Pre => "only_pre",
            OneSidedSide::Post => "only_post",
        }
    }
}

/// One unmarked one-sided derived key counted by `spec/verify.md` §4 step 3
/// (`Verdict::only_pre` / `Verdict::only_post`). Report-only: never affects
/// a verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneSidedDerived {
    /// Which image has the unit.
    pub side: OneSidedSide,
    /// The derived unit's key.
    pub key: Digest,
    /// The unit's group file (subject path); empty if unknown.
    pub file: Vec<u8>,
    /// The entity as a person would write it; empty if not located.
    pub name: String,
    /// First mark's file in the image that has the unit; empty if unknown.
    pub site_file: Vec<u8>,
    /// 1-based line; 0 with `column` 0 if the unit has no location.
    pub line: u64,
    pub column: u64,
}

/// The changed string literals of one declaration whose row the comparison
/// does not decide (`spec/verify.md` §4.4). Identified by `(key, file)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedStrings {
    /// The unit's key.
    pub key: Digest,
    /// The unit's group file (subject path).
    pub file: Vec<u8>,
    /// The entity as a person would write it.
    pub name: String,
    /// How many of its string literals changed; not 0.
    pub count: u64,
}

/// A declaration that may hold a changed string literal of this reader which
/// no record of the front end places in a declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownStrings {
    /// The unit's key.
    pub key: Digest,
    /// The declaration's group file.
    pub file: Vec<u8>,
    /// Why its row is indeterminate, the first cause first; not empty.
    pub causes: Vec<String>,
}

/// Section 71 (`strings`, ignorable) of a verify shard: what the comparison
/// cannot say of the string literals the image changes. The literals of
/// declarations it does decide are the accepted differences of section 45.
/// Report-only: never affects a verdict.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Strings {
    /// Ordered strictly ascending by `(key, file)`.
    pub named: Vec<ChangedStrings>,
    /// Ordered strictly ascending by `key`: an upper bound, not a finding
    /// about each declaration.
    pub unknown: Vec<UnknownStrings>,
}

/// Section 68 (`one_sided_derived`, ignorable) of a verify shard: the first
/// listed unmarked one-sided derived keys counted in `Verdict::only_pre` and
/// `Verdict::only_post`. Present only on an `ok` verify shard with a
/// `Verified` or `Mismatch` verdict when at least one entry is recorded.
/// Report-only: never affects a verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneSidedDerivedSection {
    /// Ordered strictly ascending by `(side, file, key)`.
    pub entries: Vec<OneSidedDerived>,
}
