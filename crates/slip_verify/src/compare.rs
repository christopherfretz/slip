//! The comparison of two digests under declared exemptions
//! (`spec/verify.md` §3, §4, §4.1) and the `Verdict` it gives (§6).
//!
//! Pure functions over `slip_model::digests` and `slip_model::verdict`.
//! This is trusted base: every rule below is a sentence of §4, and the
//! preconditions on its inputs are those of §4.2.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use slip_model::Digest;
use slip_model::declared::Declared;
use slip_model::digests::{
    self, Alternate, Digests, Group, GroupClass, Unit, group_digest, tu_alt_digest, tu_digest,
};
use slip_model::keys::Key;
use slip_model::names::NamesEntry;
use slip_model::relaxed::{
    Accepted, AttemptFeed, CHANGED_EXPOSED, CHANGED_MAIN_FILE, CHANGED_OWNED, CHANGED_STRING,
    ChangedSite, KeptPart, MemberContent, RelaxedSite, RelaxedUnit, SCOPED_ENCLOSING,
    SCOPED_EXISTING, SCOPED_NON_MOVING, SCOPED_RULE, SCOPED_STAYER, SiteKind, pattern_digest,
    set_payload_digest_checked,
};
use slip_model::transform::Ownership;
use slip_model::verdict::{
    Finding, FindingKind, OneSidedDerived, OneSidedSide, Verdict, VerdictKind,
};

/// Longest `Verdict::reason`, in bytes (`spec/verify.md` §6, `spec/model.md` §8).
pub const REASON_MAX: usize = 4096;

/// The reason written when `unverifiable` is given an empty one: an
/// `unverifiable` verdict always says why.
pub const NO_REASON: &str = "no reason given";

// ---------------------------------------------------------------------------
// Exemptions (§2.2)

/// The exemption lists of the declared changes (§2, §2.2), by mapped key.
/// Each list is strictly ascending; a key may be in more than one list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exemptions {
    /// Site keys must reach the holed comparison even when a separate
    /// relaxation could otherwise consume a changed finding.
    sites: Vec<Digest>,
    changed: Vec<Digest>,
    created: Vec<Digest>,
    removed: Vec<Digest>,
}

impl Exemptions {
    /// No exemption: the claim is plain equality (§2).
    pub fn none() -> Exemptions {
        Exemptions::default()
    }

    /// Fails if a list is not strictly ascending (unsorted, or two equal).
    pub fn new(
        changed: Vec<Digest>,
        created: Vec<Digest>,
        removed: Vec<Digest>,
    ) -> Result<Exemptions, String> {
        for (name, list) in [("changed", &changed), ("created", &created), ("removed", &removed)] {
            if let Some(i) = (1..list.len()).find(|&i| list[i - 1] >= list[i]) {
                return Err(format!("exemptions `{name}` are not strictly ascending at index {i}"));
            }
        }
        Ok(Exemptions { changed, created, removed, sites: Vec::new() })
    }

    /// The exemption lists of `declared` (§2.2), which are already
    /// strictly ascending. Its rules are not exemptions: they are applied
    /// by the walk of the post-image (§2.1).
    pub fn from_declared(declared: &Declared) -> Exemptions {
        Exemptions {
            sites: if declared.site_scoped() { declared.changed().to_vec() } else { Vec::new() },
            changed: if declared.site_scoped() { Vec::new() } else { declared.changed().to_vec() },
            created: declared.created().to_vec(),
            removed: declared.removed().to_vec(),
        }
    }

    pub fn changed(&self) -> &[Digest] {
        &self.changed
    }

    pub fn created(&self) -> &[Digest] {
        &self.created
    }

    pub fn removed(&self) -> &[Digest] {
        &self.removed
    }

    /// The list that may prevent a finding of `kind`, if any (§4 step 2).
    /// Only `changed`, `removed` and `added` can be prevented.
    fn list_for(&self, kind: FindingKind) -> Option<&[Digest]> {
        match kind {
            FindingKind::Changed => Some(&self.changed),
            FindingKind::Removed => Some(&self.removed),
            FindingKind::Added => Some(&self.created),
            FindingKind::Indeterminate
            | FindingKind::DerivedChanged
            | FindingKind::DerivedOnlyPre
            | FindingKind::DerivedOnlyPost
            | FindingKind::DerivedIndeterminate
            | FindingKind::SideEffectUnplaced => None,
        }
    }
}

// ---------------------------------------------------------------------------
// §3 "Shards"

/// Why `pre` and `post` cannot be compared, if they cannot: each must have
/// the scheme this build implements (`digests::SCHEME`, §3), its groups
/// strictly ascending by `(class, file)` and its `tu` equal to
/// `tu_digest(groups)` (`digest.md` §11), since §4.1 step 1 trusts `tu`.
pub fn comparable(pre: &Digests, post: &Digests) -> Result<(), String> {
    for (image, d) in [("pre", pre), ("post", post)] {
        if d.scheme != digests::SCHEME {
            return Err(format!(
                "the {image}-image digests have scheme {}; this build implements scheme {}",
                d.scheme,
                digests::SCHEME
            ));
        }
    }
    for (image, d) in [("pre", pre), ("post", post)] {
        if let Some(i) = (1..d.groups.len())
            .find(|&i| group_id(&d.groups[i - 1]).cmp(&group_id(&d.groups[i])) != Ordering::Less)
        {
            return Err(format!(
                "the {image}-image groups are not strictly ascending by (class, file) at index {i}"
            ));
        }
        if d.tu != tu_digest(&d.groups) {
            return Err(format!("the {image}-image tu digest is not the digest of its groups"));
        }
        if let Some(alt) = &d.alt {
            if let Some(i) = (1..alt.groups.len()).find(|&i| {
                (alt.groups[i - 1].class, &alt.groups[i - 1].file)
                    >= (alt.groups[i].class, &alt.groups[i].file)
            }) {
                return Err(format!(
                    "the {image}-image alternate groups are not strictly ascending by (class, file) at index {i}"
                ));
            }
            for ag in &alt.groups {
                let Ok(gi) = d
                    .groups
                    .binary_search_by(|g| (g.class, g.file.as_slice()).cmp(&(ag.class, &ag.file)))
                else {
                    return Err(format!(
                        "the {image}-image alternate group names a group not in groups"
                    ));
                };
                if d.groups[gi].indeterminate > 0 {
                    return Err(format!(
                        "the {image}-image alternate group has an indeterminate unit"
                    ));
                }
            }
            if alt.tu != tu_alt_digest(&d.groups, &alt.groups) {
                return Err(format!(
                    "the {image}-image alternate tu digest is not the alternate digest of its groups"
                ));
            }
        }
    }
    Ok(())
}

fn group_id(g: &Group) -> (GroupClass, &[u8]) {
    (g.class, &g.file)
}

// ---------------------------------------------------------------------------
// §4.1: group sums

/// §4.1 step 1 and the definition of `G`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtSums {
    /// No group in either image has an indeterminate unit, and every group
    /// matches by written sum or (via `post.alt`) by alternate sum (including
    /// the fast path `pre.tu == post.tu` or `pre.tu == post.alt.tu`): the
    /// observer is verified (§4.1 step 1).
    Equal,
    /// `G` (§4.1 step 2): the non-empty set of groups, by `(class, file)`,
    /// whose sum is not the same in both images (nor equal by alternate sum
    /// for a single determinate group on each side), a group in one image
    /// only included, and every group of either image with an indeterminate
    /// unit; ascending, no two equal. Returned also when the `tu` digests are
    /// equal and some group is indeterminate.
    Differing(Vec<(GroupClass, Vec<u8>)>),
}

/// Compares group sums. Trusts `tu` and `alt.tu` (which `comparable` checks),
/// and does not rely on `groups` being sorted: an id is in `Differing` when
/// its sums `(count, indeterminate, digest)` in one image are not those in
/// the other (and, for a single determinate group on each side, the
/// post-image's alternate sum does not equal the pre-image's sum), so an id
/// given twice in one image only is reported (and `compare_groups` rejects
/// the duplicate) rather than hidden; and when a group of that id in either
/// image has `indeterminate > 0`. When no group remains (every group is
/// determinate and matches by written sum or by alternate sum), returns
/// `AtSums::Equal` (§4.1 step 1).
pub fn at_sums(pre: &Digests, post: &Digests) -> AtSums {
    let flagged = |d: &Digests| d.groups.iter().any(|g| g.indeterminate > 0);
    if !flagged(pre)
        && !flagged(post)
        && (pre.tu == post.tu || post.alt.as_ref().is_some_and(|a| pre.tu == a.tu))
    {
        return AtSums::Equal;
    }
    let alt_groups = post.alt.as_ref().map_or(&[][..], |a| a.groups.as_slice());
    let (before, after) = (by_sum(pre), by_sum(post));
    let mut out: Vec<(GroupClass, Vec<u8>)> = Vec::new();
    runs(
        &before,
        &after,
        |g| group_id(g),
        |(class, file), here, there| {
            let indeterminate = here.iter().chain(there).any(|g| g.indeterminate > 0);
            if indeterminate {
                out.push((class, file.to_vec()));
                return;
            }
            let sum = |g: &&Group| (g.count, g.indeterminate, g.digest);
            let differs = !here.iter().map(sum).eq(there.iter().map(sum));
            if !differs {
                return;
            }
            let alt_equal = matches!((here, there), ([p], [_]) if alt_groups
            .binary_search_by(|a| (a.class, a.file.as_slice()).cmp(&(class, file)))
            .ok()
            .is_some_and(|i| {
                let a = &alt_groups[i];
                (a.count, 0, a.digest) == (p.count, p.indeterminate, p.digest)
            }));
            if !alt_equal {
                out.push((class, file.to_vec()));
            }
        },
    );
    if out.is_empty() {
        return AtSums::Equal;
    }
    debug_assert!(!out.is_empty());
    AtSums::Differing(out)
}

/// The groups of `d`, sorted by `(class, file)` and then by sum.
fn by_sum(d: &Digests) -> Vec<&Group> {
    let mut v: Vec<&Group> = d.groups.iter().collect();
    v.sort_unstable_by(|a, b| {
        (a.class, &a.file, a.count, a.indeterminate, a.digest).cmp(&(
            b.class,
            &b.file,
            b.count,
            b.indeterminate,
            b.digest,
        ))
    });
    v
}

/// Walks two lists sorted by `id` and calls `f` once per id in either,
/// with the run of that id in each (either run may be empty, not both).
/// Linear in the lengths of the lists.
fn runs<'t, T, K: Ord>(
    before: &'t [T],
    after: &'t [T],
    id: impl Fn(&'t T) -> K,
    mut f: impl FnMut(K, &'t [T], &'t [T]),
) {
    let (mut at_before, mut at_after) = (0, 0);
    loop {
        let next = match (before.get(at_before), after.get(at_after)) {
            (Some(x), Some(y)) => std::cmp::min(id(x), id(y)),
            (Some(x), None) => id(x),
            (None, Some(y)) => id(y),
            (None, None) => return,
        };
        let start_before = at_before;
        while before.get(at_before).is_some_and(|x| id(x) == next) {
            at_before += 1;
        }
        let start_after = at_after;
        while after.get(at_after).is_some_and(|y| id(y) == next) {
            at_after += 1;
        }
        f(next, &before[start_before..at_before], &after[start_after..at_after]);
    }
}

// ---------------------------------------------------------------------------
// §4: the comparison

/// Counters of step 2r (`spec/verify.md` §7.2, `m4-trusted-base-gaps.md` §1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RelaxedStats {
    /// `verify.relaxed.accepted`: pairs accepted by step 2r.
    pub accepted: u64,
    /// `verify.relaxed.patterns`: accepted pairs with at least one changed set site.
    pub patterns: u64,
    /// `verify.relaxed.strings`: accepted pairs with at least one changed string site.
    pub strings: u64,
    /// Changed string sites accepted on Kiln's deferred pattern proof.
    pub deferred_strings: u64,
    /// Of those, how many had no concrete holder in this command.
    pub unwitnessed_strings: u64,
    /// `verify.relaxed.refused`: pairs where both units had a `RelaxedUnit` yet
    /// step 2r did not accept them. The sum of `sets_only`, `refused_digest`,
    /// `refused_keep` and `refused_site`.
    pub refused: u64,
    /// `verify.relaxed.sets_only`: `changed` rows that only the classes of the
    /// elements refuse ([`Comparison::sets_only`]; WP-875).
    pub sets_only: u64,
    /// `verify.relaxed.gained`: of those, the ones where a set that only the
    /// classes refuse has an element that the pre-image's has not.
    pub gained: u64,
    /// `verify.relaxed.lost`: the ones where such a set lacks one.
    pub lost: u64,
    /// `verify.relaxed.assertion_pairs`: assertions under two keys that are one
    /// row ([`Comparison::assertion_pairs`]; WP-877).
    pub assertion_pairs: u64,
    /// `verify.relaxed.assertion_pairs_refused.alike`: classes of which a
    /// differing member site has a relaxed digest that another member site has.
    pub pairs_refused_alike: u64,
    /// `verify.relaxed.assertion_pairs_refused.units`: those of which the two
    /// assertions are not one unit each, each in its own image only.
    pub pairs_refused_units: u64,
    /// `verify.relaxed.assertion_pairs_refused.operands`: those of which the
    /// operand units of the two differ.
    pub pairs_refused_operands: u64,
    /// `verify.relaxed.assertion_pairs_refused.step`: those of which the two
    /// differ in more than what their unresolved lookups could find.
    pub pairs_refused_step: u64,
    /// `verify.relaxed.refused.no_unit`: pairs of one unit each where an image
    /// has no `RelaxedUnit` for the pair, if one of them has any. Not in `refused`.
    pub refused_no_unit: u64,
    /// `verify.relaxed.refused.digest`: pairs with unequal relaxed digests or
    /// numbers of sites.
    pub refused_digest: u64,
    /// `verify.relaxed.refused.keep`: pairs whose first refused site is a set
    /// that has to stay as it is.
    pub refused_keep: u64,
    /// `verify.relaxed.refused.site`: pairs whose first refused site is another
    /// one, and derived pairs that only the classes refuse.
    pub refused_site: u64,
    /// `verify.relaxed.attempts_accepted`: keys of failed substitution
    /// attempts that differ and whose selection places' units are equal
    /// in both images or accepted pairs (§4 step 3; WP-345).
    pub attempts_accepted: u64,
    /// `verify.relaxed.attempts_unproven`: keys of failed substitution
    /// attempts that differ and that step 3 keeps as a finding because
    /// their places prove nothing or a unit of them differs (WP-345).
    pub attempts_unproven: u64,
    /// `verify.relaxed.found_differs`: derived rows of which something
    /// that was found may differ ([`Comparison::found_differs`]; WP-908).
    pub found_differs: u64,
}

/// Inputs to step 2r (`spec/verify.md` §4 step 2r; `m4-trusted-base-gaps.md` §1.2).
pub struct RelaxedContext<'a> {
    /// Pre-image `RelaxedUnit`s.
    pub pre: &'a [RelaxedUnit],
    /// Post-image `RelaxedUnit`s.
    pub post: &'a [RelaxedUnit],
    /// Pre-image alternates (WP-187 N-b: ensures "neither image has an
    /// alternate for k" holds even if a pre-image carries alternates).
    pub pre_alternates: &'a [Alternate],
    /// Whether `Declared.rules` contains at least one namespace rule (§5.1).
    /// Without one, no set site passes: string sites alone are compared
    /// relaxed (WP-285). Step 3 decides a failed attempt with or without
    /// one (WP-289).
    pub has_namespace_rule: bool,
    /// Whether a namespace rule was used in this observer (`rule_use` count > 0; §3.3).
    pub namespace_rule_used: bool,
    /// Owned files, supplied only when the closed-world premise can apply.
    pub closed_world: Option<&'a Ownership>,
    /// Whether a string site's claim index holds in both parses of this observer (§4.3).
    pub claim_holds: &'a dyn Fn(u64) -> bool,
    /// What the pre-image's failed attempts' selection places prove,
    /// sorted by `(key, digest)` (§4 step 3; WP-345).
    pub pre_attempts: &'a [AttemptFeed],
    /// The same for the post-image.
    pub post_attempts: &'a [AttemptFeed],
}

impl fmt::Debug for RelaxedContext<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelaxedContext")
            .field("pre", &self.pre.len())
            .field("post", &self.post.len())
            .field("has_namespace_rule", &self.has_namespace_rule)
            .field("namespace_rule_used", &self.namespace_rule_used)
            .finish_non_exhaustive()
    }
}

/// A `static_assert` whose key is another one in the post-image, because of the
/// sets in its condition alone (`spec/verify.md` §4 step 2r; WP-877).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssertionPair {
    /// The key of the `removed` finding.
    pub gone: Digest,
    /// The key of the `added` finding.
    pub new: Digest,
    /// The class that lists it, whose key is one of [`Comparison::sets_only`].
    pub class: Digest,
}

/// The outcome of §4 over the groups given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    /// Every finding, ordered by `(rank, file, key)` (§6, `FindingKind::rank`).
    pub findings: Vec<Finding>,
    /// Derived keys only the pre-image has (§4 step 3).
    pub only_pre: u64,
    /// Derived keys only the post-image has.
    pub only_post: u64,
    /// Unmarked one-sided derived keys counted in `only_pre` / `only_post`,
    /// strictly ascending by `(side, file, key)`. Report-only: [`verdict`]
    /// does not change its `VerdictKind` for them.
    pub one_sided_derived: Vec<OneSidedDerived>,
    /// Exemptions that prevented a finding; ascending, no two equal.
    pub used: Vec<Digest>,
    /// The `derived_changed` findings of step 3 that are an operand unit
    /// on one side only whose parent is not on that side only (WP-156 fix
    /// round 5): `verify.derived.operands_one_sided`.
    pub operands_one_sided: u64,
    /// The keys of the notes `names_changed` (§4.4, WP-112): ascending,
    /// no two equal. [`compare_groups`] leaves it empty (it sees no names
    /// digest); the caller sets it from [`names_changed`]. Not a finding:
    /// [`verdict`] does not read it.
    pub notes: Vec<Digest>,
    /// Pairs accepted by step 2r (`spec/verify.md` §4 step 2r; WP-187),
    /// strictly ascending by `(class, key)`. Not findings: [`verdict`] does
    /// not read them.
    pub accepted: Vec<Accepted>,
    /// The keys of the `changed` findings whose units differ only in what their
    /// unresolved lookups could find (§4 step 2r; WP-875), ascending: step 2r
    /// holds but for the classes of the elements. Each keeps its finding; only
    /// [`crate::outcome::undecided`] reads it, and [`verdict`] does not.
    pub sets_only: Vec<Digest>,
    /// The assertions that a class of `sets_only` lists under two keys (WP-877),
    /// ascending. The findings of all three keys stay.
    pub assertion_pairs: Vec<AssertionPair>,
    /// The keys of the `derived_changed` findings that no record shows to differ
    /// only in what could be found (WP-908), ascending: every one but that of which
    /// only failed substitution attempts differ and that of a pair whose units differ
    /// only in the sets of step 2r, and that of a successful substitution that keeps
    /// the same and tried another candidate ([`KeptPart`], WP-937). And those of the
    /// `derived_indeterminate` findings whose units differ, but in neither of these
    /// two ways alone, and what [`Comparison::found`] adds. Neither [`verdict`] nor [`crate::outcome::undecided`]
    /// reads it: its number is the counter `verify.relaxed.found_differs`, without a
    /// 0 of which no comparison of compiled code accepts the reader.
    pub found_differs: Vec<Digest>,
    /// Counters of step 2r (`spec/verify.md` §7.2).
    pub relaxed_stats: RelaxedStats,
    /// Each differing failed attempt's key that step 3 keeps as a
    /// `derived_changed` finding, with why ([`UNPROVEN_REASONS`], §4 step
    /// 3 "Why an attempt is unproven"; WP-287), ascending by key.
    /// Informational: [`verdict`] does not read it.
    pub unproven: Vec<(Digest, Unproven)>,
    /// The keys whose units are in one image only, each a failed attempt
    /// and one at least indeterminate, and whose attempt decision holds
    /// (§4 step 3, WP-299), ascending: the places prove, the holders are
    /// the same or accepted, the outers are proven. Each keeps its `derived_indeterminate`
    /// finding; only step 5's R4 reads it ([`crate::outcome::by_outcome`]).
    /// [`verdict`] does not read it.
    pub indeterminate_attempts: Vec<Digest>,
    /// The indeterminate findings whose recorded part differs (WP-609): the
    /// key has indeterminate units in both images and each image has a
    /// digest among them that the other has not; or, for a derived key, one
    /// image alone has a unit emitted unreferenced. The publication gate
    /// reads it; [`verdict`] does not.
    pub recorded_part_differs: u64,
}

impl Comparison {
    /// Adds `keys` to [`Comparison::found_differs`] and its counter: a difference
    /// for which there is no finding ([`contents_differ`]).
    pub fn found(&mut self, keys: Vec<Digest>) {
        self.found_differs.extend(keys);
        self.found_differs.sort_unstable();
        self.found_differs.dedup();
        self.relaxed_stats.found_differs = self.found_differs.len() as u64;
    }
}

/// First failed check of an attempt, read only after the decision.
/// Place errors and absent feeds do not identify a blocking key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unproven {
    pub reason: &'static str,
    pub holder: Option<Digest>,
    pub outer: Option<Digest>,
}

impl Unproven {
    fn new(reason: &'static str) -> Self {
        Self { reason, holder: None, outer: None }
    }
}

/// Why a differing failed attempt is kept as a finding: the comparison has
/// no step 2r context, so no attempt is decided (`spec/verify.md` §4 step
/// 3, WP-345). The verify job always gives one (WP-289).
pub const ATTEMPT_NO_CONTEXT: &str = "attempt/no-context";
/// Why: a unit of the key that one image has and the other has not is not
/// a failed attempt (a successful match against a failed one).
pub const ATTEMPT_NOT_ATTEMPT: &str = "attempt/not-attempt";
/// Why: the image that has such a unit gives no feed of it.
pub const ATTEMPT_NO_FEED: &str = "attempt/no-feed";
/// Why: a feed of such a unit has neither a holder nor an outer key.
pub const ATTEMPT_NO_HOLDER: &str = "attempt/no-holder";
/// Why: a holder key has an indeterminate unit in an image.
pub const HOLDER_INDETERMINATE: &str = "holder/indeterminate";
/// Why: a holder key's units differ and step 2r did not accept them.
pub const HOLDER_DIFFERS: &str = "holder/differs";
/// Why: the key's own places prove, and a substitution it was made in is
/// neither the same in both images nor proven (WP-391), or the chain is a
/// cycle.
pub const OUTER_UNPROVEN: &str = "outer/unproven";

/// Every reason [`Comparison::unproven`] can give (`spec/verify.md` §4
/// step 3 "Why an attempt is unproven", WP-287): the walk's own words for
/// places that prove nothing (`slip_digest`'s `AttemptFeed::holders`,
/// WP-345 and WP-391), then the comparison's.
pub const UNPROVEN_REASONS: [&str; 15] = [
    "place/incomplete",
    "place/unswept",
    "place/none",
    "place/no-construct",
    "place/no-selection",
    "place/no-holder-unit",
    "place/no-outer-unit",
    "place/not-selection",
    ATTEMPT_NO_CONTEXT,
    ATTEMPT_NOT_ATTEMPT,
    ATTEMPT_NO_FEED,
    ATTEMPT_NO_HOLDER,
    HOLDER_INDETERMINATE,
    HOLDER_DIFFERS,
    OUTER_UNPROVEN,
];

/// A group given to `compare_groups` that breaks a precondition. `post`
/// says which image it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompareError {
    /// The group has no unit list.
    MissingUnits { class: GroupClass, file: Vec<u8>, post: bool },
    /// The unit list is not strictly ascending by `(key, digest)` (unsorted,
    /// or two units with one key and digest, whatever their flags).
    UnitsNotAscending { class: GroupClass, file: Vec<u8>, post: bool },
    /// A unit has a flag bit other than bit 0 set (`digest.md` §11).
    BadFlags { class: GroupClass, file: Vec<u8>, post: bool },
    /// `count` is not the length of the unit list.
    CountMismatch { class: GroupClass, file: Vec<u8>, post: bool },
    /// `indeterminate` is not the number of units with the indeterminate flag.
    IndeterminateMismatch { class: GroupClass, file: Vec<u8>, post: bool },
    /// `digest` is not `group_digest` of the unit list.
    DigestMismatch { class: GroupClass, file: Vec<u8>, post: bool },
    /// Two groups given for one image have the same `(class, file)`.
    DuplicateGroup { class: GroupClass, file: Vec<u8>, post: bool },
    /// Step 2r (`spec/verify.md` §4): two units with differing strict digests
    /// had equal `relaxed` digests and every site's strict payloads equal
    /// (impossible if the relaxed encoding is one-to-one).
    RelaxedNoSiteDiff { class: GroupClass, key: Digest, file: Vec<u8> },
}

impl fmt::Display for CompareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let CompareError::RelaxedNoSiteDiff { class, key, file } = self {
            return write!(
                f,
                "step 2r: ({}, {:?}) key {key} has equal relaxed digests and no differing site payload although its strict digests differ",
                class_name(*class),
                String::from_utf8_lossy(file)
            );
        }
        let (what, class, file, post) = match self {
            CompareError::MissingUnits { class, file, post } => {
                ("has no unit list", class, file, post)
            }
            CompareError::UnitsNotAscending { class, file, post } => {
                ("has units that are not strictly ascending", class, file, post)
            }
            CompareError::BadFlags { class, file, post } => {
                ("has a unit with a flag other than indeterminate", class, file, post)
            }
            CompareError::CountMismatch { class, file, post } => {
                ("has a count that is not its number of units", class, file, post)
            }
            CompareError::IndeterminateMismatch { class, file, post } => {
                ("has an indeterminate that is not its number of flagged units", class, file, post)
            }
            CompareError::DigestMismatch { class, file, post } => {
                ("has a digest that is not the digest of its units", class, file, post)
            }
            CompareError::DuplicateGroup { class, file, post } => {
                ("is given twice", class, file, post)
            }
            CompareError::RelaxedNoSiteDiff { .. } => unreachable!(),
        };
        let image = if *post { "post" } else { "pre" };
        write!(
            f,
            "the {image}-image group ({}, {:?}) {what}",
            class_name(*class),
            String::from_utf8_lossy(file)
        )
    }
}

impl std::error::Error for CompareError {}

fn class_name(class: GroupClass) -> &'static str {
    match class {
        GroupClass::Declared => "declared",
        GroupClass::Derived => "derived",
        GroupClass::Tu => "tu",
    }
}

/// Checks the preconditions of `compare_groups` for the groups of one
/// image, in the order of `spec/verify.md` §4.2.
fn check_groups(groups: &[&Group], post: bool) -> Result<(), CompareError> {
    let mut ids: Vec<(GroupClass, &[u8])> = groups.iter().map(|g| group_id(g)).collect();
    ids.sort_unstable();
    if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
        return Err(CompareError::DuplicateGroup { class: w[0].0, file: w[0].1.to_vec(), post });
    }
    for g in groups {
        let (class, file) = (g.class, || g.file.clone());
        let Some(units) = &g.units else {
            return Err(CompareError::MissingUnits { class, file: file(), post });
        };
        if units.windows(2).any(|w| (w[0].key, w[0].digest) >= (w[1].key, w[1].digest)) {
            return Err(CompareError::UnitsNotAscending { class, file: file(), post });
        }
        if units.iter().any(|u| !u.flags_allowed(class)) {
            return Err(CompareError::BadFlags { class, file: file(), post });
        }
        if u64::try_from(units.len()).ok() != Some(g.count) {
            return Err(CompareError::CountMismatch { class, file: file(), post });
        }
        let flagged = units.iter().filter(|u| u.is_indeterminate()).count();
        if u64::try_from(flagged).ok() != Some(g.indeterminate) {
            return Err(CompareError::IndeterminateMismatch { class, file: file(), post });
        }
        if group_digest(units) != g.digest {
            return Err(CompareError::DigestMismatch { class, file: file(), post });
        }
    }
    Ok(())
}

/// The unit list of a group `check_groups` accepted.
fn units_of(g: &Group) -> &[Unit] {
    match &g.units {
        Some(units) => units,
        None => unreachable!("compare_groups: a group without units passed check_groups"),
    }
}

/// One occurrence of a unit in the multiset of §3, with its group's id and
/// whether that group's units are the same in both images (§6 `file`).
#[derive(Clone, Copy)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the unit's flag bits and its group's fact, read one at a time"
)]
struct Occ<'a> {
    key: Digest,
    digest: Digest,
    indeterminate: bool,
    /// The unit is marked "emitted unreferenced" (flag bit 1, WP-155).
    emitted: bool,
    /// The unit is an operand unit (flag bit 2, WP-156 fix round 5).
    operand: bool,
    /// The unit records a failed or rejected substitution attempt (WP-318).
    substitution_attempt: bool,
    /// The unit says an instantiation defines a friend (flag bit 4, WP-631).
    injected_friend: bool,
    class: GroupClass,
    file: &'a [u8],
    /// The group's unit list is not the same in both of the images given
    /// (a group given for one image only included).
    differs: bool,
}

/// The declared multiset `D` (declared and `tu` groups) and the derived
/// multiset `V` of one image, each sorted by `(key, digest)`.
#[derive(Default)]
struct Multisets<'a> {
    declared: Vec<Occ<'a>>,
    derived: Vec<Occ<'a>>,
}

impl<'a> Multisets<'a> {
    fn add_units(&mut self, class: GroupClass, file: &'a [u8], units: &[Unit], differs: bool) {
        // §3: declared and `tu` units form D; derived units form V.
        let target = match class {
            GroupClass::Declared | GroupClass::Tu => &mut self.declared,
            GroupClass::Derived => &mut self.derived,
        };
        target.extend(units.iter().map(|u| Occ {
            key: u.key,
            digest: u.digest,
            indeterminate: u.is_indeterminate(),
            emitted: u.is_emitted(),
            operand: u.is_operand(),
            substitution_attempt: u.is_substitution_attempt(),
            injected_friend: u.is_injected_friend(),
            class,
            file,
            differs,
        }));
    }

    fn add(&mut self, g: &'a Group, differs: bool) {
        self.add_units(g.class, &g.file, units_of(g), differs);
    }

    fn sort(&mut self) {
        for v in [&mut self.declared, &mut self.derived] {
            v.sort_unstable_by_key(|o| (o.key, o.digest));
        }
    }
}

/// Step 1a (`spec/verify.md` §4, WP-143) on one declared or `tu` group:
/// `Qg' = (Qg − {a : a ∉ Pg and b ∈ Pg}) ∪ {b : b ∈ Pg}`, each unit once.
/// An indeterminate `a` has no alternate. Order-independent: every decision
/// reads the original `Pg` and `Qg`, and the removed set (`a ∉ Pg`) is
/// disjoint from the added set (`b ∈ Pg`). Both `p_units` and `q_units` are
/// sorted ascending by `(key, digest)`.
pub fn apply_step1a(p_units: &[Unit], q_units: &[Unit], alts: &[Alternate]) -> Vec<Unit> {
    let in_pg =
        |k: Digest, d: Digest| p_units.binary_search_by_key(&(k, d), |u| (u.key, u.digest)).is_ok();
    let active_in_qg = |k: Digest, d: Digest| {
        q_units
            .binary_search_by_key(&(k, d), |u| (u.key, u.digest))
            .ok()
            .is_some_and(|i| !q_units[i].is_indeterminate())
    };
    let mut removed: Vec<(Digest, Digest)> = Vec::new();
    let mut added: Vec<(Digest, Digest)> = Vec::new();
    for a in alts {
        if !active_in_qg(a.written_key, a.written_digest) {
            continue;
        }
        if in_pg(a.alt_key, a.alt_digest) {
            if !in_pg(a.written_key, a.written_digest) {
                removed.push((a.written_key, a.written_digest));
            }
            added.push((a.alt_key, a.alt_digest));
        }
    }
    removed.sort_unstable();
    removed.dedup();
    let mut out: Vec<Unit> = q_units
        .iter()
        .copied()
        .filter(|u| removed.binary_search(&(u.key, u.digest)).is_err())
        .collect();
    for (key, digest) in added {
        out.push(Unit { key, digest, flags: 0 });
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

/// The multisets of both images, with each group paired with the group of
/// the same `(class, file)` in the other image, step 1a applied per group
/// over `alternates` (`spec/verify.md` §4), and `differs` decided after
/// step 1a.
fn multisets<'a>(
    pre: &[&'a Group],
    post: &[&'a Group],
    alternates: &[Alternate],
) -> (Multisets<'a>, Multisets<'a>) {
    let sorted = |groups: &[&'a Group]| {
        let mut v: Vec<&'a Group> = groups.to_vec();
        v.sort_unstable_by(|a, b| group_id(a).cmp(&group_id(b)));
        v
    };
    let (before, after) = (sorted(pre), sorted(post));
    // `alternates` from a valid `Digests` is already sorted by `(class, file)`.
    // Borrow it directly when sorted; sort a local copy only when an unsorted
    // slice is supplied (e.g. order-independence tests).
    let sorted_alts: Option<Vec<Alternate>> =
        (!alternates.windows(2).all(|w| (w[0].class, &w[0].file) <= (w[1].class, &w[1].file)))
            .then(|| {
                let mut v = alternates.to_vec();
                v.sort_unstable_by(|a, b| (a.class, &a.file).cmp(&(b.class, &b.file)));
                v
            });
    let alts: &[Alternate] = sorted_alts.as_deref().unwrap_or(alternates);
    let (mut p, mut q) = (Multisets::default(), Multisets::default());
    runs(
        &before,
        &after,
        |g| group_id(g),
        |(class, file), here, there| {
            let group_alts: &[Alternate] = if class == GroupClass::Derived || alts.is_empty() {
                &[]
            } else {
                let lo = alts.partition_point(|a| (a.class, a.file.as_slice()) < (class, file));
                let hi = lo
                    + alts[lo..].partition_point(|a| (a.class, a.file.as_slice()) == (class, file));
                &alts[lo..hi]
            };
            if let ([x], [y]) = (here, there)
                && !group_alts.is_empty()
            {
                let q_after = apply_step1a(units_of(x), units_of(y), group_alts);
                let differs = !same_units(units_of(x), &q_after);
                p.add(x, differs);
                q.add_units(y.class, &y.file, &q_after, differs);
                return;
            }
            // The mark is part of no digest and no sum (WP-155): a group
            // differs when its units do without it, as its sum does.
            let differs = match (here, there) {
                ([x], [y]) => !same_units(units_of(x), units_of(y)),
                _ => true,
            };
            for g in here {
                p.add(g, differs);
            }
            for g in there {
                q.add(g, differs);
            }
        },
    );
    p.sort();
    q.sort();
    (p, q)
}

/// Group lookup by `(class, file)` in O(log G) without allocating when
/// `groups` is already sorted (valid `Digests`).
enum GroupIndex<'a> {
    Borrowed(&'a [Group]),
    Sorted(Vec<&'a Group>),
}

impl<'a> GroupIndex<'a> {
    fn new(groups: &'a [Group]) -> Self {
        if groups.windows(2).all(|w| group_id(&w[0]) <= group_id(&w[1])) {
            GroupIndex::Borrowed(groups)
        } else {
            let mut v: Vec<&'a Group> = groups.iter().collect();
            v.sort_unstable_by(|a, b| group_id(a).cmp(&group_id(b)));
            GroupIndex::Sorted(v)
        }
    }

    fn get(&self, class: GroupClass, file: &[u8]) -> Option<&'a Group> {
        match self {
            GroupIndex::Borrowed(gs) => {
                gs.binary_search_by(|g| group_id(g).cmp(&(class, file))).ok().map(|i| &gs[i])
            }
            GroupIndex::Sorted(gs) => {
                gs.binary_search_by(|g| group_id(g).cmp(&(class, file))).ok().map(|i| gs[i])
            }
        }
    }
}

/// The alternates of `post` that step 1a takes against `pre` (both images
/// with unit lists): each `(a, b)` in a declared or `tu` group where `a` is
/// a determinate unit of `Qg`, `b` is a unit of `Pg`, and step 1a acts on it
/// (`a ∉ Pg` or `b ∉ Qg`), ascending.
pub fn taken_alternates<'a>(pre: &Digests, post: &'a Digests) -> Vec<&'a Alternate> {
    let Some(alt) = &post.alt else { return Vec::new() };
    let pre_idx = GroupIndex::new(&pre.groups);
    let post_idx = GroupIndex::new(&post.groups);
    let mut out = Vec::new();
    for a in &alt.alternates {
        if a.class == GroupClass::Derived {
            continue;
        }
        let Some(pg) = pre_idx.get(a.class, &a.file).and_then(|g| g.units.as_deref()) else {
            continue;
        };
        let Some(qg) = post_idx.get(a.class, &a.file).and_then(|g| g.units.as_deref()) else {
            continue;
        };
        let active_post = qg
            .binary_search_by_key(&(a.written_key, a.written_digest), |u| (u.key, u.digest))
            .ok()
            .is_some_and(|i| !qg[i].is_indeterminate());
        let target_in_pre =
            pg.binary_search_by_key(&(a.alt_key, a.alt_digest), |u| (u.key, u.digest)).is_ok();
        let written_in_pre = pg
            .binary_search_by_key(&(a.written_key, a.written_digest), |u| (u.key, u.digest))
            .is_ok();
        let target_in_post =
            qg.binary_search_by_key(&(a.alt_key, a.alt_digest), |u| (u.key, u.digest)).is_ok();
        if active_post && target_in_pre && (!written_in_pre || !target_in_post) {
            out.push(a);
        }
    }
    out
}

/// Whether two unit lists are the same, the mark "emitted unreferenced"
/// left out (it is part of no digest, `digest.md` §11).
fn same_units(x: &[Unit], y: &[Unit]) -> bool {
    let strip = |u: &Unit| (u.key, u.digest, u.flags & !Unit::EMITTED);
    x.len() == y.len() && x.iter().map(strip).eq(y.iter().map(strip))
}

/// Whether a one-sided derived key is emitted (§4 step 3, WP-155): `run`
/// (the key's units in the image that has `only`, its difference) has a
/// marked unit, in a group that differs, whose digest is in `only`.
fn emitted(run: &[Occ<'_>], only: &[Digest]) -> bool {
    run.iter().any(|o| o.emitted && o.differs && only.contains(&o.digest))
}

/// `R(k) = P(k) − Q(k)` and `A(k) = Q(k) − P(k)` (§4 step 2), as multisets
/// of digests; each run is sorted by digest.
fn differences(p: &[Occ<'_>], q: &[Occ<'_>]) -> (Vec<Digest>, Vec<Digest>) {
    let (mut only_p, mut only_q) = (Vec::new(), Vec::new());
    let (mut at_p, mut at_q) = (0, 0);
    while let (Some(x), Some(y)) = (p.get(at_p), q.get(at_q)) {
        match x.digest.cmp(&y.digest) {
            Ordering::Less => {
                only_p.push(x.digest);
                at_p += 1;
            }
            Ordering::Greater => {
                only_q.push(y.digest);
                at_q += 1;
            }
            Ordering::Equal => {
                at_p += 1;
                at_q += 1;
            }
        }
    }
    only_p.extend(p[at_p..].iter().map(|o| o.digest));
    only_q.extend(q[at_q..].iter().map(|o| o.digest));
    (only_p, only_q)
}

/// Whether each unit that only one of `p` and `q` has is a failed substitution
/// attempt.
fn dropped_only(p: &[Occ<'_>], q: &[Occ<'_>]) -> bool {
    let (only_p, only_q) = differences(p, q);
    let dropped = |run: &[Occ<'_>], only: &[Digest]| {
        run.iter().all(|o| o.substitution_attempt || !only.contains(&o.digest))
    };
    dropped(p, &only_p) && dropped(q, &only_q)
}

/// Whether the units that only one of `p` and `q` has are successful substitutions
/// that keep the same (WP-937): `kept` has the rows of each image. A unit without
/// one row is another difference.
fn tried_only(p: &[Occ<'_>], q: &[Occ<'_>], kept: [&[KeptPart]; 2]) -> bool {
    let parts = |run: &[Occ<'_>], only: &[Digest], rows: &[KeptPart]| -> Option<Vec<Digest>> {
        let key = run.first()?.key;
        let mut parts = Vec::with_capacity(only.len());
        for &digest in only {
            let at = rows.partition_point(|r| (r.key, r.digest) < (key, digest));
            let mut of = rows[at..].iter().take_while(|r| (r.key, r.digest) == (key, digest));
            let (Some(row), None) = (of.next(), of.next()) else { return None };
            parts.push(row.kept);
        }
        parts.sort_unstable();
        Some(parts)
    };
    let (only_p, only_q) = differences(p, q);
    let p = parts(p, &only_p, kept[0]);
    p.is_some() && p == parts(q, &only_q, kept[1])
}

/// The one element of `v`, counting multiplicity; else absent.
fn only<T: Copy>(v: &[T]) -> Option<T> {
    match v {
        [one] => Some(*one),
        _ => None,
    }
}

/// The file of the first occurrence, in `(class, file)` order, that `keep`
/// keeps.
fn first_file<'a>(run: &[Occ<'a>], keep: impl Fn(&Occ<'a>) -> bool) -> Option<&'a [u8]> {
    run.iter().filter(|o| keep(o)).map(|o| (o.class, o.file)).min().map(|(_, file)| file)
}

/// A finding of kind `changed`, `removed`, `added`, `derived_changed`,
/// `derived_only_pre` or `derived_only_post`
/// for `key` (§6): `pre`/`post` from `R(k)`/`A(k)` when it has exactly one
/// element; `file` from the first group that differs between the images
/// and holds a unit of the key, in the pre-image, else in the post-image.
fn difference(kind: FindingKind, key: Digest, p: &[Occ<'_>], q: &[Occ<'_>]) -> Finding {
    let (r, a) = differences(p, q);
    let file = first_file(p, |o| o.differs).or_else(|| first_file(q, |o| o.differs));
    let Some(file) = file else {
        unreachable!("§6: a key with a difference has a unit in a group that differs")
    };
    Finding {
        kind,
        key: Some(key),
        file: file.to_vec(),
        pre: only(&r),
        post: only(&a),
        name: String::new(),
        location: None,
    }
}

/// A finding of kind `indeterminate` or `derived_indeterminate` for `key`
/// (§6): `pre`/`post` the digest of the key's indeterminate unit in that
/// image when it has exactly one; `file` from the first group holding an
/// indeterminate unit of the key, in the pre-image, else in the post-image.
fn indeterminate(kind: FindingKind, key: Digest, p: &[Occ<'_>], q: &[Occ<'_>]) -> Finding {
    let flagged = |run: &[Occ<'_>]| -> Vec<Digest> {
        run.iter().filter(|o| o.indeterminate).map(|o| o.digest).collect()
    };
    let file = first_file(p, |o| o.indeterminate).or_else(|| first_file(q, |o| o.indeterminate));
    let Some(file) = file else {
        unreachable!("§6: an indeterminate key has an indeterminate unit")
    };
    Finding {
        kind,
        key: Some(key),
        file: file.to_vec(),
        pre: only(&flagged(p)),
        post: only(&flagged(q)),
        name: String::new(),
        location: None,
    }
}

/// Whether the recorded parts of a key's indeterminate units differ
/// (WP-609): each image has one the other has not. What the walk cannot
/// record it writes as a constant, so equal digests say that all it did
/// record is equal, and different ones that something recorded is not. A
/// key with an indeterminate unit in one image only says neither: there is
/// nothing to compare with ([`emitted_in_one_image`]), or only a unit
/// without the gap.
fn recorded_differs(p: &[Occ<'_>], q: &[Occ<'_>]) -> bool {
    let flagged = |run: &[Occ<'_>]| -> Vec<Digest> {
        run.iter().filter(|o| o.indeterminate).map(|o| o.digest).collect()
    };
    let (p, q) = (flagged(p), flagged(q));
    let lacks = |a: &[Digest], b: &[Digest]| a.iter().any(|d| !b.contains(d));
    lacks(&p, &q) && lacks(&q, &p)
}

/// Whether one image of a derived key with an indeterminate unit has all the
/// other has and, beyond it, a unit emitted unreferenced ([`emitted`],
/// WP-155, WP-609): a definition that a program can miss although nothing
/// names it is in one image only, whatever its unit does not record.
fn emitted_in_one_image(p: &[Occ<'_>], q: &[Occ<'_>]) -> bool {
    let (r, a) = differences(p, q);
    (a.is_empty() && emitted(p, &r)) || (r.is_empty() && emitted(q, &a))
}

/// §4 over the unit lists of the groups given: the groups of `G` from each
/// image (§4.1 step 2), or all of them; the result is the same (§4.1).
/// Steps 1 to 4: step 4 (a key declared in one image and derived in the
/// other) is read on the differences of `V`, as steps 2 and 3 are, so the
/// restriction to `G` stays exact.
/// Groups are paired across the images by `(class, file)`. Every group
/// must have its unit list, consistent with its `count`, `indeterminate`
/// and `digest`, and no `(class, file)` may be given twice for one image;
/// otherwise `Err`.
pub fn compare_groups(
    pre: &[&Group],
    post: &[&Group],
    exemptions: &Exemptions,
) -> Result<Comparison, CompareError> {
    compare_groups_full(pre, post, &[], exemptions, None)
}

/// [`compare_groups`] with step 1a (`spec/verify.md` §4, WP-143) applied per
/// declared/`tu` group over the post-image's `alternates`.
pub fn compare_groups_with_alternates(
    pre: &[&Group],
    post: &[&Group],
    alternates: &[Alternate],
    exemptions: &Exemptions,
) -> Result<Comparison, CompareError> {
    compare_groups_full(pre, post, alternates, exemptions, None)
}

/// [`compare_groups`] with optional step 2r relaxed-pair comparison
/// (`spec/verify.md` §4 step 2r; work package WP-187).
pub fn compare_groups_relaxed(
    pre: &[&Group],
    post: &[&Group],
    exemptions: &Exemptions,
    relaxed: Option<&RelaxedContext<'_>>,
) -> Result<Comparison, CompareError> {
    compare_groups_full(pre, post, &[], exemptions, relaxed)
}

/// Finds a unique [`RelaxedUnit`] matching `(class, key, digest)`.
fn find_relaxed(
    units: &[RelaxedUnit],
    class: GroupClass,
    key: Digest,
    digest: Digest,
) -> Option<&RelaxedUnit> {
    let mut found = None;
    for u in units {
        if u.class == class && u.key == key && u.digest == digest {
            if found.is_some() {
                // Fail closed if duplicate records exist.
                return None;
            }
            found = Some(u);
        }
    }
    found
}

/// Checks §3.3 condition 2 for elements present in `has` and absent in `lacks`
/// (each list sorted by `ref_bytes` or searched). Every differing element must
/// carry a mapped key outside `created`, and its class must pass
/// (`m4-trusted-base-gaps.md` §3.3; WP-189 FR2, FR3, FR4). `lost` is false for
/// gained elements (`has` is the post-image) and true for lost ones (`has` is
/// the pre-image); `main`: the site is written in the observer's main file in
/// both images (MF3). `SCOPED_RULE` (a mover: the edit made the difference)
/// passes, lost or gained, only with `main` (FR3: a lost mover is absent from
/// the post-image's set; FR4: a gained one is present only there, so an
/// instantiation outside the run may lose or gain it); `SCOPED_EXISTING` passes
/// when gained (the §8 limit); `SCOPED_ENCLOSING` passes with `lacks_hider`
/// (the lacking image's hider's declarations, `RelaxedSite::hider_refs`)
/// non-empty, `has_clear` true, and none of those declarations in `has`
/// (WP-189 FR5, WA-fr5-u; FR6, WE1: the image that lacks it has a hider,
/// ordinary lookup in the image that has it reaches it with no hider and no
/// using on the chain, and that image does not reach the hider by any other
/// path, such as a using in the global namespace; so the hider alone made the
/// difference, and the hider's own declarations differ and are judged by
/// their own class); `SCOPED_NON_MOVING` passes only when lost with `main`, never on a
/// hider. When the closed-world premise applies to the owned template,
/// the same differences pass, as does a lost `SCOPED_STAYER` element.
/// `SCOPED_UNRELATED` never passes. A keyless
/// differing element (`None`) refuses. `Some(true)` when some element passed
/// by the main-file exemption alone.
fn differing_elems_pass(
    has: &RelaxedSite,
    lacks: &RelaxedSite,
    lost: bool,
    owned: bool,
    created: &[Digest],
) -> Option<bool> {
    let mut by_main = false;
    let main = has.main && lacks.main;
    let lacks_hider = hider_of(lacks);
    // FR6 (WE1): the hider made the difference alone only when the image that
    // has the element does not reach the hider's declarations itself.
    let hider_alone = !lacks_hider.is_empty()
        && has.clear
        && !lacks_hider.iter().any(|h| has.elems.iter().any(|o| &o.ref_bytes == h));
    for e in &has.elems {
        if lacks.elems.iter().any(|o| o.ref_bytes == e.ref_bytes) {
            continue;
        }
        let k = e.key?;
        if created.binary_search(&k).is_ok() {
            return None;
        }
        let ok = match e.scoped {
            SCOPED_EXISTING if !lost => true,
            SCOPED_RULE if main => {
                by_main = true;
                true
            }
            SCOPED_NON_MOVING if lost && main => {
                by_main = true;
                true
            }
            SCOPED_RULE if owned => true,
            SCOPED_NON_MOVING | SCOPED_STAYER if owned && lost => true,
            SCOPED_ENCLOSING => hider_alone,
            _ => false,
        };
        if !ok {
            return None;
        }
    }
    Some(by_main)
}

/// The hider's declarations of a set site (WP-189 FR6): its `hider_refs`
/// when `hider` is true, else none (a `scoped` 1 element then refuses).
fn hider_of(s: &RelaxedSite) -> &[Vec<u8>] {
    if s.hider { &s.hider_refs } else { &[] }
}

/// Clips `s` to at most `REASON_MAX` (4096) bytes at a UTF-8 character boundary.
fn clip_name(s: &str) -> String {
    if s.len() <= REASON_MAX {
        return s.to_owned();
    }
    let mut end = REASON_MAX;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

/// A pair of sites that passes step 2r ([`site_passes`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SitePass {
    /// The payloads are equal.
    Equal,
    /// The payloads differ and pass, with the `ChangedSite::flags`.
    Changed(u64),
    /// The sets differ, and only the class of an element refuses
    /// ([`differing_elems_pass`]), or that a statement's elements have none; or
    /// the callee of a call found one set and is bare in one image, and in the
    /// other it is written with a path ([`forms_pass`]).
    SetsOnly { gained: bool, lost: bool },
}

/// A pair of sites that does not pass step 2r, whatever its elements are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SiteRefusal {
    /// A set that has to stay as it is (`RelaxedSite::keep`).
    Keep,
    /// Anything else.
    Other,
}

/// Evaluates whether one pair of sites `(pre_s, post_s)` passes step 2r
/// (`spec/verify.md` §4 step 2r; `m4-trusted-base-gaps.md` §1.2, §3.3, §4.3).
/// [`SitePass::SetsOnly`] is no pass: the row stays `changed`.
fn site_passes(
    pre_s: &RelaxedSite,
    post_s: &RelaxedSite,
    cx: &RelaxedContext<'_>,
    exemptions: &Exemptions,
    owned: bool,
) -> Result<SitePass, SiteRefusal> {
    if pre_s.kind != post_s.kind {
        return Err(SiteRefusal::Other);
    }
    if let Some(pass) = forms_pass(pre_s, post_s, cx)? {
        return Ok(pass);
    }
    if pre_s.payload == post_s.payload {
        return Ok(SitePass::Equal);
    }
    match pre_s.kind {
        SiteKind::Set | SiteKind::Statement => {
            if pre_s.keep || post_s.keep {
                return Err(SiteRefusal::Keep);
            }
            if !cx.has_namespace_rule || !cx.namespace_rule_used {
                return Err(SiteRefusal::Other);
            }
            // Bind each side's `elems` to its strict `payload` digest (SF1).
            if set_payload_digest_checked(&pre_s.elems) != Some(pre_s.payload)
                || set_payload_digest_checked(&post_s.elems) != Some(post_s.payload)
            {
                return Err(SiteRefusal::Other);
            }
            let sets_only = SitePass::SetsOnly {
                gained: has_more(post_s, pre_s),
                lost: has_more(pre_s, post_s),
            };
            // No class says what an instantiation elsewhere would select with
            // the operators of a range-for, so nothing passes by one (WP-876).
            if pre_s.kind == SiteKind::Statement {
                return Ok(sets_only);
            }
            // Lost elements (pre-only) of classes 2 and 3, and gained movers
            // (post-only class 2), require the main-file or closed-world exemption.
            let created = exemptions.created();
            let lost = differing_elems_pass(pre_s, post_s, true, owned, created);
            let gained = differing_elems_pass(post_s, pre_s, false, owned, created);
            let (Some(lost_by_main), Some(gained_by_main)) = (lost, gained) else {
                return Ok(sets_only);
            };
            let by_main = lost_by_main || gained_by_main;
            // N-d: every changed set site can select a user-defined
            // function (WP-189's unexposed interims were retired at Kiln pin
            // `fba458ceb`: Kiln records no set where none can be selected).
            let mut flags = CHANGED_EXPOSED;
            if by_main {
                flags |= CHANGED_MAIN_FILE;
            }
            if owned {
                flags |= CHANGED_OWNED;
            }
            Ok(SitePass::Changed(flags))
        }
        // `try_step_2r` decides it, from the units of the two assertions.
        SiteKind::Member => Err(SiteRefusal::Other),
        // G-str holds for any edit with a claim on the edited name, with or
        // without a namespace rule (`m4-trusted-base-gaps.md` §4.2, §5.1;
        // WP-285): no step of its argument reads a rule.
        SiteKind::String | SiteKind::DeferredString | SiteKind::UnwitnessedString => {
            if pre_s.marks.is_empty() || pre_s.marks != post_s.marks {
                return Err(SiteRefusal::Other);
            }
            if !pre_s.marks.iter().all(|&c| (cx.claim_holds)(c)) {
                return Err(SiteRefusal::Other);
            }
            // Beside the name nothing of the text may change. The marked content
            // has all of it but the white space inside the name (WP-929).
            if pre_s.spaces != post_s.spaces {
                return Err(SiteRefusal::Other);
            }
            if pre_s.kind == SiteKind::String {
                return Ok(SitePass::Changed(0));
            }
            Ok(SitePass::Changed(CHANGED_STRING | if owned { CHANGED_OWNED } else { 0 }))
        }
    }
}

/// What the forms of the callee say of a pair of sites, which the relaxed
/// digests have none of (`spec/verify.md` §4 step 2r, WP-973). `None`: nothing,
/// the sets decide. A callee with a path is judged only against a bare one that
/// found the same declarations at the definition, by key; only what an
/// instantiation adds to them by its arguments can differ then.
fn forms_pass(
    pre_s: &RelaxedSite,
    post_s: &RelaxedSite,
    cx: &RelaxedContext<'_>,
) -> Result<Option<SitePass>, SiteRefusal> {
    let (pre, post) = match (pre_s.call, post_s.call) {
        (None, None) => return Ok(None),
        (Some(pre), Some(post)) => (pre, post),
        _ => return Err(SiteRefusal::Other),
    };
    let one_set = pre_s.payload == post_s.payload;
    let one_choice = pre.picks.rows == post.picks.rows;
    if pre.path == post.path {
        let as_it_was = pre.spelling == post.spelling && one_choice && (one_set || !pre.path);
        return if as_it_was { Ok(None) } else { Err(SiteRefusal::Other) };
    }
    let known = |s: &RelaxedSite| {
        s.kind == SiteKind::Set
            && !s.elems.is_empty()
            && s.elems.iter().all(|e| e.key.is_some())
            && set_payload_digest_checked(&s.elems) == Some(s.payload)
    };
    // The rows of a function that the definition already took are not recorded.
    let one_choice = one_choice || (pre.picks.sole && post.picks.sole);
    if !one_set || !one_choice || !known(pre_s) || !known(post_s) {
        return Err(SiteRefusal::Other);
    }
    if pre_s.keep || post_s.keep {
        return Err(SiteRefusal::Keep);
    }
    if !cx.has_namespace_rule || !cx.namespace_rule_used {
        return Err(SiteRefusal::Other);
    }
    Ok(Some(SitePass::SetsOnly { gained: pre.path, lost: post.path }))
}

/// Whether the relaxed digests of a pair are equal. Where a callee has a path in one
/// image alone, that image can have no record of what the instantiations selected
/// there. So the digests without the rows of the plain callees are compared, and
/// [`forms_pass`] compares the rows of each (WP-1038). The same for a class with such an
/// assertion, which [`assertion_pair`] compares.
fn one_digest(pre: &RelaxedUnit, post: &RelaxedUnit, cx: &RelaxedContext<'_>) -> bool {
    let sites = |p: &RelaxedUnit, q: &RelaxedUnit| {
        let calls = |(p, q): (&RelaxedSite, &RelaxedSite)| Some(p.call?.path != q.call?.path);
        p.sites.iter().zip(&q.sites).any(|pair| calls(pair) == Some(true))
    };
    let listed = |(p, q): (&RelaxedSite, &RelaxedSite)| {
        let of = |units: &[RelaxedUnit], site: &RelaxedSite| {
            units.iter().position(|u| u.class == pre.class && u.key == site.payload)
        };
        p.kind == SiteKind::Member
            && q.kind == SiteKind::Member
            && p.payload != q.payload
            && of(cx.pre, p)
                .zip(of(cx.post, q))
                .is_some_and(|(p, q)| sites(&cx.pre[p], &cx.post[q]))
    };
    pre.sites.len() == post.sites.len()
        && (pre.relaxed == post.relaxed
            || (pre.open == post.open
                && (sites(pre, post) || pre.sites.iter().zip(&post.sites).any(listed))))
}

/// Whether the set of `has` has an element that the one of `lacks` has not.
fn has_more(has: &RelaxedSite, lacks: &RelaxedSite) -> bool {
    has.elems.iter().any(|e| lacks.elems.iter().all(|o| o.ref_bytes != e.ref_bytes))
}

impl RelaxedStats {
    fn refuse_pair(&mut self, why: PairRefusal) {
        self.refuse_site(SiteRefusal::Other);
        match why {
            PairRefusal::Alike => self.pairs_refused_alike += 1,
            PairRefusal::Units => self.pairs_refused_units += 1,
            PairRefusal::Operands => self.pairs_refused_operands += 1,
            PairRefusal::Step => self.pairs_refused_step += 1,
        }
    }

    fn refuse_site(&mut self, why: SiteRefusal) {
        self.refused += 1;
        match why {
            SiteRefusal::Keep => self.refused_keep += 1,
            SiteRefusal::Other => self.refused_site += 1,
        }
    }
}

/// What step 2r says of a pair ([`try_step_2r`]).
#[derive(Debug)]
enum Step2r {
    Accepted(Box<Accepted>),
    /// Everything holds but the classes of the elements that a set gained or
    /// lost. The row stays a finding.
    SetsOnly {
        gained: bool,
        lost: bool,
        /// The assertions that the class `key` lists under two keys.
        pairs: Vec<AssertionPair>,
    },
    Refused,
}

/// Why an assertion that a class lists under another key is no pair
/// ([`assertion_pair`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PairRefusal {
    Alike,
    Units,
    Operands,
    Step,
}

/// All units of both images by key, for the pairs of [`assertion_pair`].
struct Images<'i, 'a> {
    before: &'i Multisets<'a>,
    after: &'i Multisets<'a>,
}

/// The units of `key` in `sorted`, which is ascending by key.
fn of_key<'i, 'a>(sorted: &'i [Occ<'a>], key: Digest) -> &'i [Occ<'a>] {
    let start = sorted.partition_point(|o| o.key < key);
    let len = sorted[start..].partition_point(|o| o.key == key);
    &sorted[start..start + len]
}

/// Whether the assertion that a class lists as `gone` in the pre-image and as
/// `new` in the post-image, at a member site with one relaxed digest, is one
/// declaration of which only the sets that its lookups could find differ
/// (`spec/verify.md` §4 step 2r; WP-877). `sites`: those of the class in each
/// image. The answer has whether a set gained and whether one lost an element.
fn assertion_pair(
    AssertionPair { gone, new, .. }: AssertionPair,
    sites: (&[RelaxedSite], &[RelaxedSite]),
    images: &Images<'_, '_>,
    alt_keys: &[Digest],
    cx: &RelaxedContext<'_>,
    exemptions: &Exemptions,
) -> Result<(bool, bool), PairRefusal> {
    let Images { before, after } = images;
    let absent = |m: &Multisets<'_>, key| {
        of_key(&m.declared, key).is_empty() && of_key(&m.derived, key).is_empty()
    };
    let listed = |key: Digest| {
        [FindingKind::Changed, FindingKind::Removed, FindingKind::Added]
            .into_iter()
            .filter_map(|kind| exemptions.list_for(kind))
            .chain([exemptions.sites.as_slice()])
            .any(|l| l.binary_search(&key).is_ok())
    };
    let ([p], [q]) = (of_key(&before.declared, gone), of_key(&after.declared, new)) else {
        return Err(PairRefusal::Units);
    };
    if !of_key(&before.derived, gone).is_empty()
        || !of_key(&after.derived, new).is_empty()
        || !absent(after, gone)
        || !absent(before, new)
        || [p, q].iter().any(|o| o.indeterminate || o.injected_friend)
        || p.class != q.class
        || listed(gone)
        || listed(new)
    {
        return Err(PairRefusal::Units);
    }
    let (Some(pre_u), Some(post_u)) = (
        find_relaxed(cx.pre, p.class, gone, p.digest),
        find_relaxed(cx.post, q.class, new, q.digest),
    ) else {
        return Err(PairRefusal::Units);
    };
    // The front end's list leaves two alike without a site. Asked again here:
    // of two, nothing says which is which.
    let digest = |u: &RelaxedUnit| if pre_u.relaxed == post_u.relaxed { u.relaxed } else { u.open };
    let alike = |units: &[RelaxedUnit], sites: &[RelaxedSite], of: &RelaxedUnit| {
        let same = |s: &&RelaxedSite| {
            s.kind == SiteKind::Member
                && units.iter().any(|u| u.key == s.payload && digest(u) == digest(of))
        };
        sites.iter().filter(same).count() != 1
    };
    if alike(cx.pre, sites.0, pre_u) || alike(cx.post, sites.1, post_u) {
        return Err(PairRefusal::Alike);
    }
    let operands = |m: &Multisets<'_>, key: Digest| -> Option<Vec<Digest>> {
        let units = of_key(&m.derived, Key::operands_of(key).id()).iter();
        units.map(|o| (!o.indeterminate).then_some(o.digest)).collect()
    };
    let (Some(of_gone), Some(of_new)) = (operands(before, gone), operands(after, new)) else {
        return Err(PairRefusal::Operands);
    };
    if of_gone != of_new {
        return Err(PairRefusal::Operands);
    }
    // Step 2r on the pair. What it accepts for one key is not accepted here:
    // the pair goes to the comparison of the compiled code all the same.
    if [gone, new].iter().any(|k| alt_keys.binary_search(k).is_ok())
        || !one_digest(pre_u, post_u, cx)
    {
        return Err(PairRefusal::Step);
    }
    let owned =
        cx.closed_world.is_some_and(|files| files.is_owned(p.file) && files.is_owned(q.file));
    let (mut differs, mut gained, mut lost) = (false, false, false);
    for (pre_s, post_s) in pre_u.sites.iter().zip(&post_u.sites) {
        match site_passes(pre_s, post_s, cx, exemptions, owned) {
            Ok(SitePass::Equal) => {}
            Ok(SitePass::Changed(_)) => differs = true,
            Ok(SitePass::SetsOnly { gained: g, lost: l }) => {
                (differs, gained, lost) = (true, gained || g, lost || l);
            }
            Err(_) => return Err(PairRefusal::Step),
        }
    }
    // Two keys for one stream: what differs is not in the record.
    if differs { Ok((gained, lost)) } else { Err(PairRefusal::Step) }
}

/// Step 2r (`spec/verify.md` §4 step 2r) for one non-indeterminate key `key`
/// with differing strict digests in `pk` and `qk`. `images`: where the
/// assertions of a declared class are looked up; without it a differing member
/// site refuses.
#[allow(clippy::too_many_arguments, clippy::too_many_lines, reason = "one pair, site by site")]
fn try_step_2r(
    key: Digest,
    images: Option<&Images<'_, '_>>,
    pk: &[Occ<'_>],
    qk: &[Occ<'_>],
    diffs: (&[Digest], &[Digest]),
    alt_keys: &[Digest],
    cx: &RelaxedContext<'_>,
    exemptions: &Exemptions,
    stats: &mut RelaxedStats,
) -> Result<Step2r, CompareError> {
    let (r, a) = diffs;
    // Exactly one unit per side (multiplicity 1 in both images, and in R(k) / A(k)).
    if pk.len() != 1 || qk.len() != 1 || r.len() != 1 || a.len() != 1 {
        return Ok(Step2r::Refused);
    }
    if pk[0].class != qk[0].class {
        return Ok(Step2r::Refused);
    }
    // Neither image may have an alternate for `k` (`spec/verify.md` §4 step 2r).
    if alt_keys.binary_search(&key).is_ok() {
        return Ok(Step2r::Refused);
    }
    let class = pk[0].class;
    let pre_u = find_relaxed(cx.pre, class, key, pk[0].digest);
    let post_u = find_relaxed(cx.post, class, key, qk[0].digest);
    let (Some(pre_u), Some(post_u)) = (pre_u, post_u) else {
        // Without any unit in either image, no walk was asked for them.
        stats.refused_no_unit += u64::from(!cx.pre.is_empty() || !cx.post.is_empty());
        return Ok(Step2r::Refused);
    };
    // Both units have a RelaxedUnit; from here, a refusal counts in `verify.relaxed.refused`.
    if !one_digest(pre_u, post_u, cx) {
        stats.refused += 1;
        stats.refused_digest += 1;
        return Ok(Step2r::Refused);
    }
    let mut changed: Vec<ChangedSite> = Vec::new();
    let mut strings: u64 = 0;
    let mut texts = Vec::new();
    let mut gaps = Vec::new();
    let mut deferred = 0;
    let mut unwitnessed = 0;
    let mut set_payloads: Vec<(Digest, Digest)> = Vec::new();
    // Whether a set that only the classes refuse gained and lost an element.
    let mut sets_only: Option<(bool, bool)> = None;
    let mut pairs = Vec::new();
    let owned = cx
        .closed_world
        .is_some_and(|files| files.is_owned(pk[0].file) && files.is_owned(qk[0].file));
    for (idx, (pre_s, post_s)) in pre_u.sites.iter().zip(&post_u.sites).enumerate() {
        if let Some(images) = images
            && pre_s.kind == SiteKind::Member
            && post_s.kind == SiteKind::Member
            && pre_s.payload != post_s.payload
        {
            let pair = AssertionPair { gone: pre_s.payload, new: post_s.payload, class: key };
            let sites = (pre_u.sites.as_slice(), post_u.sites.as_slice());
            match assertion_pair(pair, sites, images, alt_keys, cx, exemptions) {
                Ok((gained, lost)) => {
                    let (g, l) = sets_only.unwrap_or_default();
                    sets_only = Some((g || gained, l || lost));
                    pairs.push(pair);
                }
                Err(why) => {
                    stats.refuse_pair(why);
                    return Ok(Step2r::Refused);
                }
            }
            continue;
        }
        let differs = match site_passes(pre_s, post_s, cx, exemptions, owned) {
            Ok(pass) => pass,
            Err(why) => {
                stats.refuse_site(why);
                return Ok(Step2r::Refused);
            }
        };
        if let SitePass::SetsOnly { gained, lost } = differs {
            let (g, l) = sets_only.unwrap_or_default();
            sets_only = Some((g || gained, l || lost));
            continue;
        }
        if matches!(pre_s.kind, SiteKind::Set | SiteKind::Statement) {
            set_payloads.push((pre_s.payload, post_s.payload));
            if let SitePass::Changed(flags) = differs {
                changed.push(ChangedSite { index: idx as u64, rows: post_s.rows, flags });
            }
        } else if let SitePass::Changed(flags) = differs {
            strings += 1;
            texts.extend(pre_s.text.zip(post_s.text));
            gaps.extend(pre_s.gap.clone().zip(post_s.gap.clone()));
            // A literal its own stream decays needs no instantiation. One a
            // pattern defers does: it is residue until some observer of the
            // run shows a decay (§9.3).
            if flags & CHANGED_STRING != 0 {
                let rows = u64::from(pre_s.kind == SiteKind::DeferredString);
                deferred += 1;
                unwitnessed += 1 - rows;
                changed.push(ChangedSite { index: idx as u64, rows, flags });
            }
        }
    }
    if let Some((gained, lost)) = sets_only {
        stats.refused += 1;
        return Ok(Step2r::SetsOnly { gained, lost, pairs });
    }
    let file = first_file(pk, |o| o.differs)
        .or_else(|| first_file(qk, |o| o.differs))
        .unwrap_or_default()
        .to_vec();
    if changed.is_empty() && strings == 0 {
        return Err(CompareError::RelaxedNoSiteDiff { class, key, file });
    }
    texts.sort_unstable();
    gaps.sort_unstable();
    let pattern = pattern_digest(class, &key, &post_u.frame, &set_payloads);
    let raw_name = if pre_u.name.is_empty() { &post_u.name } else { &pre_u.name };
    let name = clip_name(raw_name);
    stats.accepted += 1;
    if changed.iter().any(|c| !c.is_string()) {
        stats.patterns += 1;
    }
    if strings > 0 {
        // A later, refused site must not leave an acceptance note behind.
        stats.strings += 1;
        stats.deferred_strings += deferred;
        stats.unwitnessed_strings += unwitnessed;
    }
    Ok(Step2r::Accepted(Box::new(Accepted {
        class,
        key,
        relaxed: post_u.relaxed,
        pattern,
        changed,
        strings,
        texts,
        gaps,
        entity: post_u.entity.filter(|_| pre_u.entity == post_u.entity),
        file,
        name,
    })))
}

/// Step 2r for a derived pair. One that only the classes refuse is counted as
/// refused by a site: its row stays `derived_changed`, and what tells it from the
/// others is that its key is not in [`Comparison::found_differs`]. Without `cx`
/// nothing is compared, which refuses.
#[allow(clippy::too_many_arguments)]
fn derived_2r(
    key: Digest,
    pk: &[Occ<'_>],
    qk: &[Occ<'_>],
    diffs: (&[Digest], &[Digest]),
    alt_keys: &[Digest],
    cx: Option<&RelaxedContext<'_>>,
    exemptions: &Exemptions,
    stats: &mut RelaxedStats,
) -> Result<Step2r, CompareError> {
    let Some(cx) = cx else { return Ok(Step2r::Refused) };
    let answer = try_step_2r(key, None, pk, qk, diffs, alt_keys, cx, exemptions, stats)?;
    if matches!(answer, Step2r::SetsOnly { .. }) {
        stats.refused_site += 1;
    }
    Ok(answer)
}

/// Sorted, deduplicated keys named by any alternate (`written_key` or `alt_key`)
/// in either image, used by step 2r's "neither image has an alternate for k"
/// check (`spec/verify.md` §4 step 2r; WP-187 N-b).
fn alternate_keys(post_alternates: &[Alternate], pre_alternates: &[Alternate]) -> Vec<Digest> {
    let mut keys: Vec<Digest> =
        Vec::with_capacity((post_alternates.len() + pre_alternates.len()) * 2);
    for alt in post_alternates.iter().chain(pre_alternates) {
        keys.push(alt.written_key);
        keys.push(alt.alt_key);
    }
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// [`compare_groups`] with both step 1a alternates (WP-143) and optional
/// step 2r relaxed-pair comparison (`spec/verify.md` §4; WP-187).
pub fn compare_groups_full(
    pre: &[&Group],
    post: &[&Group],
    alternates: &[Alternate],
    exemptions: &Exemptions,
    relaxed: Option<&RelaxedContext<'_>>,
) -> Result<Comparison, CompareError> {
    compare_groups_kept(pre, post, alternates, exemptions, relaxed, [&[], &[]])
}

/// [`compare_groups_full`] with what the successful substitutions of each image keep
/// (`slip_digest::Output::kept_parts`), sorted: they take keys from
/// [`Comparison::found_differs`] and change nothing else (WP-937).
#[allow(clippy::too_many_lines, reason = "§4 steps 1, 2, 2r, 3, and 4 over D and V")]
pub fn compare_groups_kept(
    pre: &[&Group],
    post: &[&Group],
    alternates: &[Alternate],
    exemptions: &Exemptions,
    relaxed: Option<&RelaxedContext<'_>>,
    kept: [&[KeptPart]; 2],
) -> Result<Comparison, CompareError> {
    check_groups(pre, false)?;
    check_groups(post, true)?;
    let (before, after) = multisets(pre, post, alternates);
    let pre_alts = relaxed.map_or(&[][..], |cx| cx.pre_alternates);
    let alt_keys = alternate_keys(alternates, pre_alts);
    let mut findings = Vec::new();
    let mut used = Vec::new();
    let mut accepted = Vec::new();
    let mut sets_only = Vec::new();
    let mut assertion_pairs = Vec::new();
    let images = Images { before: &before, after: &after };
    let mut relaxed_stats = RelaxedStats::default();
    let mut step2r_err: Option<CompareError> = None;

    // The derived multiset by key: each key of `Vp` or `Vq` with its run in
    // each, ascending by key. Step 4 asks it about keys of `D`, step 3
    // walks it.
    let mut derived: Vec<(Digest, &[Occ<'_>], &[Occ<'_>])> = Vec::new();
    runs(&before.derived, &after.derived, |o| o.key, |key, pk, qk| derived.push((key, pk, qk)));
    let derived_runs = |key: Digest| -> (&[Occ<'_>], &[Occ<'_>]) {
        match derived.binary_search_by_key(&key, |&(k, _, _)| k) {
            Ok(i) => (derived[i].1, derived[i].2),
            Err(_) => (&[], &[]),
        }
    };
    // The keys step 4 gave `changed` (or that `changed` prevented),
    // ascending: step 3 does not count them.
    let mut step4: Vec<Digest> = Vec::new();
    let mut recorded_part_differs = 0u64;

    // The keys of step 1b's findings, ascending.
    let mut injected: Vec<Digest> = Vec::new();

    // §4 steps 1b, 1, 2, 2r and 4, over D.
    runs(
        &before.declared,
        &after.declared,
        |o| o.key,
        |key, pk, qk| {
            if step2r_err.is_some() {
                return;
            }
            // Step 1b: an instantiation defines this friend, in either image.
            // No exemption, no step 2r and no tier admits it.
            if pk.iter().chain(qk).any(|o| o.injected_friend) {
                injected.push(key);
                findings.push(indeterminate(FindingKind::SideEffectUnplaced, key, pk, qk));
                return;
            }
            // Step 1: an indeterminate unit on either side; no exemption applies.
            if pk.iter().chain(qk).any(|o| o.indeterminate) {
                findings.push(indeterminate(FindingKind::Indeterminate, key, pk, qk));
                recorded_part_differs += u64::from(recorded_differs(pk, qk));
                return;
            }
            // Step 2, on the differences.
            let (r, a) = differences(pk, qk);
            let mut kind = match (r.is_empty(), a.is_empty()) {
                (true, true) => return,
                (false, false) => FindingKind::Changed,
                (false, true) => FindingKind::Removed,
                (true, false) => FindingKind::Added,
            };
            // Step 4: what one image declares and the other derives is in
            // both images, and not the same. "Has a unit in `Vq`" is read on
            // the differences of `V` (what `Vq` has of the key that `Vp` has
            // not), so that it too is unchanged by leaving out the groups
            // outside `G` (§4.1); on what the walk produces the two readings
            // are one, since a key with a determinate declared unit has no
            // derived unit in the same image (digest.md §3.4, §10; the two
            // runs `collides` does not mark are in spec/verify.md §4 step 4).
            let mut is_step4 = false;
            if kind != FindingKind::Changed {
                let (vp, vq) = derived_runs(key);
                let (rv, av) = differences(vp, vq);
                let other_side_derives = match kind {
                    FindingKind::Removed => !av.is_empty(),
                    _ => !rv.is_empty(),
                };
                if other_side_derives {
                    kind = FindingKind::Changed;
                    step4.push(key);
                    is_step4 = true;
                }
            }
            let exempt = exemptions.list_for(kind).is_some_and(|l| l.binary_search(&key).is_ok());
            if exempt {
                used.push(key);
                return;
            }
            // Step 2r: declared/tu pair with multiplicity 1 on each side, not exempt by `changed`.
            if kind == FindingKind::Changed
                && !is_step4
                && exemptions.sites.binary_search(&key).is_err()
                && let Some(cx) = relaxed
            {
                match try_step_2r(
                    key,
                    Some(&images),
                    pk,
                    qk,
                    (&r, &a),
                    &alt_keys,
                    cx,
                    exemptions,
                    &mut relaxed_stats,
                ) {
                    Ok(Step2r::Accepted(acc)) => {
                        accepted.push(*acc);
                        return;
                    }
                    Ok(Step2r::SetsOnly { gained, lost, pairs }) => {
                        relaxed_stats.sets_only += 1;
                        relaxed_stats.assertion_pairs += pairs.len() as u64;
                        assertion_pairs.extend(pairs);
                        relaxed_stats.gained += u64::from(gained);
                        relaxed_stats.lost += u64::from(lost);
                        sets_only.push(key);
                    }
                    Ok(Step2r::Refused) => {}
                    Err(e) => {
                        step2r_err = Some(e);
                        return;
                    }
                }
            }
            findings.push(difference(kind, key, pk, qk));
        },
    );
    if let Some(e) = step2r_err {
        return Err(e);
    }

    // Step 1b: a friend that only one image has is one finding, step 1b's.
    if !injected.is_empty() {
        findings.retain(|f| {
            let one_sided = matches!(f.kind, FindingKind::Removed | FindingKind::Added);
            let row = f.key.filter(|_| one_sided).map(|k| Key::injected_friend(k).id());
            row.is_none_or(|k| injected.binary_search(&k).is_err())
        });
    }

    // §4 step 3 and 2r, over V. No exemption applies to a derived key.
    let parents = operand_parents(&before, &after, &derived);
    let mut attempts = Vec::new();
    let mut one_sided_derived = Vec::new();
    let mut unproven = Vec::new();
    // WP-299: one-sided keys of indeterminate failed attempts.
    let mut lost = Vec::new();
    let mut indeterminate_attempts = Vec::new();
    let mut found_differs = Vec::new();
    let (only_pre, only_post, operands_one_sided) = compare_derived(
        &derived,
        &step4,
        &alt_keys,
        exemptions,
        relaxed,
        &mut findings,
        &mut accepted,
        &mut relaxed_stats,
        &parents,
        &mut attempts,
        &mut one_sided_derived,
        &mut unproven,
        &mut lost,
        &mut found_differs,
        &mut recorded_part_differs,
    )?;
    // What is an attempt in one image only was found in the other. And what the walk
    // did record of an undecided row is decided (WP-908).
    let tried = attempts.iter().copied().chain(unproven.iter().map(|&(key, _)| key));
    let undecided = findings.iter().filter(|f| f.kind == FindingKind::DerivedIndeterminate);
    found_differs.extend(tried.chain(undecided.filter_map(|f| f.key)).filter(|&key| {
        let (pk, qk) = derived_runs(key);
        !dropped_only(pk, qk)
    }));
    found_differs.retain(|&key| {
        let (pk, qk) = derived_runs(key);
        !tried_only(pk, qk, kept)
    });
    found_differs.sort_unstable();
    relaxed_stats.found_differs = found_differs.len() as u64;
    if let Some(cx) = relaxed
        && !(attempts.is_empty() && lost.is_empty())
    {
        let mut declared: Vec<(Digest, &[Occ<'_>], &[Occ<'_>])> = Vec::new();
        runs(
            &before.declared,
            &after.declared,
            |o| o.key,
            |key, pk, qk| {
                declared.push((key, pk, qk));
            },
        );
        // A selection place identifies its holder, and a pair step 2r
        // accepted is settled whatever its sites were (WP-289): a string
        // site passes only as the operand of an array-to-pointer decay in
        // a frame that is otherwise equal, so what reads the bound leaves
        // no string site and the pair is not accepted.
        let mut settled: Vec<Digest> = accepted.iter().map(|a| a.key).collect();
        settled.sort_unstable();
        let equal = |key: Digest| -> bool {
            if settled.binary_search(&key).is_ok() {
                return true;
            }
            [&declared, &derived].into_iter().all(|set| {
                match set.binary_search_by_key(&key, |&(k, _, _)| k) {
                    Ok(i) => unit_equal(set[i].1, set[i].2),
                    Err(_) => true,
                }
            })
        };
        // Each key's own places first, then the substitutions it was made
        // in (WP-391): a key with `Subst` places is proven when each outer
        // key is the same in both images or is itself proven, a differing
        // attempt or a substitution lost on one side (no finding of its
        // own) whose places prove. The least fixed point: a chain that ends
        // nowhere, or a cycle, proves nothing.
        debug_assert!(attempts.is_sorted(), "attempt keys ascending");
        debug_assert!(lost.is_sorted(), "lost attempt keys ascending");
        let mut own: BTreeMap<Digest, Option<Vec<Digest>>> = BTreeMap::new();
        // WP-299: a one-sided key whose units are all indeterminate failed
        // attempts (checked when it was taken) is decided by its places, as
        // an outer key is: a key that is also an outer is decided once.
        let mut todo: Vec<(Digest, bool)> =
            lost.iter().map(|&k| (k, false)).chain(attempts.iter().map(|&k| (k, true))).collect();
        while let Some((key, attempt)) = todo.pop() {
            if own.contains_key(&key) {
                continue;
            }
            let (pk, qk) = derived_runs(key);
            let proof = if attempt || pk.is_empty() != qk.is_empty() {
                attempt_proven(key, pk, qk, cx, &equal, attempt)
            } else {
                None
            };
            for &o in proof.iter().flatten() {
                if !own.contains_key(&o) && !equal(o) {
                    todo.push((o, attempts.binary_search(&o).is_ok()));
                }
            }
            own.insert(key, proof);
        }
        let proven = outers_proven(&own, &equal);
        indeterminate_attempts = lost.into_iter().filter(|k| proven.contains(k)).collect();
        // Why each unproven key is (WP-287): read after the decision, from
        // the same evidence, so that no verdict depends on it.
        let holder = |h: Digest| -> &'static str {
            let any_indeterminate = [&declared, &derived].into_iter().any(|set| {
                set.binary_search_by_key(&h, |&(k, _, _)| k)
                    .is_ok_and(|i| set[i].1.iter().chain(set[i].2).any(|o| o.indeterminate))
            });
            if any_indeterminate { HOLDER_INDETERMINATE } else { HOLDER_DIFFERS }
        };
        for key in attempts {
            if proven.contains(&key) {
                relaxed_stats.attempts_accepted += 1;
            } else {
                let (pk, qk) = derived_runs(key);
                relaxed_stats.attempts_unproven += 1;
                findings.push(difference(FindingKind::DerivedChanged, key, pk, qk));
                let mut why = unproven_reason(key, pk, qk, cx, &equal, &holder);
                if why.reason == OUTER_UNPROVEN {
                    // Use exactly the same membership test as outers_proven.
                    // The proof already sorted and deduplicated these keys.
                    why.outer = own.get(&key).and_then(Option::as_ref).and_then(|outers| {
                        outers.iter().copied().find(|o| {
                            if own.contains_key(o) { !proven.contains(o) } else { !equal(*o) }
                        })
                    });
                }
                unproven.push((key, why));
            }
        }
    }
    unproven.sort_unstable_by_key(|&(key, _)| key);

    findings.sort_by(|a, b| (a.kind.rank(), &a.file, a.key).cmp(&(b.kind.rank(), &b.file, b.key)));
    one_sided_derived.sort_by(|a, b| (a.side, &a.file, a.key).cmp(&(b.side, &b.file, b.key)));
    accepted.sort_by_key(|a| (a.class, a.key));
    debug_assert!(sets_only.is_sorted(), "D is walked by key");
    assertion_pairs.sort_unstable();
    // Each key is visited once in D, so `used` has no two equal; it is in
    // key order already, sorted again to make that independent of `runs`.
    used.sort_unstable();
    used.dedup();
    Ok(Comparison {
        findings,
        only_pre,
        only_post,
        one_sided_derived,
        used,
        operands_one_sided,
        notes: Vec::new(),
        accepted,
        sets_only,
        assertion_pairs,
        found_differs,
        relaxed_stats,
        unproven,
        indeterminate_attempts,
        recorded_part_differs,
    })
}

/// §4 step 3 (WP-287): why the differing attempt `key` (units `pk`, `qk`)
/// that [`attempt_proven`] and [`outers_proven`] left unproven is: the
/// first check of [`attempt_proven`] that fails, in its order (the
/// pre-image's unmatched units, then the post-image's; each unit's
/// attempt flag, then its feeds in order, each feed's `Err`, its holders
/// in order); [`OUTER_UNPROVEN`] when its own evidence holds. `holder`
/// names why a holder `equal` does not hold of is not the same.
fn unproven_reason(
    key: Digest,
    pk: &[Occ<'_>],
    qk: &[Occ<'_>],
    cx: &RelaxedContext<'_>,
    equal: &dyn Fn(Digest) -> bool,
    holder: &dyn Fn(Digest) -> &'static str,
) -> Unproven {
    let (r, a) = differences(pk, qk);
    for (occs, unmatched, feeds) in [(pk, &r, cx.pre_attempts), (qk, &a, cx.post_attempts)] {
        for &d in unmatched {
            if !occs.iter().filter(|o| o.digest == d).all(|o| o.substitution_attempt) {
                return Unproven::new(ATTEMPT_NOT_ATTEMPT);
            }
            let start = feeds.partition_point(|f| (f.key, f.digest) < (key, d));
            let mut mine =
                feeds[start..].iter().take_while(|f| f.key == key && f.digest == d).peekable();
            if mine.peek().is_none() {
                return Unproven::new(ATTEMPT_NO_FEED);
            }
            for f in mine {
                match &f.holders {
                    Err(why) => {
                        debug_assert!(
                            UNPROVEN_REASONS.contains(why),
                            "a walk word not listed: {why}"
                        );
                        return Unproven::new(why);
                    }
                    Ok(holders) if holders.is_empty() && f.outers.is_empty() => {
                        return Unproven::new(ATTEMPT_NO_HOLDER);
                    }
                    Ok(holders) => {
                        if let Some(&h) = holders.iter().find(|&&h| !equal(h)) {
                            return Unproven { holder: Some(h), ..Unproven::new(holder(h)) };
                        }
                    }
                }
            }
        }
    }
    Unproven::new(OUTER_UNPROVEN)
}

/// §4 step 3 and step 2r over the derived multiset `V`.
#[allow(clippy::too_many_arguments)]
fn compare_derived(
    derived: &[(Digest, &[Occ<'_>], &[Occ<'_>])],
    step4: &[Digest],
    alt_keys: &[Digest],
    exemptions: &Exemptions,
    relaxed: Option<&RelaxedContext<'_>>,
    findings: &mut Vec<Finding>,
    accepted: &mut Vec<Accepted>,
    relaxed_stats: &mut RelaxedStats,
    parents: &HashMap<Digest, (bool, bool)>,
    attempts: &mut Vec<Digest>,
    one_sided_derived: &mut Vec<OneSidedDerived>,
    unproven: &mut Vec<(Digest, Unproven)>,
    lost: &mut Vec<Digest>,
    found_differs: &mut Vec<Digest>,
    recorded_part_differs: &mut u64,
) -> Result<(u64, u64, u64), CompareError> {
    let (mut only_pre, mut only_post) = (0u64, 0u64);
    let mut operands_one_sided = 0u64;
    // WP-345's discharge of a determinate failed attempt through the
    // selection it fed needs only a context, with or without a namespace
    // rule (WP-289).
    let discharge = relaxed.is_some();
    for &(key, pk, qk) in derived {
        // An indeterminate unit on either side, also on one side only.
        if pk.iter().chain(qk).any(|o| o.indeterminate) {
            findings.push(indeterminate(FindingKind::DerivedIndeterminate, key, pk, qk));
            *recorded_part_differs +=
                u64::from(recorded_differs(pk, qk) || emitted_in_one_image(pk, qk));
            // WP-299 requires a namespace rule to list a one-sided
            // indeterminate failed attempt for step 5's R4. The finding stays.
            if relaxed.is_some_and(|cx| cx.has_namespace_rule)
                && pk.is_empty() != qk.is_empty()
                && pk.iter().chain(qk).all(|o| o.substitution_attempt)
            {
                lost.push(key);
            }
            continue;
        }
        let (r, a) = differences(pk, qk);
        match (r.is_empty(), a.is_empty()) {
            (true, true) => {}
            (false, false) => {
                let attempt = pk.iter().chain(qk).any(|o| o.substitution_attempt);
                let cx = relaxed.filter(|_| !attempt);
                let d = (&r[..], &a[..]);
                let step = derived_2r(key, pk, qk, d, alt_keys, cx, exemptions, relaxed_stats)?;
                // Whether the records show that only what could be found differs.
                let sets_only = matches!(step, Step2r::SetsOnly { .. });
                if let Step2r::Accepted(acc) = step {
                    accepted.push(*acc);
                    continue;
                }
                // A failed attempt that differs: decided once every key
                // is compared, through the selection it fed (WP-345).
                if discharge && attempt {
                    attempts.push(key);
                    continue;
                }
                if attempt {
                    unproven.push((key, Unproven::new(ATTEMPT_NO_CONTEXT)));
                } else if !sets_only {
                    found_differs.push(key);
                }
                findings.push(difference(FindingKind::DerivedChanged, key, pk, qk));
            }
            // Step 4 took the key: it is a difference, not a count.
            _ if step4.binary_search(&key).is_ok() => {}
            // A missing counterpart never discharges a recorded failed
            // attempt: only the selection it fed, unchanged, does (WP-345).
            _ if pk.iter().any(|o| o.substitution_attempt && r.contains(&o.digest))
                || qk.iter().any(|o| o.substitution_attempt && a.contains(&o.digest)) =>
            {
                if discharge {
                    attempts.push(key);
                } else {
                    unproven.push((key, Unproven::new(ATTEMPT_NO_CONTEXT)));
                    findings.push(difference(FindingKind::DerivedChanged, key, pk, qk));
                }
            }
            // An operand unit on one side only (WP-156 fix round 5): a
            // difference unless its parent is on that side only too.
            (r_empty, _)
                if pk.iter().chain(qk).any(|o| o.operand)
                    && !removed_with_parent(parents, key, !r_empty) =>
            {
                findings.push(difference(FindingKind::DerivedChanged, key, pk, qk));
                found_differs.push(key);
                operands_one_sided += 1;
            }
            // Emitted unreferenced (WP-155): a finding, once per key.
            (false, true) if emitted(pk, &r) => {
                findings.push(difference(FindingKind::DerivedOnlyPre, key, pk, qk));
            }
            (true, false) if emitted(qk, &a) => {
                findings.push(difference(FindingKind::DerivedOnlyPost, key, pk, qk));
            }
            (false, true) => {
                only_pre += 1;
                let file = first_file(pk, |o| o.differs)
                    .or_else(|| first_file(pk, |_| true))
                    .unwrap_or_default()
                    .to_vec();
                one_sided_derived.push(OneSidedDerived {
                    side: OneSidedSide::Pre,
                    key,
                    file,
                    name: String::new(),
                    site_file: Vec::new(),
                    line: 0,
                    column: 0,
                });
            }
            (true, false) => {
                only_post += 1;
                let file = first_file(qk, |o| o.differs)
                    .or_else(|| first_file(qk, |_| true))
                    .unwrap_or_default()
                    .to_vec();
                one_sided_derived.push(OneSidedDerived {
                    side: OneSidedSide::Post,
                    key,
                    file,
                    name: String::new(),
                    site_file: Vec::new(),
                    line: 0,
                    column: 0,
                });
            }
        }
    }
    Ok((only_pre, only_post, operands_one_sided))
}

/// Whether the units of one key, `pk` in the pre-image and `qk` in the
/// post-image, are the same: all determinate, and equal multisets.
fn unit_equal(pk: &[Occ<'_>], qk: &[Occ<'_>]) -> bool {
    if pk.iter().chain(qk).any(|o| o.indeterminate) {
        return false;
    }
    let (r, a) = differences(pk, qk);
    r.is_empty() && a.is_empty()
}

/// §4 step 3 for a failed substitution attempt `key` whose units differ
/// (`pk`, `qk`; WP-345): whether every unit that one image has and the
/// other has not is a failed attempt whose selection places that image's
/// walk proves (`AttemptFeed::holders` is `Ok`), and every unit of their
/// holders is the same in both images (`equal`: equal units, or a pair
/// step 2r accepted, or a key among no group compared). The relaxed-pair
/// rule (§4 step 2r) accepts a set that lost a candidate while the
/// selection is the same; this accepts the attempt the lost candidate
/// left, on the same evidence.
///
/// `Some` with the keys of the substitutions those units were made in
/// (`AttemptFeed::outers`, WP-391), which [`outers_proven`] decides;
/// `None` when the key is not proven. With `attempt` false, `key` is an
/// outer key of one image only (WP-391): its units need not be attempts.
fn attempt_proven(
    key: Digest,
    pk: &[Occ<'_>],
    qk: &[Occ<'_>],
    cx: &RelaxedContext<'_>,
    equal: &dyn Fn(Digest) -> bool,
    attempt: bool,
) -> Option<Vec<Digest>> {
    let (r, a) = differences(pk, qk);
    let mut outers = Vec::new();
    for (occs, unmatched, feeds) in [(pk, &r, cx.pre_attempts), (qk, &a, cx.post_attempts)] {
        for &d in unmatched {
            if attempt && !occs.iter().filter(|o| o.digest == d).all(|o| o.substitution_attempt) {
                return None;
            }
            outers.extend(attempt_holders_equal(key, d, feeds, equal)?);
        }
    }
    outers.sort_unstable();
    outers.dedup();
    Some(outers)
}

/// Whether the image's feeds of attempt unit `(key, digest)` all prove
/// their places, through holders that `equal` holds of: `Some` with the
/// keys of the substitutions it was made in, `None` when a feed proves
/// nothing, when one has neither a holder nor an outer key, or when the
/// image gives none.
fn attempt_holders_equal(
    key: Digest,
    digest: Digest,
    feeds: &[AttemptFeed],
    equal: &dyn Fn(Digest) -> bool,
) -> Option<Vec<Digest>> {
    let start = feeds.partition_point(|f| (f.key, f.digest) < (key, digest));
    let mine = feeds[start..].iter().take_while(|f| f.key == key && f.digest == digest);
    let mut any = false;
    let mut outers = Vec::new();
    for f in mine {
        any = true;
        match &f.holders {
            Ok(holders)
                if !(holders.is_empty() && f.outers.is_empty())
                    && holders.iter().all(|&h| equal(h)) =>
            {
                outers.extend_from_slice(&f.outers);
            }
            Ok(_) | Err(_) => return None,
        }
    }
    any.then_some(outers)
}

/// §4 step 3, the substitutions an attempt was made in (WP-391): the keys
/// of `own` that are proven, given what [`attempt_proven`] gave each. A key
/// is proven when its own places are and every outer key is: a key of
/// `own` when it is proven, any other when its units are the same in both
/// images (`equal`). The least fixed point, so a key on a cycle, or whose
/// chain reaches an outer that is neither, is not proven.
fn outers_proven(
    own: &BTreeMap<Digest, Option<Vec<Digest>>>,
    equal: &dyn Fn(Digest) -> bool,
) -> BTreeSet<Digest> {
    let mut proven = BTreeSet::new();
    loop {
        let mut grew = false;
        for (&key, outers) in own {
            let Some(outers) = outers else { continue };
            if proven.contains(&key) {
                continue;
            }
            if outers
                .iter()
                .all(|o| if own.contains_key(o) { proven.contains(o) } else { equal(*o) })
            {
                proven.insert(key);
                grew = true;
            }
        }
        if !grew {
            return proven;
        }
    }
}

/// Where the parent of each one-sided operand unit of `derived` is
/// (§4 step 3, WP-156 fix round 5): the operand unit's key
/// ([`Key::operands_of`] of its parent's) with whether the pre-image and
/// the post-image have a unit of the parent among the groups given. A key
/// absent from the map has no parent among them: its parent's units are
/// in groups outside `G`, which both images have alike.
fn operand_parents(
    before: &Multisets<'_>,
    after: &Multisets<'_>,
    derived: &[(Digest, &[Occ<'_>], &[Occ<'_>])],
) -> HashMap<Digest, (bool, bool)> {
    let mut out: HashMap<Digest, (bool, bool)> = derived
        .iter()
        .filter(|(_, pk, qk)| {
            (pk.is_empty() || qk.is_empty()) && pk.iter().chain(*qk).any(|o| o.operand)
        })
        .map(|&(key, _, _)| (key, (false, false)))
        .collect();
    if out.is_empty() {
        return out;
    }
    for (image, m) in [(false, before), (true, after)] {
        for o in m.declared.iter().chain(&m.derived) {
            if let Some(at) = out.get_mut(&Key::operands_of(o.key).id()) {
                if image {
                    at.1 = true;
                } else {
                    at.0 = true;
                }
            }
        }
    }
    out
}

/// Whether the one-sided operand unit `key` (in the pre-image only when
/// `pre_only`, else in the post-image only) goes with its parent: the
/// parent has a unit, among the groups given, in that image and none in
/// the other. A parent among none of them is in both images.
fn removed_with_parent(
    parents: &HashMap<Digest, (bool, bool)>,
    key: Digest,
    pre_only: bool,
) -> bool {
    match parents.get(&key) {
        Some(&(pre, post)) => {
            if pre_only {
                pre && !post
            } else {
                post && !pre
            }
        }
        None => false,
    }
}

/// The keys of the members of class instances that differ, ascending (WP-908): of a
/// class with such members in both images, each that only one image has. A class that
/// one image alone has is left out: a candidate tried there may have made it.
pub fn contents_differ(pre: &[MemberContent], post: &[MemberContent]) -> Vec<Digest> {
    let classes = |rows: &[MemberContent]| rows.iter().map(|m| m.class).collect::<BTreeSet<_>>();
    let both: BTreeSet<Digest> = classes(pre).intersection(&classes(post)).copied().collect();
    let only = |a: &[MemberContent], b: &[MemberContent]| -> Vec<Digest> {
        a.iter()
            .filter(|m| both.contains(&m.class) && b.binary_search(m).is_err())
            .map(|m| m.key)
            .collect()
    };
    let differ: BTreeSet<Digest> = only(pre, post).into_iter().chain(only(post, pre)).collect();
    differ.into_iter().collect()
}

/// §4.4 (WP-112): the keys that have a names digest in both images and
/// whose names digests differ, ascending. A key with a names digest in one
/// image only gives nothing. `pre` and `post` are a `names` section's
/// `units`: strictly ascending by key (`spec/model.md` §8.7).
pub fn names_changed(pre: &[NamesEntry], post: &[NamesEntry]) -> Vec<Digest> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while let (Some(p), Some(q)) = (pre.get(i), post.get(j)) {
        match p.key.cmp(&q.key) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                if p.names != q.names {
                    out.push(p.key);
                }
                i += 1;
                j += 1;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// §6: verdicts

/// The verdict of a comparison: `mismatch` if it has a finding, else
/// `verified`; `findings` cut to the first `limit`.
pub fn verdict(comparison: Comparison, pre_shard: Digest, rules: Digest, limit: usize) -> Verdict {
    // Notes and accepted relaxed pairs are not findings (§4.4, §4 step 2r):
    // they take no part in the verdict.
    let Comparison {
        mut findings,
        only_pre,
        only_post,
        one_sided_derived: _,
        used,
        operands_one_sided: _,
        notes: _,
        accepted: _,
        sets_only: _,
        assertion_pairs: _,
        found_differs: _,
        relaxed_stats: _,
        unproven: _,
        indeterminate_attempts: _,
        recorded_part_differs: _,
    } = comparison;
    let total = findings.len() as u64;
    let kind = if findings.is_empty() { VerdictKind::Verified } else { VerdictKind::Mismatch };
    findings.truncate(limit);
    Verdict {
        kind,
        pre: pre_shard,
        rules,
        reason: String::new(),
        only_pre,
        only_post,
        used,
        total,
        findings,
    }
}

/// The verdict when `at_sums` is `Equal` (§4.1 step 1): `verified`, with
/// no finding, no count and nothing used.
pub fn verified(pre_shard: Digest, rules: Digest) -> Verdict {
    Verdict {
        kind: VerdictKind::Verified,
        pre: pre_shard,
        rules,
        reason: String::new(),
        only_pre: 0,
        only_post: 0,
        used: Vec::new(),
        total: 0,
        findings: Vec::new(),
    }
}

/// An `unverifiable` verdict. `reason` is cut to at most `REASON_MAX`
/// bytes at a character boundary; an empty one becomes `NO_REASON`.
pub fn unverifiable(reason: &str, pre_shard: Digest, rules: Digest) -> Verdict {
    let mut end = reason.len().min(REASON_MAX);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    let reason = if end == 0 { NO_REASON } else { &reason[..end] };
    Verdict {
        kind: VerdictKind::Unverifiable,
        pre: pre_shard,
        rules,
        reason: reason.to_owned(),
        only_pre: 0,
        only_post: 0,
        used: Vec::new(),
        total: 0,
        findings: Vec::new(),
    }
}
