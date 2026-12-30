//! The run of the verify phase (`spec/verify.md` §7): the state of each
//! selected observer, the run's verdict, and the report (§7.1) in JSON and
//! text. Work package WP-055; the interface is §7.3.
//!
//! Pure and part of the trusted base: what a person reads as "verified" is
//! decided here. The rule every function keeps is that nothing it is not
//! sure of becomes `verified`: a shard that breaks an invariant of its
//! format, a verdict whose counters are missing or disagree with it, and a
//! shard of another observer or round are all `failed`.
//!
//! [`Report::add`] keeps what the report needs of a shard (its state, its
//! listed findings folded into groups, its used exemptions) and drops the
//! shard.
//!
//! M2 (WP-070, `spec/verify.md` §9.3 to §9.5, §10.3, §10.5, §10.6) adds
//! the two conditions over all observers: agreement (stale observers and
//! unused rules, from each shard's `rule_use`) and the spelled entities
//! (the fold of each shard's `spellings`, [`crate::spelling`]); and to
//! "this run's shard" what a shard alone decides of it (its `binding`, the
//! presence of `rule_use` and `spellings`). The verdict is [`combine`] of
//! M1's. A run with a tree image and no rule gives M1's report, byte for
//! byte; its shards, like every other run's, carry the run's `binding`
//! (WP-114 removed the exception of a tree image and no rule).
//!
//! WP-114 (§9.3): a `verified` or `mismatch` verdict is believed only
//! against the map shard the run reads, by content id ([`MapShard`]); and
//! every refusal of the state table says why.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use slip_model::agreement::{How, RuleUse};
use slip_model::declared::{Declared, ExistingLocal};
use slip_model::differing::DifferingRow;
use slip_model::json::Value;
use slip_model::names::NameNote;
use slip_model::overlay::ObligationAt;
use slip_model::relaxed::{CHANGED_EXPOSED, CHANGED_OWNED, UnwitnessedPattern};
use slip_model::text_escape::escape;
use slip_model::verdict::{
    AttemptBlame, BlameClass, ByOutcome, Finding, FindingKind, NotWaived, OneSidedDerivedSection,
    OneSidedSide, Site, Verdict, VerdictKind, Where,
};
use slip_model::{Binding, Digest, Overlay, Phase, Shard, Status};

use crate::ownership::{ConflictKind, OwnershipFoldResult, UnkeyableKind};
use crate::spelling::{Fold, Outcome};

pub mod acceptance;
mod created;
pub mod migration;
pub mod skipped_includes;

/// The report's format name (§7.1).
const REPORT: &str = "slip.verify.v1";

/// How many finding groups and `not_verified` lines the text shows (§7.1).
const TEXT_MAX: usize = 100;
/// The most entities of one kind the text lists under a `stale` line
/// (WP-220 fix round 2).
const ENTITIES_TEXT_MAX: usize = 16;

/// The report member, and the finding kind under `--strict-names`, of a
/// note (§7.1, WP-112).
const NAMES_CHANGED: &str = "names_changed";

/// The finding kind under `--strict-strings` (`spec/verify.md` §6, §7.1,
/// `m4-trusted-base-gaps.md` §4.3; WP-188).
const STRINGS_CHANGED: &str = "strings_changed";

/// Accepted changes to stringized literals in dependent calls.
pub const DEFERRED_STRINGS: &str = "verify.relaxed.deferred_strings";
/// Of those, the sites with no concrete instantiation in this command.
pub const UNWITNESSED_STRINGS: &str = "verify.relaxed.unwitnessed_strings";

/// How many `rebuilt file` lines the text shows (WP-118 R7.3).
const REBUILT_FILE_MAX: usize = 100;

/// How many `hint:` lines the text shows (WP-118 R1.3).
const HINT_MAX: usize = 20;

/// Each hinted file with its positions (and their main files) that did
/// not verify.
type Shown<'a> = Vec<(&'a Vec<u8>, Vec<(&'a u64, &'a Vec<u8>)>)>;

/// The fold of section 33 (`rebuilt_use`, WP-118 R7.3) over every `ok`
/// verify shard the state table accepts with a verdict, whatever the
/// verdict (an entry only `unverifiable` observers relied on is not
/// unused).
#[derive(Clone, Debug, Default)]
struct RebuiltFold {
    /// `Declared.files.rebuilt`, in its order.
    entries: Vec<Vec<u8>>,
    /// Per entry: the observers whose `relied` names it.
    relied: Vec<u64>,
    /// By `(file, rule)`: the observers with the row, and each count the
    /// greatest over them.
    declares: BTreeMap<(Vec<u8>, u64), DeclaresRow>,
    /// By hinted file: the plan positions whose shard hints it, with
    /// their main files.
    hints: BTreeMap<Vec<u8>, BTreeMap<u64, Vec<u8>>>,
    /// The plan positions with a hint whose state is `mismatch`.
    mismatch: BTreeSet<u64>,
    /// The command directory of the positions with a hint
    /// ([`Report::directory_at`]).
    directories: BTreeMap<u64, Vec<u8>>,
}

#[derive(Clone, Copy, Debug, Default)]
struct DeclaresRow {
    observers: u64,
    mapped: u64,
    left: u64,
    left_kept: u64,
}

/// The state of one selected observer (§7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Verified,
    Unchanged,
    Mismatch,
    NotParsed,
    Unverifiable,
    NeverParsed,
    Failed,
}

impl State {
    /// In the order of the table of §7, which is the order of the report.
    pub const ALL: [State; 7] = [
        State::Verified,
        State::Unchanged,
        State::Mismatch,
        State::NotParsed,
        State::Unverifiable,
        State::NeverParsed,
        State::Failed,
    ];

    /// Its name in the report.
    pub fn name(self) -> &'static str {
        match self {
            State::Verified => "verified",
            State::Unchanged => "unchanged",
            State::Mismatch => "mismatch",
            State::NotParsed => "not_parsed",
            State::Unverifiable => "unverifiable",
            State::NeverParsed => "never_parsed",
            State::Failed => "failed",
        }
    }

    /// Its index in [`State::ALL`].
    fn index(self) -> usize {
        match self {
            State::Verified => 0,
            State::Unchanged => 1,
            State::Mismatch => 2,
            State::NotParsed => 3,
            State::Unverifiable => 4,
            State::NeverParsed => 5,
            State::Failed => 6,
        }
    }
}

/// The counters of §7.2 by kind, in the order of `FindingKind`'s numbers.
const BY_KIND: [(FindingKind, &str); FindingKind::COUNT] = [
    (FindingKind::Changed, "verify.findings.changed"),
    (FindingKind::Removed, "verify.findings.removed"),
    (FindingKind::Added, "verify.findings.added"),
    (FindingKind::Indeterminate, "verify.findings.indeterminate"),
    (FindingKind::DerivedChanged, "verify.findings.derived_changed"),
    (FindingKind::DerivedIndeterminate, "verify.findings.derived_indeterminate"),
    (FindingKind::DerivedOnlyPre, "verify.findings.derived_only_pre"),
    (FindingKind::DerivedOnlyPost, "verify.findings.derived_only_post"),
    (FindingKind::SideEffectUnplaced, "verify.findings.side_effect_unplaced"),
];

/// The number of a finding kind in the format, as an index of [`BY_KIND`].
fn kind_index(kind: FindingKind) -> usize {
    match kind {
        FindingKind::Changed => 0,
        FindingKind::Removed => 1,
        FindingKind::Added => 2,
        FindingKind::Indeterminate => 3,
        FindingKind::DerivedChanged => 4,
        FindingKind::DerivedIndeterminate => 5,
        FindingKind::DerivedOnlyPre => 6,
        FindingKind::DerivedOnlyPost => 7,
        FindingKind::SideEffectUnplaced => 8,
    }
}

/// The name of a finding kind (`spec/verify.md` §6).
pub(crate) fn kind_name(kind: FindingKind) -> &'static str {
    match kind {
        FindingKind::Changed => "changed",
        FindingKind::Removed => "removed",
        FindingKind::Added => "added",
        FindingKind::Indeterminate => "indeterminate",
        FindingKind::DerivedChanged => "derived_changed",
        FindingKind::DerivedIndeterminate => "derived_indeterminate",
        FindingKind::DerivedOnlyPre => "derived_only_pre",
        FindingKind::DerivedOnlyPost => "derived_only_post",
        FindingKind::SideEffectUnplaced => "side_effect_unplaced",
    }
}

/// The cause of each listed finding of `verdict`, from `shard`'s `causes`
/// section (§4 step 5 "Causes", WP-279), in the verdict's order: `None`
/// for a finding the section does not list, or without the section.
fn finding_causes<'a>(shard: Option<&'a Shard>, verdict: &Verdict) -> Vec<Option<&'a str>> {
    let mut out = vec![None; verdict.findings.len()];
    if let Some(c) = shard.and_then(|s| s.causes.as_ref()) {
        for f in &c.findings {
            let name = usize::try_from(f.cause).ok().and_then(|at| c.names.get(at));
            let slot = usize::try_from(f.finding).ok().and_then(|at| out.get_mut(at));
            if let (Some(name), Some(slot)) = (name, slot) {
                *slot = Some(name.as_str());
            }
        }
    }
    out
}

/// A group's `cause` (WP-279), `field` and `reason` (WP-287) lines of
/// §7.1's text, each only when the group has it.
fn group_detail_text(g: &FindingGroup, out: &mut String) {
    for (word, v) in [("cause", &g.cause), ("field", &g.field), ("reason", &g.reason)] {
        if let Some(v) = v {
            let _ = writeln!(out, "  {word} {v}");
        }
    }
    if let Some(a) = g.attempt {
        for (word, key) in [("holder", a.holder), ("outer", a.outer)] {
            if let Some(k) = key {
                let _ = writeln!(out, "  {word} {k}");
            }
        }
    }
}

/// What a listed finding's shard says of it: its cause (section 66,
/// WP-279), its field and reason (section 67, WP-287).
#[derive(Clone, Copy, Debug, Default)]
struct About<'a> {
    cause: Option<&'a str>,
    field: Option<&'a str>,
    reason: Option<&'a str>,
    attempt: Option<AttemptBlame>,
}

/// The field and reason of each listed finding of `verdict`, from
/// `shard`'s `blame` section (§4 step 5 "Blame", WP-287), in the
/// verdict's order; `None` for a finding the section does not list, or
/// without the section.
fn finding_blame<'a>(shard: Option<&'a Shard>, verdict: &Verdict) -> Vec<About<'a>> {
    let mut out = vec![About::default(); verdict.findings.len()];
    if let Some(b) = shard.and_then(|s| s.blame.as_ref()) {
        for (list, reason) in [(&b.fields, false), (&b.reasons, true)] {
            for f in list {
                let name = usize::try_from(f.name).ok().and_then(|at| b.names.get(at));
                let slot = usize::try_from(f.finding).ok().and_then(|at| out.get_mut(at));
                if let (Some(name), Some(slot)) = (name, slot) {
                    if reason {
                        slot.reason = Some(name.as_str());
                    } else {
                        slot.field = Some(name.as_str());
                    }
                }
            }
        }
        for a in &b.attempts {
            if let Some(slot) = usize::try_from(a.finding).ok().and_then(|at| out.get_mut(at)) {
                slot.attempt = Some(*a);
            }
        }
    }
    out
}

/// The value of the counter `name` of `shard`, if it has one. The counters
/// of a validated shard are strictly ascending by name: one value at most.
fn counter(shard: &Shard, name: &str) -> Option<u64> {
    shard.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

/// The counts of the verdict's findings by kind (§7.2), checked against the
/// verdict: `Err` (the reason, WP-114) if one of the nine is missing, if
/// they do not add up to `total`, if `verify.findings` is missing or is
/// not `total` (the job writes it with every verdict, §7.2), or if the
/// verdict lists more findings of a kind than its counter says.
fn counts_by_kind(shard: &Shard, verdict: &Verdict) -> Result<[u64; FindingKind::COUNT], String> {
    let mut counts = [0u64; FindingKind::COUNT];
    for (i, (_, name)) in BY_KIND.iter().enumerate() {
        counts[i] =
            counter(shard, name).ok_or_else(|| format!("the shard has no counter {name}"))?;
    }
    let sum = counts.iter().try_fold(0u64, |a, &c| a.checked_add(c));
    if sum != Some(verdict.total) {
        let sum = sum.map_or_else(|| "at least 2^64".to_owned(), |n| n.to_string());
        return Err(format!(
            "the shard's counters by kind add up to {sum}, not its verdict's total {}",
            verdict.total
        ));
    }
    let Some(findings) = counter(shard, "verify.findings") else {
        return Err("the shard has no counter verify.findings".to_owned());
    };
    if findings != verdict.total {
        return Err(format!(
            "the shard's counter verify.findings is {findings}, not its verdict's total {}",
            verdict.total
        ));
    }
    let mut listed = [0u64; FindingKind::COUNT];
    for f in &verdict.findings {
        listed[kind_index(f.kind)] += 1;
    }
    if let Some(i) = (0..FindingKind::COUNT).find(|&i| listed[i] > counts[i]) {
        return Err(format!(
            "the shard's verdict lists {} findings of kind {}, its counter {}",
            listed[i],
            kind_name(BY_KIND[i].0),
            counts[i]
        ));
    }
    Ok(counts)
}

/// The rule of the tier that refused a `mismatch` shard (§7.2, WP-342):
/// `r1` to `r5` or `inputs`, from its counter
/// `verify.outcome.refused.<rule>`, if it has one.
fn tier_refusal(shard: &Shard) -> Option<String> {
    shard.counters.iter().find_map(|c| {
        c.name.strip_prefix("verify.outcome.refused.").filter(|_| c.value > 0).map(str::to_owned)
    })
}

/// The entities of `rule` that `shard` does not list and that have no
/// ownership row (§9.1, WP-571).
fn rowless(shard: &Shard, rule: u64) -> u64 {
    counter(shard, &format!("{}.{rule}", RuleUse::UNLISTED_ROWLESS)).unwrap_or(0)
}

/// The *definite* findings of a `mismatch` verdict: the one list of what
/// rejects its reader at the publication gate, unless Kiln clears it as a
/// dropped nomination (`spec/migrate.md` §8; WP-250, WP-609). The gate, its
/// repairs and the ladders' blame all read this.
///
/// A definite finding says that something changed: a `changed`, `removed`
/// or `added` unit, and a derived one: `derived_changed`, `derived_only_pre`
/// or `derived_only_post`. The front end instantiated a derived unit from a
/// pattern that itself compares equal, so it is the only witness that a
/// dependent use selects another entity, or that an instantiation that runs
/// or is emitted without a call starts or stops. No derived unit is left
/// out: an operand or a substitution names what an answer was made of.
///
/// A `side_effect_unplaced` finding (WP-631) is definite too: nothing in the
/// image places its effect on the program. No tier waives it.
///
/// An indeterminate finding says that something was not recorded, which is
/// evidence and no rejection: the image is published, and the summary names
/// the reader as not verified. It is definite only where the part that was
/// recorded differs, or a definition that a program can miss is in one image
/// only ([`RECORDED_PART_COUNTER`]).
struct Definite<'a> {
    /// How many there are, listed or not.
    count: u64,
    findings: &'a [Finding],
    /// Its indeterminate findings whose recorded part differs, listed or not.
    recorded: u64,
    /// Whether the shard's own tier waived its derived and indeterminate
    /// findings (section 49). The tier alone, not the run's: an unparsed
    /// reader elsewhere can void the run's outcome, and says nothing about
    /// this shard.
    waived: bool,
}

impl<'a> Definite<'a> {
    fn of(shard: Option<&Shard>, verdict: &'a Verdict, counts: &[u64; FindingKind::COUNT]) -> Self {
        let mut definite = Self {
            count: 0,
            findings: &verdict.findings,
            recorded: shard.and_then(|s| counter(s, RECORDED_PART_COUNTER)).unwrap_or(0),
            waived: shard.is_some_and(|s| s.by_outcome.is_some()),
        };
        if definite.waived {
            definite.recorded = 0;
        }
        definite.count = BY_KIND
            .into_iter()
            .filter(|&(kind, _)| definite.holds(kind))
            .map(|(kind, _)| counts[kind_index(kind)])
            .sum::<u64>()
            + definite.recorded;
        definite
    }

    /// The listed ones. The verdict does not say which of its indeterminate
    /// findings are the counted ones. So one that has the same digest in both
    /// images is left out, and any other is listed: also one with a digest in
    /// one image only, which is a definition that stands there alone or a unit
    /// that the other image records completely, and one without a digest, which
    /// stands for several such units in each image. That can list a unit too
    /// many, and rejects nothing, for `count` decides that.
    fn listed(&self) -> impl Iterator<Item = &'a Finding> + '_ {
        let equal = |f: &Finding| f.pre.is_some() && f.pre == f.post;
        let differs = move |f: &Finding| self.recorded > 0 && f.kind.has_cause() && !equal(f);
        self.findings.iter().filter(move |f| self.holds(f.kind) || differs(f))
    }

    fn holds(&self, kind: FindingKind) -> bool {
        match kind {
            FindingKind::Changed
            | FindingKind::Removed
            | FindingKind::Added
            | FindingKind::SideEffectUnplaced => true,
            FindingKind::DerivedChanged
            | FindingKind::DerivedOnlyPre
            | FindingKind::DerivedOnlyPost => !self.waived,
            FindingKind::Indeterminate | FindingKind::DerivedIndeterminate => false,
        }
    }
}

/// The finding kinds the outcome tier admits, one source each. A cleared
/// nomination accounts for one removal and one addition, or for one change
/// (a namespace alias). Matched pending defaults account for the direct
/// indeterminacies, and Rule S and the aliases (together `changes`) for the
/// direct and derived changes. The shard stores no count of their own for
/// the substitutions R2 to R4 waive, so they are the rest of the total.
/// Each other source has to match its own kinds exactly. A sum alone would
/// let a surplus of one source hide a finding that no rule covers. Only
/// the uncapped counters cover findings beyond the verdict's limit.
fn waiver_counts_agree(
    counts: &[u64; FindingKind::COUNT],
    defaults: u64,
    changes: u64,
    pairs: u64,
    total: u64,
) -> bool {
    let n = |kind| counts[kind_index(kind)];
    let derived = n(FindingKind::DerivedIndeterminate);
    n(FindingKind::Removed) == pairs
        && n(FindingKind::Added) == pairs
        && n(FindingKind::Indeterminate) == defaults
        && n(FindingKind::Changed).checked_add(n(FindingKind::DerivedChanged)) == Some(changes)
        && n(FindingKind::DerivedOnlyPre) == 0
        && n(FindingKind::DerivedOnlyPost) == 0
        && n(FindingKind::SideEffectUnplaced) == 0
        && derived.checked_add(defaults).and_then(|n| waived_total(n, changes, pairs))
            == Some(total)
}

/// The changed namespace aliases that R1 cleared.
fn aliases(b: &ByOutcome) -> u64 {
    b.nominations.iter().filter(|n| n.is_alias()).count() as u64
}

fn waived_total(indeterminate: u64, sites: u64, pairs: u64) -> Option<u64> {
    indeterminate.checked_add(sites)?.checked_add(pairs.checked_mul(2)?)
}

/// §7.1, §7.2 (WP-342, WP-291, WP-486, WP-492). Section 49 covers every
/// finding exactly once, each through the one rule that admits its kind
/// ([`waiver_counts_agree`]). The waived count must be the section's key
/// count. Without the section there is no waived count, though Rule S may
/// still have accepted sites. The decoder checks section 49 against the
/// mismatch verdict and its total.
fn by_outcome_agrees(
    shard: &Shard,
    verdict: &Verdict,
    counts: &[u64; FindingKind::COUNT],
) -> Result<(), String> {
    let waived = counter(shard, "verify.outcome.waived");
    let Some(b) = &shard.by_outcome else {
        return match waived {
            None => Ok(()),
            Some(_) => Err("the shard has a counter verify.outcome.waived and no by_outcome \
                            section"
                .to_owned()),
        };
    };
    let aliases = aliases(b);
    let pairs = b.nominations.len() as u64 - aliases;
    let defaults = b
        .waived
        .iter()
        .find(|w| w.cause == crate::outcome::DEFAULT_PENDING && w.kind == "default_argument")
        .map_or(0, |w| w.keys);
    let sites = counter(shard, SITES_ACCEPTED_COUNTER).unwrap_or(0);
    let agree = sites
        .checked_add(aliases)
        .is_some_and(|n| waiver_counts_agree(counts, defaults, n, pairs, verdict.total));
    if !agree {
        return Err("the shard's by_outcome section disagrees with its findings by kind".into());
    }
    if !b.nominations.is_empty() {
        let pair_kinds: BTreeMap<_, _> =
            b.nominations.iter().flat_map(crate::outcome::sides_of).collect();
        let cleared = 2 * pairs + aliases;
        for f in &verdict.findings {
            let side = f.key.and_then(|k| pair_kinds.get(&k));
            // Without an accepted site every changed key is an alias of the section.
            let paired = matches!(f.kind, FindingKind::Removed | FindingKind::Added)
                || (f.kind == FindingKind::Changed && sites == 0);
            if side.map_or(paired, |kind| *kind != f.kind) {
                return Err("the shard's nomination pairs disagree with its listed findings".into());
            }
        }
        if counter(shard, NOMINATIONS_COUNTER) != Some(cleared)
            || counter(shard, NOMINATIONS_CLEAR_COUNTER) != Some(cleared)
            || counter(shard, NOMINATIONS_WITNESSED_COUNTER).unwrap_or(0) != 0
            || shard
                .counters
                .iter()
                .any(|c| c.name.starts_with(NOMINATION_GAP_COUNTER_PREFIX) && c.value != 0)
        {
            return Err("the shard's nomination pairs disagree with its witness counters".into());
        }
    }
    if waived != Some(b.keys) {
        return Err(format!(
            "the shard's by_outcome section waives {} keys and its counter \
             verify.outcome.waived is {}",
            b.keys,
            waived.map_or_else(|| "absent".to_owned(), |n| n.to_string())
        ));
    }
    Ok(())
}

/// The observer's map shard as the run reads it (§7, §9.3). `None` where
/// one is taken: absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapShard {
    /// A valid shard of phase `map`, round 0, of the observer: its status,
    /// and its content id, which a `verified` or `mismatch` verdict must
    /// name as its `pre` (WP-114: a map shard replaced within a round leaves
    /// a verdict made against another one's digests).
    Read { status: Status, id: Digest },
    /// Bytes at the map shard's address that are not that: they do not
    /// decode, or are of another observer, phase or round. Not `ok`.
    Unusable,
}

impl MapShard {
    /// Whether it is a map shard of status `ok`.
    fn is_ok(self) -> bool {
        matches!(self, MapShard::Read { status: Status::Ok, .. })
    }
}

/// What [`state`] knows of a shard.
struct Judged<'s> {
    state: State,
    /// For `Verified`, `Mismatch` and `Unverifiable`: the verdict and its
    /// counts by kind.
    verdict: Option<(&'s Verdict, [u64; FindingKind::COUNT])>,
    /// For a `Failed` shard the table refused (not one of status `failed`,
    /// whose own message stands): why (§7.1, WP-114).
    reason: Option<String>,
}

impl Judged<'_> {
    fn failed(reason: Option<String>) -> Self {
        Judged { state: State::Failed, verdict: None, reason }
    }
}

/// The name of a phase as the report says it.
fn phase_name(p: Phase) -> &'static str {
    match p {
        Phase::Map => "map",
        Phase::Verify => "verify",
    }
}

/// Whether the two walks of an observer have equal group sums, as a
/// multiset (`spec/verify.md` §4.1): `pre` its map shard, `post` its verify
/// shard. A shard with no `digests` has none to compare: not equal.
fn equal_group_sums(pre: &Shard, post: &Shard) -> bool {
    let sums = |s: &Shard| {
        s.digests.as_ref().map(|d| {
            let mut v: Vec<_> = d.groups.iter().map(slip_model::digests::Group::sum).collect();
            v.sort();
            v
        })
    };
    match (sums(pre), sums(post)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn judge(verify: Option<&Shard>, map: Option<MapShard>) -> Judged<'_> {
    let Some(shard) = verify else { return Judged::failed(None) };
    // A shard of another phase, or one that breaks an invariant of its
    // format, is nothing this run can read a result from.
    if shard.phase != Phase::Verify {
        return Judged::failed(Some(format!(
            "the shard is of phase {}, not verify",
            phase_name(shard.phase)
        )));
    }
    if let Err(e) = shard.validate() {
        return Judged::failed(Some(format!("the shard is not valid: {e}")));
    }
    match shard.outcome.status {
        Status::Failed => Judged::failed(None),
        Status::Diagnosed | Status::Rejected => {
            let state = if map.is_some_and(MapShard::is_ok) {
                State::NotParsed
            } else {
                State::NeverParsed
            };
            Judged { state, verdict: None, reason: None }
        }
        Status::Ok => {
            let Some(verdict) = &shard.verdict else {
                return Judged::failed(Some("the shard is ok and has no verdict".to_owned()));
            };
            let counts = match counts_by_kind(shard, verdict) {
                Ok(c) => c,
                Err(e) => return Judged::failed(Some(e)),
            };
            if let Err(e) = by_outcome_agrees(shard, verdict, &counts) {
                return Judged::failed(Some(e));
            }
            // A comparison is believed only against the pre shard the store
            // has now: an ok map shard, the one whose content id the
            // verdict names (WP-114). An `unverifiable` verdict is not
            // believed as a comparison (it may have compared, R1, G2, R2,
            // G3), so it is not held to this (§9.3).
            let state = match verdict.kind {
                VerdictKind::Verified => State::Verified,
                VerdictKind::Mismatch => State::Mismatch,
                VerdictKind::Unverifiable => State::Unverifiable,
            };
            if state != State::Unverifiable {
                let kind = if state == State::Verified { "verified" } else { "mismatch" };
                let refused = match map {
                    None => Some("the observer has no map shard".to_owned()),
                    Some(MapShard::Unusable) => Some(
                        "its map shard is there and is not a valid map shard of the observer"
                            .to_owned(),
                    ),
                    Some(MapShard::Read { status, .. }) if status != Status::Ok => {
                        Some(format!("its map shard is {}", status.name()))
                    }
                    Some(MapShard::Read { id, .. }) if id != verdict.pre => Some(format!(
                        "it was made against map shard {}, not the run's {}",
                        short(&verdict.pre),
                        short(&id)
                    )),
                    Some(MapShard::Read { .. }) => None,
                };
                if let Some(why) = refused {
                    return Judged::failed(Some(format!("the shard's verdict is {kind}: {why}")));
                }
            }
            Judged { state, verdict: Some((verdict, counts)), reason: None }
        }
    }
}

/// §7: `verify` is this run's shard of the observer (None: there is none, or
/// it is not this run's); `map` its map shard as the run reads it (None:
/// absent).
///
/// A shard that is not of phase `verify`, that `Shard::validate` rejects,
/// or whose verdict lacks the counters of §7.2 by kind or disagrees with
/// them (they must add up to `total`, `verify.findings` must be `total`
/// and present, and no kind may have more findings listed than counted)
/// is `Failed`; so is a `verified` or `mismatch` verdict when `map` is
/// absent, [`MapShard::Unusable`], not `ok`, or not the map shard the verdict names as its `pre`
/// (the pre shard it compared against is not the one the store has now;
/// the content id since WP-114). `Unchanged` is never returned: it is
/// decided without a shard (§5.5, not in M1).
pub fn state(verify: Option<&Shard>, map: Option<MapShard>) -> State {
    judge(verify, map).state
}

/// The run's verdict (§7): the one type, defined in `slip_model` because
/// the result (`spec/edits.md` §8.5) stores it and `slip_model` cannot
/// depend on this crate. Its `name()` is the name in the report.
pub use slip_model::result::RunVerdict;

/// A stale observer (§9.2): the rule's index in `Declared.rules`, the
/// observer, and its `direct` and `kept_via` counts for the rule (either
/// not 0; `kept_via` is a namespace rule's). The one type, as for
/// [`RunVerdict`]: the result (`spec/edits.md` §8.5) stores it.
pub use slip_model::result::Stale;

/// §9.3, §9.6: the verdict of the states, with the four conditions over all
/// observers. `NotVerified` if `states` is, or if `stale` (stale pairs),
/// `obligations_not_passed`, `ownership_conflicts` (ownership conflicts plus
/// unkeyable entries, WP-150 stage 3) or `ownership_pending` (observers whose
/// shard has section 44, WP-180 fix round 4) is not 0: each is a fact about
/// the post-image, like a `mismatch`, and makes the run not verified also when
/// other observers are `unverifiable` or `failed`. Else `states`.
pub fn combine(
    states: RunVerdict,
    stale: usize,
    obligations_not_passed: usize,
    ownership_conflicts: usize,
    ownership_pending: usize,
) -> RunVerdict {
    if states == RunVerdict::NotVerified
        || stale != 0
        || obligations_not_passed != 0
        || ownership_conflicts != 0
        || ownership_pending != 0
    {
        RunVerdict::NotVerified
    } else {
        states
    }
}

/// §9.3 (WP-290): whether an `ownership_pending` section (section 44)
/// bars the run. Decided from the declaration alone, never from the
/// consumer: exactly when `Declared.rules` holds a namespace rule, whose
/// mapping of a key depends on the part its file belongs to, so content a
/// skipped group hides can change which entities the rule moves. Under
/// rules that are all of other kinds a key maps by itself, and the section
/// is the limit `open_configuration` ([`acceptance::Limit`]): reported with
/// each opener, stored in the result, and barring neither tier.
pub fn ownership_pending_blocks(declared: &Declared) -> bool {
    declared.rules().rules().iter().any(|r| r.kind == slip_model::keys::KeyKind::Namespace)
}

/// §7: `NotVerified` if some state is `Mismatch` or `NotParsed`; else
/// `Verified` if there is at least one state and every one is `Verified`
/// or `Unchanged`; else `Incomplete` (also for no state at all).
pub fn run_verdict(states: &[State]) -> RunVerdict {
    if states.iter().any(|s| matches!(s, State::Mismatch | State::NotParsed)) {
        RunVerdict::NotVerified
    } else if !states.is_empty()
        && states.iter().all(|s| matches!(s, State::Verified | State::Unchanged))
    {
        RunVerdict::Verified
    } else {
        RunVerdict::Incomplete
    }
}

/// What the report says before any observer (§7.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub plan: Digest,
    pub round: u64,
    /// The content id of the `DECL` container.
    pub declared: Digest,
    pub rules: Digest,
    /// `(subject, post)` per root map, in the image's order; empty for the
    /// identity.
    pub image: Vec<(Vec<u8>, Vec<u8>)>,
    pub limit: u64,
    pub locate: u64,
    /// The number of observers of the plan.
    pub plan_observers: u64,
    /// The path of the run record.
    pub run: Vec<u8>,
}

/// The listed findings of one `(kind, key)` across observers (§7.1).
#[derive(Clone, Debug)]
struct FindingGroup {
    observers: u64,
    /// The plan position of the last observer counted, so that an observer
    /// listing a `(kind, key)` twice (only possible without a key) is
    /// counted once: one call's findings are folded together.
    last: u64,
    /// The main file of the first observer in plan order that lists it,
    /// and that observer's plan position.
    first: Vec<u8>,
    first_at: u64,
    /// The finding the group shows: of the first observer in plan order
    /// whose finding has a name, else of the first; and its position.
    shown: Finding,
    shown_at: u64,
    /// The cause of the shown finding, from its shard's `causes` section
    /// (§4 step 5 "Causes", WP-279); `None` for a finding that is not
    /// indeterminate or that the section does not list.
    cause: Option<String>,
    /// The field and the reason of the shown finding, from its shard's
    /// `blame` section (§4 step 5 "Blame", WP-287); `None` when the
    /// section does not list it.
    field: Option<String>,
    reason: Option<String>,
    attempt: Option<AttemptBlame>,
}

/// The run's determinate findings of one class (§7.1 `classes`, WP-287).
#[derive(Clone, Copy, Debug, Default)]
struct ClassRow {
    /// Observers whose `blame` section has the class.
    observers: u64,
    /// Their findings of the class, listed or not.
    keys: u64,
}

/// The run's indeterminate finding groups of one cause (§7.1 `causes`,
/// WP-279).
#[derive(Clone, Debug, Default)]
struct CauseRow {
    /// Observers that list a finding of the cause.
    observers: u64,
    /// The plan position of the last observer counted.
    last: Option<u64>,
}

/// One line of §7.1 `causes` (WP-279).
struct CauseLine<'a> {
    cause: Option<&'a str>,
    groups: u64,
    observers: u64,
    /// Of `groups`, those whose shown finding has `pre` equal to `post`.
    same: u64,
}

/// One entry of a not-verified observer's `not_waived` (§7.1, WP-279).
fn not_waived_json(n: &NotWaived) -> Value {
    obj(vec![
        ("rule", Value::Str(n.rule.clone())),
        ("cause", Value::Str(n.cause.clone())),
        ("kind", Value::Str(n.kind.clone())),
        ("keys", uv(n.keys)),
    ])
}

/// One `(rule, cause, kind)` of the run's `not_waived` (§7.1, WP-279).
#[derive(Clone, Copy, Debug, Default)]
struct NotWaivedRow {
    observers: u64,
    keys: u64,
}

/// A key noted `names_changed` by at least one observer (§7.1, WP-112).
#[derive(Clone, Debug)]
struct NameGroup {
    /// How many observers noted it.
    observers: u64,
    /// The main file of the first observer in plan order that noted it,
    /// and that observer's plan position.
    first: Vec<u8>,
    first_at: u64,
    /// The note shown: the first observer's in plan order.
    name: String,
    file: Vec<u8>,
}

/// A key noted `strings_changed` by at least one observer (`spec/verify.md`
/// §4.4, §7.1, `m4-trusted-base-gaps.md` §4.3; WP-188).
#[derive(Clone, Debug)]
struct StringGroup {
    /// How many observers accepted a changed string site for this key.
    observers: u64,
    /// The main file of the first observer in plan order that noted it,
    /// and that observer's plan position.
    first: Vec<u8>,
    first_at: u64,
    /// The note shown: the first observer's in plan order.
    name: String,
    file: Vec<u8>,
    /// Greatest changed string-site count (`Accepted::strings`) observed for
    /// this key across observers (order-free).
    count: u64,
}

#[derive(Clone, Debug)]
struct DeferredStrings {
    main: Vec<u8>,
    count: u64,
    unwitnessed: u64,
}

/// An entry of `not_verified` (§7.1).
#[derive(Clone, Debug)]
struct NotVerified {
    observer: Digest,
    main: Vec<u8>,
    state: State,
    message: String,
    findings: u64,
    indeterminate: u64,
    listed: u64,
    /// Of `findings`, the definite ones ([`Definite`]; WP-250, WP-609).
    definite: u64,
    /// Its indeterminate findings whose recorded part differs.
    recorded: u64,
    /// With D-1 verdicts, the listed findings that have a cause, by cause.
    causes: BTreeMap<String, u64>,
    /// Of `definite`, the differences on a nomination: a key whose every
    /// unit is a using-directive or a namespace alias (counter
    /// `verify.findings.nominations`). R1 checks a dropped pair separately.
    nominations: u64,
    /// Of `nominations`, the dropped nominations Kiln clears (counter
    /// `verify.findings.nominations_clear`, WP-255): a mismatch whose definite
    /// findings are all of them is not a definite rejection.
    nominations_clear: u64,
    /// When the tier refused the observer: what each rule did not waive,
    /// its shard's `causes` section's `not_waived` (WP-279).
    not_waived: Vec<NotWaived>,
    /// The classes of its determinate findings, its shard's `blame`
    /// section's `classes` (WP-287).
    classes: Vec<BlameClass>,
    /// Whether the image it was graded on read a file of the overlay
    /// ([`Report::overlay_read`], WP-287); `None` when that is not known.
    overlay_read: Option<bool>,
    /// The underlying verifier result when residue supplies the observer's grade.
    independent: Option<(State, String)>,
    /// A `mismatch`'s findings by kind, in the order of [`BY_KIND`]
    /// (`spec/verify.md` §7.4, WP-284).
    kinds: [u64; FindingKind::COUNT],
    /// A `mismatch`'s strict findings from notes (`--strict-names`,
    /// `--strict-strings`).
    notes: u64,
    /// The rule of the tier that refused the observer: the `<rule>` of its
    /// counter `verify.outcome.refused.<rule>` (§7.2), if it has one.
    tier_refused: Option<String>,
    /// Its undecided rows that are equal in both images, if the tier refused it
    /// for these and `differing_rows` alone ([`EQUAL_UNDECIDED_COUNTER`]); else 0.
    equal_undecided: u64,
    /// Its shard's section 56 (WP-799).
    differing_rows: Vec<DifferingRow>,
    /// Of a `mismatch`'s `derived_changed` findings, the expected
    /// consequences of declared changes ([`CONSEQUENCE_COUNTER`], §7.4).
    consequence: u64,
    /// Whether the tier would waive every other finding
    /// ([`CONSEQUENCE_ONLY_COUNTER`], §7.4).
    consequence_only: bool,
}

/// §9.3 (WP-220 fix round 2): the entities `rule_use.named` lists agree
/// with its counts. Per how, the rows and `named_more` add up to the
/// counts (`direct` and `kept_via` of `uses`, `unfit` of `kept`); per rule
/// (or kept key, for `kept_unfit`) the rows are no more than its count. A
/// shard whose rows disagree is not this run's: its observer is `failed`.
fn named_agrees(u: &RuleUse) -> Result<(), String> {
    let count = |how: How, rule: Option<u64>| -> u64 {
        match how {
            How::Direct | How::KeptVia => u
                .uses
                .iter()
                .filter(|x| rule.is_none_or(|r| x.rule == r))
                .map(|x| if how == How::Direct { x.direct } else { x.kept_via })
                .fold(0, u64::saturating_add),
            How::KeptUnfit => u
                .kept
                .iter()
                .filter(|k| rule.is_none_or(|r| k.index == r))
                .map(|k| k.unfit)
                .fold(0, u64::saturating_add),
        }
    };
    for how in How::ALL {
        let listed = u.named_of(how).count() as u64;
        let more = u.named_more[how.index()];
        let total = count(how, None);
        if listed.saturating_add(more) != total {
            return Err(format!(
                "the shard's rule_use names {listed} and {more} more {} entities; its counts say {total}",
                how.word()
            ));
        }
    }
    let mut rows: BTreeMap<(How, u64), u64> = BTreeMap::new();
    for n in &u.named {
        *rows.entry((n.how, n.rule)).or_default() += 1;
    }
    for (&(how, rule), &listed) in &rows {
        let n = count(how, Some(rule));
        if listed > n {
            return Err(format!(
                "the shard's rule_use names {listed} {} entities of {rule}; its count is {n}",
                how.word()
            ));
        }
    }
    Ok(())
}

/// The unlisted entities with no ownership row are among those a rule's
/// rows leave out (§9.1, WP-571). Run after [`named_agrees`].
fn rowless_agrees(shard: &Shard, u: &RuleUse) -> Result<(), String> {
    for x in &u.uses {
        let listed = u.named.iter().filter(|n| n.how != How::KeptUnfit && n.rule == x.rule);
        let more = x.direct.saturating_add(x.kept_via).saturating_sub(listed.count() as u64);
        let rowless = rowless(shard, x.rule);
        if rowless > more {
            return Err(format!(
                "the shard counts {rowless} unlisted entities of rule {} with no ownership row; its rows leave out {more}",
                x.rule
            ));
        }
    }
    Ok(())
}

/// A stale pair with the main file of its observer, for the report.
#[derive(Clone, Debug)]
struct StaleAt {
    stale: Stale,
    main: Vec<u8>,
    /// The entities its counts stand for (§9.1 `named`, WP-220 fix round
    /// 2): `direct` ones, then `kept_via` ones, as the shard lists them.
    entities: Vec<slip_model::agreement::Named>,
    /// How many of its `direct + kept_via` the shard did not list.
    entities_more: u64,
    /// Those of `entities_more` with no ownership row (WP-571).
    rowless_more: u64,
}

/// One observer's section 44 (`ownership_pending`, §9.3; WP-180 fix round
/// 4): the skipped-group causes its post-image walk dropped because no rule
/// matched a key of it, and their opener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAt {
    pub sites: Option<Digest>,
    pub observer: Digest,
    pub main: Vec<u8>,
    pub pending: slip_model::ownership::Pending,
}

/// Rule U's fold (`spec/verify.md` §5.5; [`Report::identical`]): over
/// the observers given with their pre shard that read no overlay file and
/// whose job compared (`verified` or `mismatch` before Rule U).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdenticalFold {
    /// Rule U made them `unchanged`.
    pub unchanged: u64,
    /// The `unchanged` ones whose comparison was `mismatch`: what the
    /// digests cannot decide has rows in the same bytes too. By plan
    /// position; their rows are in the shard. The report does not print it.
    pub overruled: BTreeMap<u64, Digest>,
    /// A rule matched a key of theirs (some `Use` with `via` not 0): the
    /// comparison's verdict stands.
    pub rule_matched: u64,
    /// The counter [`WALKS_DIFFER_COUNTER`]: of the `unchanged` ones, those
    /// whose two walks do not have equal group sums, by plan position, with
    /// their main file. Not empty is a determinism defect.
    pub walks_differ: BTreeMap<u64, Vec<u8>>,
}

/// The harness invariant of Rule U (`spec/verify.md` §5.5,
/// `spec/harness.md` §9.6): an observer Rule U calls `unchanged` has equal
/// group sums in its two walks. Must be 0.
pub const WALKS_DIFFER_COUNTER: &str = "verify.unchanged.walks_differ";

/// One read-only skipped conditional group site hidden by a command-line `-D`
/// definition or `-U` undefine, folded across the run's accepted `ok` verify
/// shards (`spec/verify.md` §2.1 limit (iii), §9.4; WP-180 limit (iii)
/// option (c)). Informational: does not refuse the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CmdlineSkippedAt {
    pub file: Vec<u8>,
    pub line: u64,
    pub column: u64,
    pub macros: Vec<String>,
    pub groups: u64,
    pub observers: u64,
    pub first_position: u64,
    pub first: Vec<u8>,
}

/// Per-site accumulator for section 47 (`cmdline_skipped`) in [`Report`].
#[derive(Clone, Debug)]
struct CmdlineSite {
    macros: BTreeSet<String>,
    groups: u64,
    observers: u64,
    first_at: u64,
    first: Vec<u8>,
}

/// Counter name for command-line-hidden read-only skipped conditional groups
/// (`spec/verify.md` §7.2, §9.6; WP-180 limit (iii) option (c)).
pub const CMDLINE_SKIPPED_COUNTER: &str = "verify.ownership.cmdline_skipped_groups";

/// Counter name for guard and once skips of read-only files that a
/// command-line `-D`, `-U` or forced include decided (Kiln's
/// `Inclusion::provenance` has `CMDLINE`; `spec/verify.md` §2.1 limit (iii),
/// §7.2; WP-247 fix round 1): counted, not refused.
pub const CMDLINE_ONCE_GUARD_COUNTER: &str = "verify.ownership.cmdline_once_guard_skips";

/// §7.2 (WP-250): of a shard's findings, the differences on a nomination
/// (a using-directive or namespace alias key),
/// written only when not 0.
pub const NOMINATIONS_COUNTER: &str = "verify.findings.nominations";

/// §7.2, §7.4 (WP-285): without a namespace rule, the string sites of the
/// pre-image a claim marks whose pre range is the name of a reference
/// written qualified (`::f`, `n::f`), which G-str does not hold (the
/// reason `string_qualified_name`); written only when not 0.
pub const STRING_QUALIFIED_COUNTER: &str = "verify.strings.qualified_name";

/// §4.5, §7.2 (Rule S, WP-291): the `derived_changed` findings of a
/// specialisation's definition that the verify job accepted by outcome
/// because the pattern holds a declared site and the specialisation,
/// holed at it, is aligned; written only when not 0. The observer is by
/// outcome at best (§7.4 `declared_site`).
pub const SITES_ACCEPTED_COUNTER: &str = "verify.sites.accepted";

/// Verify shard counter of a job over an overlay: 1 if the front end recorded
/// text for the assembler or a linkage name written as a string outside a
/// system header (§5.5) that could name what a move renames: an asm label, a
/// `weakref`, `alias` or `ifunc` attribute, an `asm` declaration or statement
/// (`slip_digest::has_linker_text`). Written only when not 0.
pub const LINKER_TEXT_COUNTER: &str = "verify.linker_text";

/// §7.2 (WP-291): the prefix of the counters of the specialisations that
/// hold a declared site and that Rule S did not accept, by reason
/// (`verify.sites.refused.<reason>`); written only when not 0.
pub const SITES_REFUSED_PREFIX: &str = "verify.sites.refused.";

/// §7.2 (WP-609): of a shard's indeterminate findings, those whose recorded
/// part differs between the images, or of which one image alone has an
/// emitted definition
/// ([`crate::compare::Comparison::recorded_part_differs`]), listed or not;
/// written only when not 0.
pub const RECORDED_PART_COUNTER: &str = "verify.findings.recorded_part_differs";

/// §7.2 (WP-794): of an observer that the tier refused, its undecided rows that
/// are equal in both images, if nothing speaks against it but these and the
/// rows of section 56 (WP-799, [`crate::outcome::undecided`]); written only
/// then and when not 0. No verdict and no tier reads it.
pub const EQUAL_UNDECIDED_COUNTER: &str = "verify.outcome.equal_undecided";

/// §7.2 (WP-908): the derived rows, and the members of class instances keyed by
/// their content, of which something that was found may differ
/// ([`crate::compare::Comparison::found_differs`]). Written when not 0, and as 0
/// for an observer with [`EQUAL_UNDECIDED_COUNTER`] or section 56, so that a shard
/// without it is told from one that says 0. No verdict and no tier reads it; no
/// comparison of compiled code accepts an observer without a 0.
pub const FOUND_DIFFERS_COUNTER: &str = "verify.relaxed.found_differs";

/// §7.2 (WP-982): 1 for an observer whose outcome digest (`spec/model.md` §8.16) was
/// taken of two parses that kept the table of the literals that builtin macros made. Then
/// no component `spelled_text` has a place in it. A digest without this counter, such as
/// one of an earlier version, does not say so. No verdict and no tier reads it.
pub const LITERAL_TABLE_COUNTER: &str = "verify.outcome_digest.literal_table";

/// §7.2 (WP-255): of the nominations, the findings of dropped nominations
/// (`outcome::dropped_directives`) whose post-image directives Kiln answers
/// with no witness reaching a moved declaration (nothing looks a moved
/// declaration up through them); written only when not 0.
pub const NOMINATIONS_CLEAR_COUNTER: &str = "verify.findings.nominations_clear";

/// §7.2 (WP-255): of the nominations, the findings of dropped nominations
/// whose post-image directives have witnesses reaching a moved declaration;
/// written only when not 0.
pub const NOMINATIONS_WITNESSED_COUNTER: &str = "verify.findings.nominations_witnessed";

/// §7.2 (WP-255): `verify.findings.nomination_gap.<reason>`, the findings
/// of dropped nominations whose directives Kiln cannot answer exactly, by
/// each reason of its gaps (Kiln `spec/ast.md` §18.16.7); written only when
/// not 0.
pub const NOMINATION_GAP_COUNTER_PREFIX: &str = "verify.findings.nomination_gap.";

/// §7.2, §7.4: of a shard's `derived_changed` findings, the expected
/// consequences of declared changes (`consequence`): a label, read by no
/// verdict and no tier; written only when not 0.
pub const CONSEQUENCE_COUNTER: &str = "verify.findings.consequence";

/// §7.2, §7.4: 1 when a shard has a consequence and the tier of §4 step 5
/// would waive every other finding of it: a label, the observer stays
/// where §4 put it; written only when not 0.
pub const CONSEQUENCE_ONLY_COUNTER: &str = "verify.outcome.consequence_only";

/// One folded group of unmarked one-sided derived keys (section 68,
/// `one_sided_derived`) across compared observers. Report-only.
#[derive(Clone, Debug)]
struct OneSidedGroup {
    side: OneSidedSide,
    key: Digest,
    file: Vec<u8>,
    name: String,
    site_file: Vec<u8>,
    line: u64,
    column: u64,
    observers: u64,
    first_pos: u64,
    first: Vec<u8>,
    /// `(name.is_empty(), index)`: total order for picking a deterministic,
    /// shard-order-independent representative that prefers a located entry.
    shown_rank: (bool, u64),
}

/// Per-cutter accumulator for section 64 (`read_only_cuts`) in [`Report`].
#[derive(Clone, Debug, Default)]
struct ReadOnlyCutFold {
    /// Plan position -> main file of observers whose shard reported this cutter.
    observers: BTreeMap<u64, Vec<u8>>,
    /// The cutter's files folded over every shard that listed it: the
    /// JSON's lists (§9.4).
    all: CutFiles,
    /// The cutter's files folded only over the shards of `mismatch` or
    /// stale observers that listed it: the text note's lists (§9.4, PR #69
    /// fix round 4).
    affected: CutFiles,
    /// Staleness due to a created import can be discharged by a later
    /// reader. Include these files only if that reader stays affected.
    pending: Vec<(u64, slip_model::ownership::ReadOnlyCut)>,
}

/// One cutter's `entered` and `tainted` files, folded over some shards
/// (a [`ReadOnlyCutFold`] scope).
#[derive(Clone, Debug, Default)]
struct CutFiles {
    /// Non-read-only boundary files entered directly through this cutter.
    entered: BTreeSet<Vec<u8>>,
    /// Greatest per-observer count of `entered` files omitted past `FILES_MAX`
    /// (order-independent across shards).
    entered_more: u64,
    /// Non-read-only files WP-180 guard-skip tainted by this cutter.
    tainted: BTreeSet<Vec<u8>>,
    /// Greatest per-observer count of `tainted` files omitted past `FILES_MAX`
    /// (order-independent across shards).
    tainted_more: u64,
}

impl CutFiles {
    /// Folds one shard's entry for the cutter.
    fn add(&mut self, c: &slip_model::ownership::ReadOnlyCut) {
        self.entered.extend(c.entered.iter().cloned());
        self.entered_more = self.entered_more.max(c.entered_more);
        self.tainted.extend(c.tainted.iter().cloned());
        self.tainted_more = self.tainted_more.max(c.tainted_more);
    }
}

/// Maximum number of root macros listed in the `cmdline_skipped` per-macro
/// breakdown (`spec/verify.md` §9.4; WP-180 limit (iii) N-g1).
pub const CMDLINE_BY_MACRO_MAX: usize = 20;

/// The overlay of a run of the overlay form (§9.5 `Report::overlay`).
#[derive(Clone, Debug)]
struct OverlayRun {
    id: Digest,
    overlay: Overlay,
    fold: Fold,
    residue_paths: BTreeSet<Vec<u8>>,
    residue_observers: BTreeSet<Digest>,
    /// By plan position: the observers with an answer that was left out
    /// because no edit reaches them (§10.3), and how many each has.
    base_readers: BTreeMap<u64, BaseReader>,
}

#[derive(Clone, Debug)]
struct BaseReader {
    observer: Digest,
    main: Vec<u8>,
    obligations: u64,
}

/// A file's identity on the file system: device and inode, links followed
/// ([`Report::identities`]).
pub type FileId = (u64, u64);

/// What [`Report::identities`] was given, and the overlay's part of it.
#[derive(Clone, Debug)]
struct Identities {
    ids: BTreeMap<Vec<u8>, FileId>,
    /// The identities of the overlay's files.
    overlaid: BTreeSet<FileId>,
    /// Of those, the files whose bytes the overlay changes.
    edited: BTreeSet<FileId>,
    /// The first overlay file with no identity in `ids`.
    unknown: Option<Vec<u8>>,
}

/// [`Report::command_files`], by observer.
type CommandFiles = BTreeMap<Digest, Result<Vec<Vec<u8>>, String>>;

/// Which edits reach a reader, for one overlay: what `Report::edit_reaches`
/// answers from. It can be asked after the report is gone.
#[derive(Clone, Debug, Default)]
pub struct EditReach {
    /// The round of the map shards that it is asked with.
    pre: u64,
    /// [`Report::migration_edits`]: only a file whose bytes change is an edit.
    migration: bool,
    identities: Option<Arc<Identities>>,
    command_files: Arc<CommandFiles>,
}

impl EditReach {
    /// Why an edit of `overlay` may reach `observer`, or `None`: the answer of
    /// `Report::edit_reaches`.
    pub fn why(&self, overlay: &Overlay, observer: &Digest, map: &Shard) -> Option<String> {
        self.walk(overlay, observer, map, None)
    }

    /// The same answer, with every file that `overlay` changes and the
    /// observer read, as the overlay spells it. No file is given for a reason
    /// that names none.
    pub fn files(
        &self,
        overlay: &Overlay,
        observer: &Digest,
        map: &Shard,
    ) -> (Option<String>, BTreeSet<Vec<u8>>) {
        let mut files = BTreeSet::new();
        let why = self.walk(overlay, observer, map, Some(&mut files));
        (why, files)
    }

    /// The first reason. Without `files` the walk ends there.
    fn walk(
        &self,
        overlay: &Overlay,
        observer: &Digest,
        map: &Shard,
        mut files: Option<&mut BTreeSet<Vec<u8>>>,
    ) -> Option<String> {
        if map.observer != *observer || map.phase != Phase::Map || map.round != self.pre {
            return Some(format!(
                "its map shard is not its shard of phase map, round {}",
                self.pre
            ));
        }
        if map.outcome.status != Status::Ok {
            return Some("its map shard is not ok".to_owned());
        }
        let Some(inputs) = &map.inputs else {
            return Some("its map shard has no inputs".to_owned());
        };
        let command_files = match self.command_files.get(observer) {
            None => &[][..],
            Some(Ok(files)) => files,
            Some(Err(why)) => {
                return Some(format!("the files of its command are not known: {why}"));
            }
        };
        // An input that had other bytes than the entry's `pre` is not known
        // to be identical.
        let edited = |path: &[u8], read: Option<&slip_model::FileRef>| {
            overlay.find(path).map(|at| &overlay.files[at]).filter(|f| {
                !self.migration
                    || f.pre != f.post
                    || read.is_some_and(|i| (i.size, i.content) != (f.pre.size, f.pre.content))
            })
        };
        let inputs = || {
            let read = inputs.iter().map(|i| (&i.path, Some(i)));
            read.chain(command_files.iter().map(|path| (path, None)))
        };
        let mut first = None;
        for (read, i) in inputs() {
            let Some(file) = edited(read, i) else { continue };
            first.get_or_insert_with(|| {
                format!("its map shard read the overlay's {}", String::from_utf8_lossy(read))
            });
            let Some(files) = &mut files else { return first };
            if file.pre != file.post {
                files.insert(file.path.clone());
            }
        }
        // By identity (`spec/edits.md` §8.2): a file of the overlay may be
        // read under another spelling (a hard link, a case-insensitive
        // volume).
        let Some(ids) = &self.identities else {
            return first.or_else(|| Some("the run gave no file identities".to_owned()));
        };
        // An overlay replaces existing files and creates none
        // (`spec/edits.md` §7.1): an entry with no identity is a path that
        // finds nothing, as a created file would be, which a lookup that
        // failed in the pre-image could find now (§5.5 (b)).
        if let Some(path) = &ids.unknown {
            first.get_or_insert_with(|| {
                format!("the overlay's {} has no identity", String::from_utf8_lossy(path))
            });
            if files.is_none() {
                return first;
            }
        }
        let edited = if self.migration { &ids.edited } else { &ids.overlaid };
        for (path, _) in inputs() {
            let why = match ids.ids.get(path) {
                None => format!("its input {} has no identity", String::from_utf8_lossy(path)),
                Some(id) if edited.contains(id) => {
                    if let Some(files) = &mut files {
                        let same = overlay.files.iter().filter(|f| {
                            f.pre != f.post && ids.ids.get(&f.path).is_some_and(|other| other == id)
                        });
                        files.extend(same.map(|f| f.path.clone()));
                    }
                    format!(
                        "its map shard read an overlay file as {}",
                        String::from_utf8_lossy(path)
                    )
                }
                Some(_) => continue,
            };
            first.get_or_insert(why);
            if files.is_none() {
                return first;
            }
        }
        first
    }
}

/// Fold check configuration for section 58 (`relaxed`, `spec/verify.md` §9.3,
/// `m4-trusted-base-gaps.md` §5.1; work package WP-187).
#[derive(Clone, Debug)]
struct RelaxedFold {
    /// Per rule index: whether the rule is a namespace rule (`KeyKind::Namespace`).
    namespace_rules: Vec<bool>,
    /// Whether `Declared.rules` contains at least one namespace rule.
    has_namespace_rule: bool,
    /// Whether the image is an overlay with spans (`OVLY` v2; false on v1).
    overlay_has_spans: bool,
}

impl RelaxedFold {
    fn new(declared: &Declared) -> Self {
        let namespace_rules: Vec<bool> = declared
            .rules()
            .rules()
            .iter()
            .map(|r| r.kind == slip_model::keys::KeyKind::Namespace)
            .collect();
        let has_namespace_rule = namespace_rules.iter().any(|&b| b);
        Self { namespace_rules, has_namespace_rule, overlay_has_spans: false }
    }
}

/// Folded G-pat witness state for one `(pattern, index)` across the run
/// (`spec/verify.md` §9.3, `m4-trusted-base-gaps.md` §3.3; WP-189).
#[derive(Clone, Debug)]
struct PatternSite {
    key: Digest,
    file: Vec<u8>,
    name: String,
    index: u64,
    witnessed: bool,
    all_owned: bool,
    participants: BTreeSet<u64>,
    first_at: u64,
}

/// Folded per-key note state for one accepted G-pat pattern key across the run
/// (`spec/verify.md` §7.1, §8 `pattern_accepted`; WP-189 SF4).
#[derive(Clone, Debug)]
struct PatternKeyEntry {
    file: Vec<u8>,
    name: String,
    observers: u64,
    sites: u64,
    first_at: u64,
    /// Some observer accepted a changed site of this key that carries an
    /// exposure (`CHANGED_EXPOSED`): only such keys get a `pattern_accepted`
    /// note (WP-189 FR2 N-d).
    exposed: bool,
}

/// Per-key note for a template pattern accepted via G-pat (`spec/verify.md`
/// §7.1, §8 `pattern_accepted`; WP-189 SF4), emitted so a reader sees every
/// pattern key to which the outside-run destination-overload limit applies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptedPatternNote {
    pub key: Digest,
    pub file: Vec<u8>,
    pub name: String,
    /// Number of folded observers that accepted this pattern key.
    pub observers: u64,
    /// Number of changed set sites on this pattern key (maximum across observers).
    pub sites: u64,
}

/// Cross-observer fold of section 58 accepted pattern differences (`WP-189`).
#[derive(Clone, Debug, Default)]
struct PatternsFold {
    accepted_keys: BTreeMap<Digest, PatternKeyEntry>,
    observers: u64,
    pairs: u64,
    sites: u64,
    /// Grouped by `(Accepted.pattern, ChangedSite.index)` so witness coverage
    /// is per changed site and over the run (`m4-trusted-base-gaps.md` §3.3).
    by_site: BTreeMap<(Digest, u64), PatternSite>,
    participants: BTreeMap<u64, (Digest, Vec<u8>)>,
    /// Some folded changed site, a set site or a deferred string site, has
    /// `CHANGED_OWNED`: the closed world backs it (`spec/verify.md` §1.1,
    /// §7.4; WP-284).
    any_owned: bool,
}

/// Summary of accepted G-pat pattern differences over a verify run
/// (`spec/verify.md` §7.1, §8, §9.3; `m4-trusted-base-gaps.md` §3.3; WP-189).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PatternsReport {
    /// Number of distinct pattern keys accepted via step 2r.
    pub accepted: u64,
    /// Number of folded observers with at least one accepted pattern difference.
    pub observers: u64,
    /// Total accepted pattern-pair records across folded observers.
    pub pairs: u64,
    /// Total changed sites across those records: set sites, and string sites
    /// that a pattern defers to its instantiations (WP-526).
    pub sites: u64,
    /// Per-key `pattern_accepted` notes for every distinct accepted pattern key
    /// with an exposed changed site (`CHANGED_EXPOSED`; WP-189 FR2 N-d: not for a
    /// record whose changed sites all lack the bit, which no producer writes
    /// since WP-189's interims were retired at Kiln pin `fba458ceb`),
    /// strictly ascending by `(file, name, key)` (WP-189 SF4).
    pub notes: Vec<AcceptedPatternNote>,
    /// Changed sites with `rows == 0` in every observer that accepted that
    /// `(pattern, index)` (`pattern_unwitnessed` residue), strictly ascending
    /// by `(key, index, file, name)`.
    pub unwitnessed: Vec<UnwitnessedPattern>,
}

/// Strict-mode flags set before the first `add` (`--strict-names`,
/// `--strict-strings`; `spec/verify.md` §7.1).
#[derive(Clone, Copy, Debug, Default)]
struct StrictMode {
    names: bool,
    strings: bool,
}

/// The declared premise, whether the selection could use it, and strict mode.
#[derive(Clone, Copy, Debug, Default)]
struct PatternPremise {
    declared: bool,
    requested: bool,
    strict: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct PatternResidue {
    sites: u64,
    cannot_waive: bool,
}

/// One kept key's fold (§9.2, WP-220 fix round 2): the folded observers
/// whose `rule_use` names it, and those with an entity of each state.
#[derive(Clone, Debug, Default)]
struct KeptSeen {
    seen: u64,
    held: u64,
    via: u64,
    unfit: u64,
    /// The name of an entity of the key some folded shard lists (§9.1
    /// `named`: a `via` or `unfit` one), the least.
    name: Option<String>,
}

/// One `verified-by-outcome` observer of the report (§7.1, WP-342): its
/// shard's section 49.
#[derive(Clone, Debug)]
struct ByOutcomeAt {
    observer: Digest,
    main: Vec<u8>,
    section: ByOutcome,
    /// It has no section 49: the records of the front end decide it
    /// (`spec/landed/verify/WP-948.md`), and `section` has only its count.
    fresh_name: bool,
}

/// Section 71 of one observer.
#[derive(Clone, Debug)]
struct FreshNameAt {
    observer: Digest,
    main: Vec<u8>,
    facts: slip_model::fresh_name::FreshName,
}

/// Section 71 of a shard, or the list of section 72.
fn fresh_facts(shard: &Shard) -> &[slip_model::fresh_name::FreshName] {
    match (&shard.fresh_name, &shard.fresh_names) {
        (Some(one), _) => std::slice::from_ref(one),
        (None, Some(list)) => list,
        (None, None) => &[],
    }
}

type OutcomeObservers<'a> = BTreeMap<u64, (Option<&'a ByOutcomeAt>, u64)>;

/// The authority recorded by the declaration, independent of which
/// places the worker could map (§2.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChangedScope {
    WholeEntity,
    Site,
}

impl ChangedScope {
    fn of(declared: &Declared) -> Self {
        if declared.site_scoped() { Self::Site } else { Self::WholeEntity }
    }

    fn name(self) -> &'static str {
        match self {
            Self::WholeEntity => "whole_entity",
            Self::Site => "site",
        }
    }
}

/// The report of one run (§7.1), built one observer at a time.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts of one run")]
pub struct Report {
    header: Header,
    /// The number of rules of `Declared.rules`.
    rules: usize,
    relaxed_fold: RelaxedFold,
    /// Per rule: whether some folded shard of this run used it (§9.2).
    used_rules: Vec<bool>,
    /// How many observers' `rule_use` was folded: those `verified` or
    /// `mismatch` (§9.3; an `unverifiable` shard's is checked only).
    rule_use_folded: u64,
    /// `Declared.kept`, and per key the folded observers whose
    /// `rule_use` says some entity has it, and those with an entity
    /// `held`, `via` and `unfit` (§9.2, WP-220 fix round 2): in that order.
    kept: Vec<Digest>,
    kept_seen: Vec<KeptSeen>,
    /// The round of the pre shards (§9.5 `pre_round`).
    pre: u64,
    overlay: Option<Box<OverlayRun>>,
    /// The stale pairs by `(rule, plan position)`.
    stale: BTreeMap<(u64, u64), StaleAt>,
    stale_count: usize,
    imports: created::Imports,
    /// `stale` flattened, made on demand and dropped by `add`.
    stale_flat: OnceCell<Vec<Stale>>,
    /// The fold's outcomes, made on demand and dropped by `add`.
    outcomes: OnceCell<Vec<Outcome>>,
    /// The observer and main file of every plan position that became the
    /// `first` of an obligation's failure.
    firsts: BTreeMap<usize, (Digest, Vec<u8>)>,
    scope: ChangedScope,
    changed: Vec<Digest>,
    created: Vec<Digest>,
    removed: Vec<Digest>,
    /// How many `add` calls there were.
    selected: u64,
    /// The plan positions and the observers added (§7.3: each at most once).
    positions: BTreeSet<u64>,
    observers: BTreeSet<Digest>,
    /// D-1 keeps independent states in plan order, including accepted observers.
    migration_observers: Option<BTreeMap<u64, migration::ObserverRow>>,
    /// With D-1 verdicts: the keys of each `mismatch` observer's listed
    /// definite findings ([`Definite`]), by observer (WP-264).
    migration_findings: BTreeMap<Digest, BTreeSet<Digest>>,
    /// With them, too: its listed `side_effect_unplaced` findings (WP-631).
    migration_unplaced: BTreeMap<Digest, BTreeSet<migration::Unplaced>>,
    /// Exact definite findings for the ladder judge only. The ordinary
    /// migration gate needs just their keys.
    ladder_findings: Option<BTreeMap<Digest, Vec<Finding>>>,
    states: [u64; 7],
    /// Observers with an independently valid comparison, including those
    /// whose final grade is residue. This is evidence for closed-world checks.
    compared: u64,
    indeterminate_only: u64,
    /// The `mismatch` observers that are `verified-by-outcome` (§4 step
    /// 5, §7.1; WP-342), by plan position: a tier counted apart from
    /// `verified`, never added to it.
    by_outcome: BTreeMap<u64, ByOutcomeAt>,
    /// The run is one rename and nothing else ([`Report::set_fresh_name_premise`]).
    fresh_name_premise: bool,
    /// Section 71 of the `mismatch` observers that have one, by plan
    /// position (WP-948).
    fresh_names: BTreeMap<u64, Vec<FreshNameAt>>,
    total: u64,
    listed: u64,
    /// By `(kind's number, key)`.
    groups: BTreeMap<(u8, Option<Digest>), FindingGroup>,
    /// By plan position.
    not_verified: BTreeMap<u64, NotVerified>,
    /// The observers `verified` or `unchanged`, by plan position: the
    /// observer, its main file and its state (`spec/verify.md` §7.4).
    accepted: BTreeMap<u64, (Digest, Vec<u8>, State)>,
    /// Per cause of a listed indeterminate finding (WP-279), its
    /// observers; `None` for a finding no `causes` section lists.
    cause_rows: BTreeMap<Option<String>, CauseRow>,
    /// Per class of a determinate finding (WP-287), its observers and
    /// findings, from the `blame` sections.
    class_rows: BTreeMap<String, ClassRow>,
    /// Per state (by [`State::index`]), the observers whose graded image
    /// read a file of the overlay and those whose did not (WP-287); in a
    /// run with an overlay only.
    overlay_read: [(u64, u64); 7],
    /// The `not_waived` of every refused observer's `causes` section,
    /// by `(rule, cause, kind)` (WP-279).
    not_waived: BTreeMap<(String, String, String), NotWaivedRow>,
    /// The observers whose verdict has the key in `used`, for every key of
    /// a list of `Declared`.
    used: BTreeMap<Digest, u64>,
    /// The verdict of the states so far, kept as `run_verdict` would give
    /// it without keeping the states.
    any_bad: bool,
    all_good: bool,
    /// `--strict-names` / `--strict-strings` (§7.1, WP-112, WP-188).
    strict: StrictMode,
    pattern_premise: PatternPremise,
    pattern_residue: OnceCell<BTreeMap<u64, PatternResidue>>,
    /// The file identities the caller found ([`Report::identities`]), and
    /// the overlay's files' among them; `None` until given.
    identities: Option<Arc<Identities>>,
    /// [`Report::migration_edits`]: whether Rule U replaces a verdict.
    migration_edits: Option<bool>,
    /// [`Report::command_files`], by observer.
    command_files: Arc<CommandFiles>,
    /// The notes `names_changed` of the `verified` and `mismatch` shards,
    /// by key.
    names: BTreeMap<Digest, NameGroup>,
    /// The notes `strings_changed` of the `verified` and `mismatch` shards
    /// (`Accepted` entries with `strings > 0`), by key.
    strings: BTreeMap<Digest, StringGroup>,
    /// Per-command proof counts. A specialization seen in one command
    /// cannot witness another command's pattern.
    deferred_strings: BTreeMap<u64, DeferredStrings>,
    /// Without a namespace rule, the `verified` and `mismatch` observers in
    /// which step 2r accepted a changed string literal, by plan position:
    /// how many (the sum of `Accepted.strings`). Each is accepted by outcome
    /// at best, never strict (§7.4 `strings_changed`, WP-285).
    strings_by_outcome: BTreeMap<u64, u64>,
    /// Whole-entity changed exemptions actually used, by plan position
    /// (§2.2, §7.4). An unused declaration does not lower the tier.
    entities_by_outcome: BTreeMap<u64, u64>,
    /// The `mismatch` observers whose shard counts findings Rule S
    /// accepted (§4.5, [`SITES_ACCEPTED_COUNTER`]), by plan position: how
    /// many (§7.4 `declared_site`, WP-291).
    sites_by_outcome: BTreeMap<u64, u64>,
    /// Without a namespace rule, the observers whose shard counts string
    /// sites refused because a mark is a qualified name
    /// ([`STRING_QUALIFIED_COUNTER`]), by plan position: how many (§7.4
    /// `string_qualified_name`, WP-285).
    string_qualified: BTreeMap<u64, u64>,
    /// Section 33's fold (WP-118).
    rebuilt: RebuiltFold,
    /// Section 23's fold (WP-143 Item 5): per rule, `(references, observers)`
    /// across `verified` and `mismatch` shards. Purely informational; never
    /// affects the verdict.
    surplus: BTreeMap<u64, (u64, u64)>,
    /// `Declared.existing` and `Declared.existing_local`, and per entry the
    /// observers whose folded `existing_use` (section 34, WP-144) says some
    /// entity matched it (§9.2: an entry no folded observer matched is
    /// reported like a `kept` key with 0 observers, changing no verdict).
    existing: Vec<Digest>,
    existing_seen: Vec<u64>,
    existing_local: Vec<ExistingLocal>,
    existing_local_seen: Vec<u64>,
    /// Accepted `ok` observers whose `digest.invalid.unmarked` counter (on the
    /// post-image, the pre-image via `verify.invalid.unmarked.pre`, or an
    /// `unchanged` map shard) is non-zero (WP-136, `spec/digest.md` §10): an
    /// observer with no error diagnostic had an invalid declaration without
    /// Kiln's `subst_failed` mark (a defect of Kiln or Slip, reported without
    /// panicking).
    unmarked_invalid_observers: u64,
    unmarked_invalid_decls: u64,
    /// Rule U (`spec/verify.md` §5.5, `spec/edits.md` §8.2): the observers
    /// given with their pre shard ([`Report::add_unchanged_with_job_at`])
    /// that read no overlay file, whose job compared: how many are
    /// `unchanged`, and how many keep the comparison's verdict because a
    /// rule matched a key of theirs (`via` not 0).
    identical: IdenticalFold,
    /// Cross-observer ownership fold result (`spec/verify.md` §9.6, WP-150
    /// stage 3), attached by the caller after folding section 35 blobs.
    ownership: Option<OwnershipFoldResult>,
    /// Cross-observer G-pat witness fold of section 58 (`spec/verify.md` §9.3,
    /// `m4-trusted-base-gaps.md` §3.3; WP-189).
    patterns: PatternsFold,
    /// Section 44 of every accepted `ok` shard that has one, whatever its
    /// verdict, by plan position (§9.3; WP-180 fix round 4).
    ownership_pending: BTreeMap<u64, PendingAt>,
    /// [`ownership_pending_blocks`] of the run's declaration (§9.3,
    /// WP-290): `ownership_pending` bars the run, else each entry is the
    /// limit `open_configuration`.
    pending_blocks: bool,
    /// Section 47 of every accepted `ok` shard that has one, folded by
    /// `(file, line, column)` (§2.1 limit (iii), §9.4; WP-180 limit (iii)
    /// option (c)). Informational: does not affect the verdict.
    cmdline_skipped: BTreeMap<(Vec<u8>, u64, u64), CmdlineSite>,
    /// Total command-line-hidden read-only skipped groups summed across
    /// accepted `ok` shards (`verify.ownership.cmdline_skipped_groups`).
    cmdline_skipped_groups: u64,
    /// Skipped group counts attributed to each root command-line macro name
    /// across accepted `ok` shards (WP-180 limit (iii) N-g1).
    cmdline_skipped_by_macro: BTreeMap<String, u64>,
    /// The skipped includes of read-only files, folded across accepted `ok`
    /// shards (WP-242).
    skipped_includes: Box<skipped_includes::Fold>,
    /// `verify.ownership.cmdline_once_guard_skips` summed across accepted
    /// `ok` shards (WP-247 fix round 1). Does not affect the verdict.
    cmdline_once_guard_skips: u64,
    /// Section 39 (`token_homes`, WP-294) of every accepted `ok` shard that
    /// has it, by plan position, with the observer's main file and whether
    /// its state is `verified`: the input of the cover check
    /// ([`crate::tokens::cover`]).
    token_homes: BTreeMap<u64, (Vec<u8>, bool, Vec<slip_model::TokenHomes>)>,
    /// Informational high-water counters from the cross-observer ownership fold
    /// (`verify.ownership.peak.*`, WP-150 follow-up, matching `reduce.peak.*`),
    /// plus `verify.ownership.cmdline_skipped_groups`, the skipped includes'
    /// and `verify.ownership.cmdline_once_guard_skips` when non-zero.
    ownership_counters: BTreeMap<String, u64>,
    /// `Declared.files`, kept so `read_only_cuts_text` distinguishes explicit
    /// `--readonly` choices from implicit read-only cutters (WA4).
    files: Option<slip_model::transform::Ownership>,
    /// Section 64 (`read_only_cuts`) folded across accepted `ok` shards, keyed
    /// by the read-only cutter file's subject path. Informational.
    read_only_cuts: BTreeMap<Vec<u8>, ReadOnlyCutFold>,
    /// Per-observer `cuts_more` (> 0) by plan position, folded order-independently
    /// via maximum across shards (or across affected observers in text).
    read_only_cuts_more: BTreeMap<u64, u64>,
    /// Plan positions of `mismatch` observers whose shard reported a read-only
    /// cut, so `read_only_cuts_text` prints notes only for `mismatch` or stale
    /// observers.
    read_only_cuts_mismatch: BTreeSet<u64>,
    /// Sum of `Verdict::only_pre` across accepted compared shards. Report-only.
    one_sided_pre_total: u64,
    /// Sum of `Verdict::only_post` across accepted compared shards. Report-only.
    one_sided_post_total: u64,
    /// Section 68 (`one_sided_derived`) folded across accepted compared shards,
    /// keyed by `(side, key)`. Report-only.
    one_sided_derived: BTreeMap<(OneSidedSide, Digest), OneSidedGroup>,
    /// Structured physical point `(input_path, post_byte_offset)` of the first
    /// error diagnostic for `not_parsed` observers that carried one.
    first_error_points: BTreeMap<u64, (Vec<u8>, u64)>,
}

fn initial_use_counts(declared: &Declared) -> BTreeMap<Digest, u64> {
    declared
        .changed()
        .iter()
        .chain(declared.created())
        .chain(declared.removed())
        .map(|&k| (k, 0))
        .collect()
}

impl Report {
    pub fn new(header: Header, declared: &Declared) -> Report {
        let used = initial_use_counts(declared);
        let rules = declared.rules().rules().len();
        let entries = declared.files().map(|f| f.rebuilt.clone()).unwrap_or_default();
        let rebuilt =
            RebuiltFold { relied: vec![0; entries.len()], entries, ..RebuiltFold::default() };
        Report {
            header,
            rules,
            relaxed_fold: RelaxedFold::new(declared),
            used_rules: vec![false; rules],
            rule_use_folded: 0,
            kept: declared.kept().to_vec(),
            kept_seen: vec![KeptSeen::default(); declared.kept().len()],
            pre: 0,
            overlay: None,
            stale: BTreeMap::new(),
            stale_count: 0,
            imports: created::Imports::default(),
            stale_flat: OnceCell::new(),
            outcomes: OnceCell::new(),
            firsts: BTreeMap::new(),
            scope: ChangedScope::of(declared),
            changed: declared.changed().to_vec(),
            created: declared.created().to_vec(),
            removed: declared.removed().to_vec(),
            selected: 0,
            positions: BTreeSet::new(),
            observers: BTreeSet::new(),
            migration_observers: None,
            migration_findings: BTreeMap::new(),
            migration_unplaced: BTreeMap::new(),
            ladder_findings: None,
            states: [0; 7],
            compared: 0,
            indeterminate_only: 0,
            by_outcome: BTreeMap::new(),
            fresh_name_premise: false,
            fresh_names: BTreeMap::new(),
            total: 0,
            listed: 0,
            groups: BTreeMap::new(),
            not_verified: BTreeMap::new(),
            accepted: BTreeMap::new(),
            cause_rows: BTreeMap::new(),
            class_rows: BTreeMap::new(),
            overlay_read: [(0, 0); 7],
            not_waived: BTreeMap::new(),
            used,
            any_bad: false,
            all_good: true,
            strict: StrictMode::default(),
            pattern_premise: PatternPremise::default(),
            pattern_residue: OnceCell::new(),
            names: BTreeMap::new(),
            strings: BTreeMap::new(),
            deferred_strings: BTreeMap::new(),
            strings_by_outcome: BTreeMap::new(),
            entities_by_outcome: BTreeMap::new(),
            sites_by_outcome: BTreeMap::new(),
            string_qualified: BTreeMap::new(),
            identities: None,
            migration_edits: None,
            command_files: Arc::default(),
            rebuilt,
            surplus: BTreeMap::new(),
            existing: declared.existing().to_vec(),
            existing_seen: vec![0; declared.existing().len()],
            existing_local: declared.existing_local().to_vec(),
            existing_local_seen: vec![0; declared.existing_local().len()],
            unmarked_invalid_observers: 0,
            unmarked_invalid_decls: 0,
            identical: IdenticalFold::default(),
            ownership: None,
            patterns: PatternsFold::default(),
            ownership_pending: BTreeMap::new(),
            pending_blocks: ownership_pending_blocks(declared),
            cmdline_skipped: BTreeMap::new(),
            cmdline_skipped_groups: 0,
            cmdline_skipped_by_macro: BTreeMap::new(),
            skipped_includes: Box::default(),
            cmdline_once_guard_skips: 0,
            token_homes: BTreeMap::new(),
            ownership_counters: BTreeMap::new(),
            files: declared.files().cloned(),
            read_only_cuts: BTreeMap::new(),
            read_only_cuts_more: BTreeMap::new(),
            read_only_cuts_mismatch: BTreeSet::new(),
            one_sided_pre_total: 0,
            one_sided_post_total: 0,
            one_sided_derived: BTreeMap::new(),
            first_error_points: BTreeMap::new(),
        }
    }

    /// Set this run's declared premise and whether the comparison used it.
    ///
    /// # Panics
    ///
    /// If called after adding an observer, or if `requested` is set without
    /// the declaration or together with `strict`.
    pub fn set_pattern_premise(&mut self, declared: bool, requested: bool, strict: bool) {
        assert!(self.selected == 0);
        assert!(!requested || (declared && !strict));
        self.pattern_premise = PatternPremise { declared, requested, strict };
    }

    /// Says that the run is one rename request, of an entity or an overload
    /// set, with no key or token exempted, or a batch of them with no key
    /// exempted (the worker looks at the tokens of a batch, reader by
    /// reader). Only then do the records of the front end decide an observer
    /// (`spec/landed/verify/WP-948.md`, `spec/landed/edits/WP-1005.md`).
    ///
    /// # Panics
    ///
    /// If called after adding an observer.
    pub fn set_fresh_name_premise(&mut self, one_rename: bool) {
        assert!(self.selected == 0);
        self.fresh_name_premise = one_rename;
    }

    fn closed_world_complete(&self) -> bool {
        self.pattern_premise.requested
            && self.selected > 0
            && self.selected == self.header.plan_observers
            && self.selected == self.compared
    }

    fn pattern_residue(&self) -> &BTreeMap<u64, PatternResidue> {
        self.pattern_residue.get_or_init(|| {
            let mut residue = BTreeMap::<u64, PatternResidue>::new();
            for site in self.patterns.by_site.values().filter(|s| !s.witnessed) {
                for &observer in &site.participants {
                    let row = residue.entry(observer).or_default();
                    row.sites += 1;
                    row.cannot_waive |= !site.all_owned;
                }
            }
            residue
        })
    }

    fn pattern_outcome(&self, pos: u64, residue: PatternResidue) -> bool {
        self.closed_world_complete()
            && !residue.cannot_waive
            && (!self.not_verified.contains_key(&pos) || self.by_outcome.contains_key(&pos))
    }

    fn invalidate_aggregate_caches(&mut self) {
        self.stale_flat = OnceCell::new();
        self.outcomes = OnceCell::new();
        self.pattern_residue = OnceCell::new();
    }

    /// Records the structured physical point `(input.path, byte_offset)` of a
    /// `not_parsed` observer's first error diagnostic (the `not_parsed at
    /// residue` line, `spec/edits.md` §10.5). `diagnostics` are the shard's
    /// sidecar as `verify_diagnostics::read` returns it: that read already
    /// refuses a shard not `diagnosed`, a sidecar with no entry or with more
    /// entries than the shard's errors, and a point outside its input
    /// (`offset < size`), so none of those is checked again here.
    pub fn record_first_error_point(
        &mut self,
        position: u64,
        shard: &Shard,
        diagnostics: &[slip_model::MigrationDiagnostic],
    ) {
        let Some(entry) = self.not_verified.get(&position) else { return };
        // The first entry is the first error only when every error has an
        // entry: the Kiln reader (`append_diagnostics`) leaves out an error
        // whose point it cannot place, so with fewer entries than errors the
        // first entry can be a later error.
        if entry.state != State::NotParsed
            || diagnostics.len() as u64 != shard.outcome.errors
            || self.verify_identity(shard, &entry.observer).is_err()
        {
            return;
        }
        let Some(first) = diagnostics.first() else { return };
        let Some(input) = shard.inputs.as_deref().and_then(|i| i.get(first.primary.input)) else {
            return;
        };
        self.first_error_points
            .insert(position, (input.path.clone(), u64::from(first.primary.offset)));
    }

    /// `(plan_position, file_path, post_byte_offset)` of every `not_parsed`
    /// observer whose first error carried a structured diagnostic point.
    pub fn not_parsed_first_errors(&self) -> impl Iterator<Item = (u64, &[u8], u64)> + '_ {
        self.first_error_points.iter().map(|(&pos, (file, offset))| (pos, file.as_slice(), *offset))
    }

    /// The command directory of the observer at plan position `position`
    /// (its plan command's `directory`), for the `hint:` line (WP-118
    /// R1.3). Kept only for a position whose shard hinted a file: a caller
    /// may call it for every position, after its [`Report::add_at`].
    pub fn directory_at(&mut self, position: u64, directory: &[u8]) {
        if self.rebuilt.hints.values().any(|p| p.contains_key(&position)) {
            self.rebuilt.directories.insert(position, directory.to_vec());
        }
    }

    /// Whether the report has the `"rebuilt"` member (WP-118 R7.3):
    /// `Declared.files.rebuilt` is not empty or a hint exists.
    fn has_rebuilt(&self) -> bool {
        !self.rebuilt.entries.is_empty() || !self.rebuilt.hints.is_empty()
    }

    /// Before the first `add`: `--strict-names` (§7.1, WP-112). Each note
    /// `names_changed` of a `verified` or `mismatch` shard is then a
    /// finding of kind `names_changed`, which no exemption prevents: an
    /// observer with one is `mismatch`.
    ///
    /// # Panics
    ///
    /// If called after an `add`: a defect of the caller.
    pub fn strict_names(&mut self) {
        assert!(self.selected == 0, "Report::strict_names after Report::add");
        self.strict.names = true;
    }

    /// Before the first `add`: `--strict-strings` (`spec/verify.md` §7.1,
    /// `m4-trusted-base-gaps.md` §4.3; WP-188). Each accepted pair with
    /// `strings > 0` of a `verified` or `mismatch` shard is then a finding of
    /// kind `strings_changed` (ranked with `names_changed`), which no
    /// exemption prevents: an observer with one is `mismatch`.
    ///
    /// # Panics
    ///
    /// If called after an `add`: a defect of the caller.
    pub fn strict_strings(&mut self) {
        assert!(self.selected == 0, "Report::strict_strings after Report::add");
        self.strict.strings = true;
    }

    /// Before the first `add`, for a run whose image is an overlay (§9.5):
    /// `add` then expects `Binding.overlay` to be `id` in every shard, and
    /// folds the overlay's obligations (§10.3). The image of such a run has
    /// no root map: the report's `image` is `[]`.
    ///
    /// # Panics
    ///
    /// If called after an `add`, a second time, or with a header whose
    /// `image` is not empty: each is a defect of the caller.
    pub fn overlay(&mut self, id: Digest, overlay: &Overlay) {
        assert!(self.selected == 0, "Report::overlay after Report::add");
        assert!(self.overlay.is_none(), "Report::overlay called twice");
        assert!(self.header.image.is_empty(), "Report::overlay with a tree image in the header");
        self.relaxed_fold.overlay_has_spans = overlay.has_spans();
        self.overlay = Some(Box::new(OverlayRun {
            id,
            overlay: overlay.clone(),
            fold: Fold::new(overlay),
            residue_paths: overlay.residue.iter().map(|site| site.path.clone()).collect(),
            residue_observers: overlay
                .residue
                .iter()
                .flat_map(|site| site.observers.iter().copied())
                .collect(),
            base_readers: BTreeMap::new(),
        }));
    }

    /// Whether the overlay requires inspecting the pre-shard inputs even when
    /// the verify job is missing or did not parse.
    pub fn has_residue_paths(&self) -> bool {
        self.overlay.as_ref().is_some_and(|o| !o.residue_paths.is_empty())
    }

    /// Before grading the observer, record whether one image read an overlay
    /// residue file. The caller supplies this run's map or verify shard.
    /// Its outcome does not have to be ok to establish an input.
    ///
    /// # Panics
    ///
    /// If the observer was already added.
    pub fn record_residue_inputs(&mut self, observer: &Digest, shard: &Shard) {
        let Some(overlay) = &self.overlay else { return };
        if overlay.residue_paths.is_empty()
            || overlay.residue_observers.contains(observer)
            || shard.observer != *observer
            || !shard.inputs.as_ref().is_some_and(|inputs| {
                inputs.iter().any(|f| overlay.residue_paths.contains(&f.path))
            })
        {
            return;
        }
        let ours = match shard.phase {
            Phase::Map => shard.round == self.pre,
            Phase::Verify => self.verify_identity(shard, observer).is_ok(),
        };
        if ours && shard.validate().is_ok() {
            assert!(!self.observers.contains(observer), "record_residue_inputs after Report::add");
            self.overlay
                .as_mut()
                .expect("an overlay with residue paths")
                .residue_observers
                .insert(*observer);
        }
    }

    fn has_residue(&self, observer: &Digest) -> bool {
        self.overlay.as_ref().is_some_and(|o| o.residue_observers.contains(observer))
    }

    /// Before the first `add`: the round of the pre shards (default 0),
    /// which `add` expects as `Binding.pre` (§9.3).
    ///
    /// # Panics
    ///
    /// If called after an `add`: a defect of the caller.
    pub fn pre_round(&mut self, pre: u64) {
        assert!(self.selected == 0, "Report::pre_round after Report::add");
        self.pre = pre;
    }

    /// Before the first `add`, after [`Report::overlay`]: the identity of
    /// files by path, as the caller found them on the file system (device
    /// and inode, links followed; `spec/edits.md` §8.2). The report does
    /// no I/O: [`Report::add_unchanged_at`] takes an observer to have read
    /// an overlay file when one of its inputs has the identity of one of
    /// the overlay's files, and fails closed on an omission: an overlay
    /// file or an input with no identity here makes the observer `Failed`,
    /// as does a run in which this was never called. What the report
    /// cannot check is that an identity given is the file's: a caller that
    /// gives an input a wrong identity, different from the overlay file it
    /// is, can make an observer that read that file `Unchanged`.
    ///
    /// # Panics
    ///
    /// If called after an `add`, before `overlay`, or twice: each is a
    /// defect of the caller.
    pub fn identities(&mut self, ids: BTreeMap<Vec<u8>, FileId>) {
        assert!(self.selected == 0, "Report::identities after Report::add");
        assert!(self.identities.is_none(), "Report::identities called twice");
        let o = self.overlay.as_ref().expect("Report::identities before Report::overlay");
        let mut overlaid = BTreeSet::new();
        let mut edited = BTreeSet::new();
        let mut unknown = None;
        for f in &o.overlay.files {
            match ids.get(&f.path) {
                Some(id) => {
                    overlaid.insert(*id);
                    if f.pre != f.post {
                        edited.insert(*id);
                    }
                }
                None => {
                    unknown.get_or_insert_with(|| f.path.clone());
                }
            }
        }
        self.identities = Some(Arc::new(Identities { ids, overlaid, edited, unknown }));
    }

    /// Adds the identities of more files, such as the inputs of the
    /// observer to come, to those given to [`Report::identities`].
    ///
    /// # Panics
    ///
    /// If [`Report::identities`] was not called.
    pub fn more_identities(&mut self, ids: impl IntoIterator<Item = (Vec<u8>, FileId)>) {
        let known = self.identities.as_mut().expect("Report::identities was called");
        Arc::make_mut(known).ids.extend(ids);
    }

    /// Before the first `add`: the run is a migration, and a pre shard given
    /// with an observer says whether an edit reaches it (§5.5). An overlay
    /// entry whose bytes are the original's is then no edit. Rule U replaces
    /// a verdict only if `accept`, as the judged control asks; otherwise
    /// only [`Report::migration_base_readers`] and the sites read the answer.
    pub fn migration_edits(&mut self, accept: bool) {
        assert!(self.selected == 0, "Report::migration_edits after Report::add");
        self.migration_edits = Some(accept);
    }

    /// The files other than its inputs that give `observer` its command (the
    /// response files, `spec/cdb.md` §4), or why they are not known. They
    /// count as its inputs in §5.5's check. Their identities are given with
    /// the others.
    pub fn command_files(&mut self, observer: Digest, files: Result<Vec<Vec<u8>>, String>) {
        Arc::make_mut(&mut self.command_files).insert(observer, files);
    }

    /// Whether the run has rules (`Declared.rules` not empty).
    pub fn has_rules(&self) -> bool {
        self.rules != 0
    }

    /// Pure read-only preview of whether `verify` would be accepted by this
    /// report as an `ok` verify shard of this run carrying section 35
    /// (`spec/verify.md` §9.3, §9.6; WP-150 stage 3).
    ///
    /// Returns:
    /// - `None` if the run has no rules, or `verify` is absent, not `ok`, or
    ///   would be refused by [`Self::ours`], `judge`, or the overlay's
    ///   `spellings` check: the caller must neither read nor fold its section
    ///   35 list ids;
    /// - `Some(true)` if the shard would be accepted as `Verified` or
    ///   `Mismatch`: the caller must validate its blobs (failing the observer
    ///   via [`Self::add_failed_at`] if any is missing, corrupt, or invalid)
    ///   and fold its entries;
    /// - `Some(false)` if the shard would be accepted as `Unverifiable`: the
    ///   caller must validate its blobs (failing closed if any is bad) but
    ///   must NOT fold its entries, matching `rule_use` and `spellings`
    ///   (§9.3, §10.6).
    pub fn preview_ownership(
        &self,
        observer: &Digest,
        verify: Option<&Shard>,
        map: Option<MapShard>,
    ) -> Option<bool> {
        if !self.has_rules() {
            return None;
        }
        let s = verify?;
        if self.ours(s, observer).is_err() {
            return None;
        }
        let judged = judge(Some(s), map);
        judged.verdict?;
        if let (Some(o), Some(section)) = (&self.overlay, &s.spellings)
            && !o.fold.is_empty()
        {
            let inputs = s.inputs.as_deref().unwrap_or(&[]);
            if o.fold.check(inputs, section).is_err() {
                return None;
            }
        }
        Some(matches!(judged.state, State::Verified | State::Mismatch))
    }

    /// Records an observer at plan position `position` as `Failed` with
    /// `reason`, without reading any of its shard's sections (used when one
    /// of its section 35 `OwnershipList` blobs is missing, fails its hash
    /// check, or does not decode: `spec/verify.md` §9.6, WP-150 stage 3).
    ///
    /// # Panics
    ///
    /// As [`Report::add_at`].
    pub fn add_failed_at(&mut self, position: u64, observer: &Digest, main: &[u8], reason: String) {
        assert!(
            position < self.header.plan_observers,
            "Report::add_failed_at: position {position} is not in the plan of {}",
            self.header.plan_observers
        );
        assert!(
            !self.positions.contains(&position),
            "Report::add_failed_at: position {position} added twice"
        );
        assert!(
            !self.observers.contains(observer),
            "Report::add_failed_at: an observer added twice"
        );
        self.positions.insert(position);
        self.observers.insert(*observer);
        self.selected += 1;
        self.invalidate_aggregate_caches();
        self.record_state(
            position,
            NotVerified {
                observer: *observer,
                main: main.to_vec(),
                state: State::Failed,
                message: reason,
                findings: 0,
                indeterminate: 0,
                listed: 0,
                definite: 0,
                recorded: 0,
                causes: BTreeMap::new(),
                nominations: 0,
                nominations_clear: 0,
                consequence: 0,
                consequence_only: false,
                not_waived: Vec::new(),
                classes: Vec::new(),
                overlay_read: None,
                independent: None,
                kinds: [0; FindingKind::COUNT],
                notes: 0,
                tier_refused: None,
                equal_undecided: 0,
                differing_rows: Vec::new(),
            },
            None,
            false,
        );
    }

    /// Attaches the cross-observer ownership fold result (`spec/verify.md`
    /// §9.6, WP-150 stage 3) to this report.
    ///
    /// # Panics
    ///
    /// If the run has no rules: a defect of the caller.
    pub fn set_ownership(&mut self, result: OwnershipFoldResult) {
        assert!(self.has_rules(), "Report::set_ownership in a run without rules");
        self.ownership = Some(result);
    }

    /// The cross-observer ownership fold result attached via
    /// [`Report::set_ownership`], if any.
    pub fn ownership(&self) -> Option<&OwnershipFoldResult> {
        self.ownership.as_ref()
    }

    /// Cross-observer summary of accepted G-pat pattern differences, per-key
    /// `pattern_accepted` notes, and unwitnessed changed set sites
    /// (`spec/verify.md` §7.1, §8, §9.3; WP-189).
    pub fn patterns(&self) -> PatternsReport {
        let mut notes: Vec<AcceptedPatternNote> = self
            .patterns
            .accepted_keys
            .iter()
            .filter(|(_, e)| e.exposed)
            .map(|(&key, e)| AcceptedPatternNote {
                key,
                file: e.file.clone(),
                name: e.name.clone(),
                observers: e.observers,
                sites: e.sites,
            })
            .collect();
        notes.sort_by(|a, b| {
            a.file.cmp(&b.file).then_with(|| a.name.cmp(&b.name)).then_with(|| a.key.cmp(&b.key))
        });
        PatternsReport {
            accepted: self.patterns.accepted_keys.len() as u64,
            observers: self.patterns.observers,
            pairs: self.patterns.pairs,
            sites: self.patterns.sites,
            notes,
            unwitnessed: self.unwitnessed_patterns(),
        }
    }

    /// Unwitnessed changed sites across the run (`pattern_unwitnessed`
    /// residue, `m4-trusted-base-gaps.md` §3.3; WP-189), strictly ascending by
    /// `(key, index, file, name)`.
    pub fn unwitnessed_patterns(&self) -> Vec<UnwitnessedPattern> {
        let mut out: Vec<UnwitnessedPattern> = self
            .patterns
            .by_site
            .values()
            .filter(|s| !s.witnessed)
            .map(|s| UnwitnessedPattern {
                key: s.key,
                file: s.file.clone(),
                name: s.name.clone(),
                index: s.index,
            })
            .collect();
        out.sort_by(|a, b| {
            a.key
                .cmp(&b.key)
                .then_with(|| a.index.cmp(&b.index))
                .then_with(|| a.file.cmp(&b.file))
                .then_with(|| a.name.cmp(&b.name))
        });
        out.dedup();
        out
    }

    /// Whether any accepted changed site has no witnessing observer
    /// (`rows == 0` in every observer that accepted that `(pattern, index)`).
    pub fn has_unwitnessed_patterns(&self) -> bool {
        self.patterns.by_site.values().any(|s| !s.witnessed)
    }

    /// The observers whose shard has section 44 (`ownership_pending`, §9.3;
    /// WP-180 fix round 4), by plan position, when the declaration has a
    /// namespace rule ([`ownership_pending_blocks`]): each makes the run
    /// not verified. Empty otherwise: the sections are then
    /// [`Report::open_configurations`].
    pub fn ownership_pending(&self) -> impl Iterator<Item = &PendingAt> {
        self.ownership_pending.iter().filter(|_| self.pending_blocks).map(|(_, p)| p)
    }

    /// The observers whose shard has section 44, by plan position, when
    /// the declaration has no namespace rule (§9.3, WP-290): the limit
    /// `open_configuration`, which bars nothing. Empty otherwise.
    pub fn open_configurations(&self) -> impl Iterator<Item = (u64, &PendingAt)> {
        self.ownership_pending.iter().filter(|_| !self.pending_blocks).map(|(&pos, p)| (pos, p))
    }

    /// Total count of read-only skipped conditional groups hidden by a
    /// command-line `-D` or `-U` across accepted `ok` observers of this run
    /// (`verify.ownership.cmdline_skipped_groups`, `spec/verify.md` §2.1
    /// limit (iii); WP-180 limit (iii) option (c)). Informational: 0 when none.
    pub fn cmdline_skipped_groups(&self) -> u64 {
        self.cmdline_skipped_groups
    }

    /// The skipped `#include`s of read-only files that name an owned file, and
    /// what no observer read of the rest (`spec/verify.md` §2.1 limit (iii);
    /// WP-242), over the accepted `ok` observers of this run.
    pub fn skipped_includes(&self) -> &skipped_includes::Fold {
        &self.skipped_includes
    }

    /// The plan declares its closed world and left the compile of `file` out
    /// (`why`), so no skipped include is lifted: the text names it.
    pub fn closed_world_lacks(&mut self, file: Vec<u8>, why: String) {
        self.skipped_includes.left_out(file, why);
    }

    /// Adds what the walk of an observer said of its skipped `#include`s (the
    /// blob its section 52 names holds it). `pending`: no rule matched a key
    /// there, so its cause is in section 44, which bars nothing unless a
    /// namespace rule is declared (§9.3).
    pub fn add_skipped_includes(
        &mut self,
        position: u64,
        main: &[u8],
        said: &slip_model::ownership::SkippedIncludes,
        pending: bool,
    ) {
        let limit = pending && !self.pending_blocks;
        self.skipped_includes.add(position, main, said, limit);
    }

    /// Total `verify.ownership.cmdline_once_guard_skips` across accepted
    /// `ok` observers of this run (`spec/verify.md` §2.1 limit (iii); WP-247
    /// fix round 1): guard and once skips of read-only files that a
    /// command-line macro or forced include decided. Counted, not refused.
    pub fn cmdline_once_guard_skips(&self) -> u64 {
        self.cmdline_once_guard_skips
    }

    /// Distinct read-only skipped conditional group sites hidden by a
    /// command-line `-D` or `-U`, sorted by `(file, line, column)`
    /// (`spec/verify.md` §2.1 limit (iii), §9.4; WP-180 limit (iii)
    /// option (c)).
    pub fn cmdline_skipped(&self) -> Vec<CmdlineSkippedAt> {
        self.cmdline_skipped
            .iter()
            .map(|((file, line, column), site)| CmdlineSkippedAt {
                file: file.clone(),
                line: *line,
                column: *column,
                macros: site.macros.iter().cloned().collect(),
                groups: site.groups,
                observers: site.observers,
                first_position: site.first_at,
                first: site.first.clone(),
            })
            .collect()
    }

    /// Top [`CMDLINE_BY_MACRO_MAX`] (20) root command-line macros by skipped
    /// group count, sorted descending by group count with ascending macro-name
    /// tie-break (`spec/verify.md` §9.4; WP-180 limit (iii) N-g1).
    pub fn cmdline_skipped_by_macro(&self) -> Vec<(String, u64)> {
        let mut out: Vec<(String, u64)> =
            self.cmdline_skipped_by_macro.iter().map(|(m, &c)| (m.clone(), c)).collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.truncate(CMDLINE_BY_MACRO_MAX);
        out
    }

    /// Attaches informational resource counters from the cross-observer
    /// ownership fold (`verify.ownership.peak.*`, `spec/verify.md` §9.6).
    ///
    /// # Panics
    ///
    /// If the run has no rules: a defect of the caller.
    pub fn set_ownership_counters(
        &mut self,
        counters: impl IntoIterator<Item = (&'static str, u64)>,
    ) {
        assert!(self.has_rules(), "Report::set_ownership_counters in a run without rules");
        self.ownership_counters.clear();
        for (name, value) in counters {
            self.ownership_counters.insert(name.to_owned(), value);
        }
        if self.cmdline_skipped_groups > 0 {
            self.ownership_counters
                .insert(CMDLINE_SKIPPED_COUNTER.to_owned(), self.cmdline_skipped_groups);
        }
        for (name, value) in self.skipped_includes.counters() {
            self.ownership_counters.insert(name.to_owned(), value);
        }
        if self.cmdline_once_guard_skips > 0 {
            self.ownership_counters
                .insert(CMDLINE_ONCE_GUARD_COUNTER.to_owned(), self.cmdline_once_guard_skips);
        }
    }

    /// Informational ownership fold counters attached via
    /// [`Report::set_ownership_counters`] (empty when not set).
    pub fn ownership_counters(&self) -> &BTreeMap<String, u64> {
        &self.ownership_counters
    }

    /// Whether the run's image is an overlay with at least one obligation.
    fn has_obligations(&self) -> bool {
        self.overlay.as_ref().is_some_and(|o| !o.fold.is_empty())
    }

    /// Identifies the observer and run before checking comparison sections.
    /// The recorded inputs can establish residue even if those sections fail.
    fn verify_identity(&self, s: &Shard, observer: &Digest) -> Result<(), String> {
        let h = &self.header;
        // The phase first: a map shard in the verify slot has no binding,
        // and that is not the cause (WP-114 review F3).
        if s.phase != Phase::Verify {
            return Err(format!("the shard is of phase {}, not verify", phase_name(s.phase)));
        }
        if s.observer != *observer {
            return Err("the shard is another observer's".to_owned());
        }
        if s.round != h.round {
            return Err(format!("the shard is of round {}, not the run's {}", s.round, h.round));
        }
        if s.verdict.as_ref().is_some_and(|v| v.rules != h.rules) {
            return Err("the shard's verdict was made under other rules than the run's".to_owned());
        }
        if self.scope == ChangedScope::WholeEntity
            && let Some(b) = &s.by_outcome
            && counter(s, "verify.findings.changed").unwrap_or(0) != aliases(b)
        {
            return Err(
                "a whole-entity declaration cannot waive a changed finding by site".to_owned()
            );
        }
        if s.outcome.status != Status::Failed {
            let want = Binding {
                overlay: self.overlay.as_ref().map(|o| o.id),
                declared: h.declared,
                pre: self.pre,
            };
            match &s.binding {
                Some(b) if *b != want => {
                    let what = if b.overlay != want.overlay {
                        "its overlay".to_owned()
                    } else if b.declared != want.declared {
                        "its declared changes".to_owned()
                    } else {
                        format!("its pre round {}, not {}", b.pre, want.pre)
                    };
                    return Err(format!("the shard's binding is not this run's: {what}"));
                }
                None => return Err("the shard has no binding".to_owned()),
                Some(_) => {}
            }
        }
        Ok(())
    }

    /// A shard must also carry the comparison sections required by the run.
    /// The first refusal is the independent observer message (§7.1).
    #[allow(
        clippy::too_many_lines,
        reason = "one check per shard section of spec/verify.md §7.3, §9.1, §10.4"
    )]
    fn ours(&self, s: &Shard, observer: &Digest) -> Result<(), String> {
        self.verify_identity(s, observer)?;
        let h = &self.header;
        if s.outcome.status == Status::Ok {
            match &s.rule_use {
                None if self.has_rules() => return Err("the shard has no rule_use".to_owned()),
                Some(_) if !self.has_rules() => {
                    return Err("the shard has a rule_use and the run has no rule".to_owned());
                }
                Some(u) => {
                    let n = self.rules as u64;
                    if u.rules != h.rules {
                        return Err(
                            "the shard's rule_use is under other rules than the run's".to_owned()
                        );
                    }
                    if let Some(x) = u.uses.iter().find(|x| x.rule >= n) {
                        return Err(format!(
                            "the shard's rule_use names rule {}; the run has {n}",
                            x.rule
                        ));
                    }
                    let kept = self.kept.len() as u64;
                    if let Some(k) = u.kept.iter().find(|k| k.index >= kept) {
                        return Err(format!(
                            "the shard's rule_use names kept key {}; the run has {kept}",
                            k.index
                        ));
                    }
                    named_agrees(u)?;
                    rowless_agrees(s, u)?;
                    self.check_imports(u)?;
                }
                None => {}
            }
            if let Some(r) = &s.rebuilt_use {
                // WP-118 R7.3: an index out of range for the run's
                // `Declared` makes the shard not this run's (the run is
                // `incomplete`, the shard named), never an index taken
                // modulo anything.
                let entries = self.rebuilt.entries.len() as u64;
                if let Some(i) = r.relied.iter().find(|&&i| i >= entries) {
                    return Err(format!(
                        "the shard's rebuilt_use names rebuilt entry {i}; the run has {entries}"
                    ));
                }
                let n = self.rules as u64;
                if let Some(d) = r.declares.iter().find(|d| d.rule >= n) {
                    return Err(format!(
                        "the shard's rebuilt_use names rule {}; the run has {n}",
                        d.rule
                    ));
                }
            }
            if s.ownership_pending.is_some() && !self.has_rules() {
                return Err(
                    "the shard has an ownership_pending section and the run has no rule".to_owned()
                );
            }
            if s.cmdline_skipped.is_some() && !self.has_rules() {
                return Err(
                    "the shard has a cmdline_skipped section and the run has no rule".to_owned()
                );
            }
            if s.read_only_cuts.is_some() && !self.has_rules() {
                return Err(
                    "the shard has a read_only_cuts section and the run has no rule".to_owned()
                );
            }
            if let Some(surplus) = &s.surplus {
                if !self.has_rules() {
                    return Err(
                        "the shard has a surplus section and the run has no rule".to_owned()
                    );
                }
                let n = self.rules as u64;
                if let Some(x) = surplus.iter().find(|x| x.rule >= n) {
                    return Err(format!(
                        "the shard's surplus names rule {}; the run has {n}",
                        x.rule
                    ));
                }
            }
            if let Some(e) = &s.existing_use {
                let n = self.existing.len() as u64;
                if let Some(i) = e.existing.iter().find(|&&i| i >= n) {
                    return Err(format!(
                        "the shard's existing_use names existing entry {i}; the run has {n}"
                    ));
                }
                let m = self.existing_local.len() as u64;
                if let Some(i) = e.local.iter().find(|&&i| i >= m) {
                    return Err(format!(
                        "the shard's existing_use names existing_local entry {i}; the run has {m}"
                    ));
                }
            }
            match (&s.spellings, self.has_obligations()) {
                (None, true) => return Err("the shard has no spellings".to_owned()),
                (Some(_), false) => {
                    return Err("the shard has spellings and the run has no obligation".to_owned());
                }
                _ => {}
            }
            // WP-150 stage 2 (`spec/model.md` §8.9, `spec/verify.md` §9.3):
            // section 35 (`ownership`) is always present (empty when the
            // observer has no entries) on an `ok` verify shard of a run with
            // rules, and absent without rules. Fail closed: an absent
            // section is never read as "no entries".
            match (&s.ownership, self.has_rules()) {
                (None, true) => return Err("the shard has no ownership".to_owned()),
                (Some(_), false) => {
                    return Err(
                        "the shard has an ownership section and the run has no rule".to_owned()
                    );
                }
                _ => {}
            }
            // WP-187 (`spec/verify.md` §9.3, `m4-trusted-base-gaps.md` §1.3, §5.1):
            // section 58 (`relaxed`) fold checks.
            if let Some(relaxed) = &s.relaxed {
                self.check_relaxed(s, relaxed)?;
            }
            // The counts and the sites say the same, so a note of a pattern
            // without an instantiation never lacks its residue (§9.3).
            let sites = s.relaxed.iter().flatten().flat_map(|a| &a.changed);
            let (deferred, unwitnessed) = sites
                .filter(|c| c.is_string())
                .fold((0u64, 0u64), |(n, u), c| (n + 1, u + u64::from(c.rows == 0)));
            if counter(s, DEFERRED_STRINGS).unwrap_or(0) != deferred
                || counter(s, UNWITNESSED_STRINGS).unwrap_or(0) != unwitnessed
            {
                return Err("deferred string counts differ from the recorded sites".to_owned());
            }
        }
        Ok(())
    }

    fn check_relaxed(
        &self,
        s: &Shard,
        relaxed: &[slip_model::relaxed::Accepted],
    ) -> Result<(), String> {
        if relaxed.iter().any(|a| a.changed.is_empty() && a.strings == 0) {
            return Err("the shard's relaxed section has an entry with no changed set site and \
                 strings is 0"
                .to_owned());
        }
        let any_changed = relaxed.iter().any(|a| a.changed.iter().any(|c| !c.is_string()));
        let any_strings = relaxed.iter().any(|a| a.strings > 0);
        // G-str needs no namespace rule (WP-285); G-pat's changed set sites
        // do, and a used one.
        if any_changed && !self.relaxed_fold.has_namespace_rule {
            return Err("the shard's relaxed section has changed set sites and the declaration \
                 has no namespace rule"
                .to_owned());
        }
        if any_changed {
            let ns_used = s.rule_use.as_ref().is_some_and(|ru| {
                ru.uses.iter().any(|u| {
                    usize::try_from(u.rule)
                        .ok()
                        .and_then(|i| self.relaxed_fold.namespace_rules.get(i).copied())
                        .unwrap_or(false)
                        && (u.via > 0 || u.direct > 0 || u.kept_via > 0)
                })
            });
            if !ns_used {
                return Err("the shard's relaxed section has changed set sites without a used \
                     namespace rule"
                    .to_owned());
            }
        }
        if any_strings && !self.relaxed_fold.overlay_has_spans {
            return Err("the shard's relaxed section has strings > 0 and the image is not an \
                 overlay with spans"
                .to_owned());
        }
        Ok(())
    }

    /// [`Report::add_at`] at the next position: the number of `add` calls
    /// so far. For a caller that adds every selected observer in plan
    /// order and selects them all (M1's `slip verify`).
    ///
    /// # Panics
    ///
    /// As [`Report::add_at`].
    pub fn add(
        &mut self,
        observer: &Digest,
        main: &[u8],
        verify: Option<&Shard>,
        map: Option<MapShard>,
    ) {
        self.add_at(self.selected, observer, main, verify, map);
    }

    /// One call per selected observer, `position` being its index in the
    /// plan, in any order: nothing the report holds depends on the order of
    /// the calls (the stale pairs, `not_verified`, a group's `first` and
    /// shown finding, and the fold's `first` are by plan position).
    ///
    /// `verify` is this run's shard of the observer and `map` its map shard,
    /// as for [`state`]; a shard the state table refuses is `Failed` with
    /// the table's reason as its message (WP-114), one of status `failed`
    /// with its own. A
    /// shard whose `observer` is not `observer`, whose `round` is not the
    /// header's, or whose verdict's `rules` is not the header's is not this
    /// observer's result in this run: the observer is `Failed`, and its
    /// message says why (WP-121; never the foreign shard's own message).
    /// Only a `Mismatch` contributes findings, and only a
    /// `Verified` or `Mismatch` verdict contributes used exemptions.
    ///
    /// M2 (§9.3, §10.4): so is a shard whose `binding` is not the run's
    /// (declared, overlay or its absence, pre round; a shard without one,
    /// whatever the image and the rules, WP-114), an `ok` shard without
    /// a `rule_use` of the run's `rules_id` in a run with rules (or with
    /// one in a run without, or naming a rule past the table), an `ok`
    /// shard without `spellings` when the overlay has obligations (or with
    /// one when it has none), and one whose `spellings` the fold refuses;
    /// each with its reason as the message. The `rule_use` and `spellings` of an `ok` shard the state table
    /// accepts with a verdict (`verified`, `mismatch`, `unverifiable`) are
    /// read: a stale pair for every `Use` with `direct` or `kept_via` not 0
    /// after discharging used created imports (§9.2, WP-512)
    /// (WP-111: for a namespace rule too; `kept_via` is never not 0 for
    /// another kind, and would be stale if it were); every rule with a use
    /// is used; every kept key it names is seen by one more observer. The fold reads the
    /// `spellings` of a `verified` or `mismatch` shard only; that of an
    /// `unverifiable` one is checked (a refusal makes it `failed`) but not
    /// folded (§10.6).
    ///
    /// # Panics
    ///
    /// If `position` is not less than the header's `plan_observers`, or
    /// was added before, or `observer` was: each is a defect of the caller
    /// (§7.3), which would otherwise let one observer stand for another.
    pub fn add_at(
        &mut self,
        position: u64,
        observer: &Digest,
        main: &[u8],
        verify: Option<&Shard>,
        map: Option<MapShard>,
    ) {
        self.add_inner("add_at", position, observer, main, (verify, map), None);
    }

    /// Rule U (§5.5, `spec/edits.md` §8.2): [`Report::add_at`] for an
    /// observer that got a verify job, with `pre` its map shard of the
    /// run's pre round as the caller read it for `map` (the same read, so
    /// that `pre` is the shard whose content id `map` carries). Everything
    /// `add_at` does is done: the state table, and the `rule_use`,
    /// `binding`, `spellings`, ownership and other sections read and folded
    /// as for the job's own verdict. Then only the comparison's verdict is
    /// replaced: the observer is `Unchanged` when
    ///
    /// - the job's verdict is `verified` or `mismatch` as `add_at` accepts
    ///   it (an `unverifiable`, `not_parsed` or `failed` job keeps its
    ///   state);
    /// - the trusted identity check holds of `pre`, as for
    ///   [`Report::add_unchanged_at`]: it is this observer's map shard of
    ///   the pre round, `ok`, with `inputs`, none of which is a file of the
    ///   overlay by path or by identity ([`Report::identities`]), and every
    ///   overlay file has an identity (an overlay replaces existing files
    ///   and creates none, `spec/edits.md` §7.1: an entry with no identity
    ///   is a path that finds nothing, which may be a file the image
    ///   creates, and no observer is then unchanged);
    /// - no `Use` of the job's `rule_use` has `via` other than 0: no rule
    ///   matched a key of the observer, so its digests are the empty
    ///   table's (`spec/digest.md` §3.4). A rule matches the key an edit
    ///   produces: an identical image in which one matched holds an owned
    ///   entity that already had the new name, which is not stale, and
    ///   which only the comparison sees (§5.5).
    ///
    /// An `Unchanged` observer adds no finding, no tier and no used
    /// exemption; its notes (§4.4) are folded for information and make no
    /// finding. It counts as compared for the closed-world check. Its two
    /// walks' group sums are compared ([`WALKS_DIFFER_COUNTER`]).
    ///
    /// # Panics
    ///
    /// As [`Report::add_at`].
    pub fn add_unchanged_with_job_at(
        &mut self,
        position: u64,
        observer: &Digest,
        main: &[u8],
        verify: Option<&Shard>,
        map: Option<MapShard>,
        pre: &Shard,
    ) {
        self.add_inner(
            "add_unchanged_with_job_at",
            position,
            observer,
            main,
            (verify, map),
            Some(pre),
        );
    }

    #[allow(clippy::too_many_lines, reason = "one observer's state table, §7")]
    fn add_inner(
        &mut self,
        what: &str,
        position: u64,
        observer: &Digest,
        main: &[u8],
        (verify, map): (Option<&Shard>, Option<MapShard>),
        pre: Option<&Shard>,
    ) {
        assert!(
            position < self.header.plan_observers,
            "Report::{what}: position {position} is not in the plan of {}",
            self.header.plan_observers
        );
        // Both checked before either is kept: a refused call changes
        // nothing.
        assert!(
            !self.positions.contains(&position),
            "Report::{what}: position {position} added twice"
        );
        assert!(!self.observers.contains(observer), "Report::{what}: an observer added twice");
        if let Some(shard) = verify.filter(|s| s.phase == Phase::Verify) {
            self.record_residue_inputs(observer, shard);
        }
        self.positions.insert(position);
        self.observers.insert(*observer);
        let index = position;
        self.selected += 1;
        self.invalidate_aggregate_caches();
        // Why the shard is not this run's, when it is not: the message of
        // the observer (§7.1), never the foreign shard's own.
        let mut refused = verify.and_then(|s| self.ours(s, observer).err());
        let ours = verify.filter(|_| refused.is_none());
        let mut judged = if refused.is_some() { Judged::failed(None) } else { judge(ours, map) };
        if refused.is_none() {
            refused = judged.reason.take();
        }
        // The sections of an ok shard the state table accepts. The fold is
        // the last check: it refuses before it changes anything, and its
        // refusal makes the shard no shard of this run (§10.4).
        let accepted = judged.verdict.is_some();
        // `Some(stale)` when the sections were read.
        let mut read = None;
        let no_edit = pre.is_some_and(|pre| self.edit_reaches(observer, pre).is_none());
        if let (Some(s), true) = (ours, accepted) {
            match self.read_sections(index, observer, main, s, (judged.state, no_edit)) {
                Ok(stale) => read = Some(stale),
                Err(e) => {
                    judged = Judged::failed(None);
                    refused = Some(e);
                }
            }
        }
        // The notes of a shard that was compared (§4.4): read whatever the
        // option; under `--strict-names` / `--strict-strings`, each is a finding.
        let strict = self.fold_notes(index, main, ours, judged.state);
        // Rule U (§5.5): only the comparison's verdict is replaced, after
        // every section was read as for the job's own verdict.
        let unchanged = match (pre, ours) {
            (Some(pre), Some(post))
                if no_edit && matches!(judged.state, State::Verified | State::Mismatch) =>
            {
                self.rule_u(index, observer, main, pre, post)
            }
            _ => false,
        };
        let state = if unchanged {
            State::Unchanged
        } else if strict > 0 {
            State::Mismatch
        } else {
            judged.state
        };
        // §7.4 `strings_changed` (WP-285): without a namespace rule a
        // changed string literal step 2r accepted is a change of bytes a
        // program can read at run time, which no comparison sees. The
        // observer is never strict, and the run's strict verdict not
        // `verified`.
        if !self.relaxed_fold.has_namespace_rule
            && matches!(state, State::Verified | State::Mismatch)
        {
            let n = ours
                .and_then(|s| s.relaxed.as_deref())
                .unwrap_or_default()
                .iter()
                .fold(0u64, |n, a| n.saturating_add(a.strings));
            if n > 0 {
                self.strings_by_outcome.insert(index, n);
            }
        }
        // §7.4 `declared_site` (WP-291): the findings Rule S accepted.
        if state == State::Mismatch
            && let Some(n) =
                ours.and_then(|s| counter(s, SITES_ACCEPTED_COUNTER)).filter(|&n| n > 0)
        {
            self.sites_by_outcome.insert(index, n);
        }
        // §7.4 `string_qualified_name` (WP-285): the refusal of a qualified
        // name in a stringized argument, counted apart.
        if !self.relaxed_fold.has_namespace_rule
            && let Some(n) =
                ours.and_then(|s| counter(s, STRING_QUALIFIED_COUNTER)).filter(|&n| n > 0)
        {
            self.string_qualified.insert(index, n);
        }
        if state == State::Mismatch && self.rebuilt.hints.values().any(|p| p.contains_key(&index)) {
            self.rebuilt.mismatch.insert(index);
        }
        if state == State::Mismatch
            && self.read_only_cuts.values().any(|c| c.observers.contains_key(&index))
        {
            self.read_only_cuts_mismatch.insert(index);
        }
        // Section 64's text lists (§9.4): only the shards of `mismatch` or
        // stale observers, now that the state is final.
        if let (Some(stale), Some(cuts)) = (read, ours.and_then(|s| s.read_only_cuts.as_ref()))
            && (stale || state == State::Mismatch)
        {
            let pending = state != State::Mismatch
                && ours.and_then(|s| s.rule_use.as_ref()).is_some_and(|u| !u.created.is_empty());
            self.fold_read_only_cuts_affected(cuts, pending.then_some(index));
        }
        let (mut findings, mut indeterminate, mut listed) = (0, 0, 0);
        let (mut definite, mut recorded) = (0, 0);
        let mut by_cause = BTreeMap::<String, u64>::new();
        let (mut nominations, mut nominations_clear) = (0, 0);
        let (mut kinds, mut tier_refused) = ([0; FindingKind::COUNT], None);
        let (mut equal_undecided, mut differing_rows) = (0, Vec::new());
        let (mut consequence, mut consequence_only) = (0, false);
        let mut not_waived = Vec::new();
        let mut classes = Vec::new();
        if let Some((verdict, counts)) = judged.verdict {
            if matches!(state, State::Verified | State::Mismatch) {
                for k in &verdict.used {
                    if self.scope == ChangedScope::WholeEntity
                        && self.changed.binary_search(k).is_ok()
                    {
                        *self.entities_by_outcome.entry(index).or_default() += 1;
                    }
                    if let Some(n) = self.used.get_mut(k) {
                        *n += 1;
                    }
                }
            }
            if state == State::Mismatch {
                findings = verdict.total.saturating_add(strict);
                indeterminate = counts[kind_index(FindingKind::Indeterminate)]
                    + counts[kind_index(FindingKind::DerivedIndeterminate)];
                listed = verdict.findings.len() as u64 + strict;
                let rejects = Definite::of(ours, verdict, &counts);
                (definite, recorded) = (rejects.count, rejects.recorded);
                kinds = counts;
                tier_refused = ours.and_then(tier_refusal);
                let facts = ours.map_or(&[][..], fresh_facts);
                if !facts.is_empty() {
                    let at = facts.iter().map(|facts| FreshNameAt {
                        observer: *observer,
                        main: main.to_vec(),
                        facts: facts.clone(),
                    });
                    self.fresh_names.insert(index, at.collect());
                }
                equal_undecided =
                    ours.and_then(|s| counter(s, EQUAL_UNDECIDED_COUNTER)).unwrap_or(0);
                differing_rows = ours.and_then(|s| s.differing_rows.clone()).unwrap_or_default();
                nominations = ours.and_then(|s| counter(s, NOMINATIONS_COUNTER)).unwrap_or(0);
                nominations_clear =
                    ours.and_then(|s| counter(s, NOMINATIONS_CLEAR_COUNTER)).unwrap_or(0);
                consequence = ours
                    .and_then(|s| counter(s, CONSEQUENCE_COUNTER))
                    .unwrap_or(0)
                    .min(counts[kind_index(FindingKind::DerivedChanged)]);
                consequence_only = consequence > 0
                    && ours.and_then(|s| counter(s, CONSEQUENCE_ONLY_COUNTER)).unwrap_or(0) > 0;
                if !self.has_residue(observer) {
                    if findings == indeterminate {
                        self.indeterminate_only += 1;
                    }
                    self.tier(index, observer, main, ours.filter(|_| strict == 0));
                }
                self.total = self.total.saturating_add(findings);
                self.listed = self.listed.saturating_add(listed);
                let causes = finding_causes(ours, verdict);
                let blame = finding_blame(ours, verdict);
                for ((f, cause), about) in verdict.findings.iter().zip(&causes).zip(blame) {
                    self.group(index, main, f, About { cause: *cause, ..about });
                }
                classes = ours
                    .and_then(|s| s.blame.as_ref())
                    .map(|b| b.classes.clone())
                    .unwrap_or_default();
                for c in &classes {
                    let row = self.class_rows.entry(c.class.clone()).or_default();
                    row.observers += 1;
                    row.keys = row.keys.saturating_add(c.keys);
                }
                for (f, cause) in verdict.findings.iter().zip(causes) {
                    if f.kind.has_cause() {
                        if self.migration_observers.is_some() {
                            let name = cause.unwrap_or(migration::NO_CAUSE).to_owned();
                            *by_cause.entry(name).or_default() += 1;
                        }
                        let row = self.cause_rows.entry(cause.map(str::to_owned)).or_default();
                        if row.last != Some(index) {
                            row.observers += 1;
                            row.last = Some(index);
                        }
                    }
                }
                not_waived = ours
                    .and_then(|s| s.causes.as_ref())
                    .map(|c| c.not_waived.clone())
                    .unwrap_or_default();
                for n in &not_waived {
                    let id = (n.rule.clone(), n.cause.clone(), n.kind.clone());
                    let row = self.not_waived.entry(id).or_default();
                    row.observers += 1;
                    row.keys = row.keys.saturating_add(n.keys);
                }
                if self.migration_observers.is_some() {
                    let definite = Definite::of(ours, verdict, &counts);
                    // WP-264: only these can make the gate revert the unit
                    // that holds the key (`spec/migrate.md` §8 step 2).
                    self.migration_findings
                        .entry(*observer)
                        .or_default()
                        .extend(definite.listed().filter_map(|f| f.key));
                    for (f, cause) in verdict.findings.iter().zip(finding_causes(ours, verdict)) {
                        if f.kind == FindingKind::SideEffectUnplaced {
                            self.migration_unplaced.entry(*observer).or_default().insert(
                                migration::Unplaced {
                                    name: f.name.clone(),
                                    cause: cause.unwrap_or_default().to_owned(),
                                },
                            );
                        }
                    }
                    if let Some(by_reader) = &mut self.ladder_findings {
                        by_reader.entry(*observer).or_default().extend(definite.listed().cloned());
                    }
                }
            }
        }
        let message = match state {
            State::Unverifiable => {
                judged.verdict.map(|(v, _)| v.reason.clone()).unwrap_or_default()
            }
            State::NotParsed | State::NeverParsed | State::Failed => {
                refused.or_else(|| ours.map(|s| s.outcome.message.clone())).unwrap_or_default()
            }
            State::Mismatch | State::Verified | State::Unchanged => String::new(),
        };
        // Its job compared (its sections are folded): evidence for the
        // closed-world check as a `verified` or `mismatch` observer is.
        self.compared += u64::from(unchanged);
        self.record_state(
            index,
            NotVerified {
                observer: *observer,
                main: main.to_vec(),
                state,
                message,
                findings,
                indeterminate,
                listed,
                definite,
                recorded,
                causes: by_cause,
                nominations,
                nominations_clear,
                not_waived,
                classes,
                overlay_read: None,
                independent: None,
                kinds,
                notes: strict,
                tier_refused,
                equal_undecided,
                differing_rows,
                consequence,
                consequence_only,
            },
            ours,
            no_edit,
        );
    }

    /// An observer that got no verify job because it is **unchanged**
    /// (§5.5, `spec/edits.md` §8.2; `spec/landed/edits/WP-076.md` §2): one
    /// call per such observer, as [`Report::add_at`] for the others, with
    /// `map` its map shard of the run's pre round. The report decides
    /// "unchanged" itself, from that shard, and does not take the caller's
    /// word for it: the observer is `Unchanged` only if the run has an
    /// overlay ([`Report::overlay`]) and no rule, and `map` is this
    /// observer's shard of phase `map` and round `pre_round`, `ok`, with
    /// `inputs`, none of which is a file of the overlay, by path or by
    /// the identities given ([`Report::identities`]: an input or an
    /// overlay file with none, or no identities given, is not
    /// unchanged). Anything else makes it `Failed`, with the reason as its
    /// message.
    ///
    /// # Panics
    ///
    /// As [`Report::add_at`].
    pub fn add_unchanged_at(&mut self, position: u64, observer: &Digest, main: &[u8], map: &Shard) {
        assert!(
            position < self.header.plan_observers,
            "Report::add_unchanged_at: position {position} is not in the plan of {}",
            self.header.plan_observers
        );
        assert!(
            !self.positions.contains(&position),
            "Report::add_unchanged_at: position {position} added twice"
        );
        assert!(
            !self.observers.contains(observer),
            "Report::add_unchanged_at: an observer added twice"
        );
        if map.phase == Phase::Map {
            self.record_residue_inputs(observer, map);
        }
        self.positions.insert(position);
        self.observers.insert(*observer);
        self.selected += 1;
        self.invalidate_aggregate_caches();
        let why = self.not_unchanged(observer, map);
        let state = if why.is_none() { State::Unchanged } else { State::Failed };
        let overlay_read = (map.observer == *observer).then(|| self.overlay_read(map)).flatten();
        if state == State::Unchanged {
            self.record_unmarked_invalid(counter(map, "digest.invalid.unmarked").unwrap_or(0));
        }
        self.record_state(
            position,
            NotVerified {
                observer: *observer,
                main: main.to_vec(),
                state,
                message: why.unwrap_or_default(),
                findings: 0,
                indeterminate: 0,
                listed: 0,
                definite: 0,
                recorded: 0,
                causes: BTreeMap::new(),
                nominations: 0,
                nominations_clear: 0,
                consequence: 0,
                consequence_only: false,
                not_waived: Vec::new(),
                classes: Vec::new(),
                overlay_read,
                independent: None,
                kinds: [0; FindingKind::COUNT],
                notes: 0,
                tier_refused: None,
                equal_undecided: 0,
                differing_rows: Vec::new(),
            },
            None,
            state == State::Unchanged,
        );
    }

    /// `no_edit`: [`Report::edit_reaches`] has no reason.
    fn record_state(
        &mut self,
        position: u64,
        mut entry: NotVerified,
        post: Option<&Shard>,
        no_edit: bool,
    ) {
        if entry.overlay_read.is_none() {
            entry.overlay_read = post.and_then(|s| self.overlay_read(s));
        }
        if let Some(observers) = &mut self.migration_observers {
            let row = migration::ObserverRow::new(
                entry.observer,
                entry.state,
                self.overlay.as_deref(),
                post,
                no_edit,
            );
            observers.insert(position, row);
        }
        self.compared += u64::from(matches!(entry.state, State::Verified | State::Mismatch));
        self.any_bad |= matches!(entry.state, State::Mismatch | State::NotParsed);
        if self.has_residue(&entry.observer) {
            let message = std::mem::replace(&mut entry.message, "residue".to_owned());
            entry.independent = Some((entry.state, message));
            entry.state = State::Unverifiable;
        }
        self.states[entry.state.index()] += 1;
        match entry.overlay_read {
            Some(true) => self.overlay_read[entry.state.index()].0 += 1,
            Some(false) => self.overlay_read[entry.state.index()].1 += 1,
            None => {}
        }
        let accepted = matches!(entry.state, State::Verified | State::Unchanged);
        self.all_good &= accepted;
        if accepted {
            self.accepted.insert(position, (entry.observer, entry.main, entry.state));
        } else {
            self.not_verified.insert(position, entry);
        }
    }

    /// Whether the image `s` (a verify shard of this run, or the map shard
    /// of an unchanged candidate) read a file of the overlay (§7.1
    /// `overlay_read`, WP-287): one of its `inputs` is a file of the
    /// overlay by path, or has the identity of one when identities were
    /// given ([`Report::identities`]). `None` in a run without an overlay
    /// or for a shard without `inputs`. Report only: no state reads it.
    fn overlay_read(&self, s: &Shard) -> Option<bool> {
        let o = self.overlay.as_ref()?;
        let inputs = s.inputs.as_ref()?;
        let by_path = inputs.iter().any(|i| o.overlay.find(&i.path).is_some());
        let by_identity = self.identities.as_ref().is_some_and(|ids| {
            inputs.iter().any(|i| ids.ids.get(&i.path).is_some_and(|id| ids.overlaid.contains(id)))
        });
        Some(by_path || by_identity)
    }

    /// Why an observer given to [`Report::add_unchanged_at`] is not
    /// unchanged; `None` when it is.
    fn not_unchanged(&self, observer: &Digest, map: &Shard) -> Option<String> {
        if self.overlay.is_none() {
            return Some("the observer got no verify job in a run without an overlay".to_owned());
        }
        if self.has_rules() {
            return Some("the observer got no verify job in a run with rules".to_owned());
        }
        self.edit_reaches(observer, map)
            .map(|why| format!("the observer got no verify job and {why}"))
    }

    /// The one answer to "does an edit reach this reader": the trusted
    /// identity check of `spec/edits.md` §8.2, over `map`, the observer's
    /// map shard of the pre round. Why the observer may have read an overlay
    /// file, or `None` when it read none. Its inputs are the original ones,
    /// with its [`Report::command_files`], by path and by identity. In a
    /// migration only a file whose bytes change is an edit
    /// ([`Report::migration_edits`]). Rule U, [`Report::add_unchanged_at`]
    /// and [`Report::migration_base_readers`] all read this answer. Fails
    /// closed: a run with no overlay, an input or an overlay file with no
    /// identity, or no identities given, is a reason.
    fn edit_reaches(&self, observer: &Digest, map: &Shard) -> Option<String> {
        let Some(o) = &self.overlay else {
            return Some("the run has no overlay".to_owned());
        };
        self.edit_reach().why(&o.overlay, observer, map)
    }

    /// What `Report::edit_reaches` answers from, but for the overlay.
    pub fn edit_reach(&self) -> EditReach {
        EditReach {
            pre: self.pre,
            migration: self.migration_edits.is_some(),
            identities: self.identities.clone(),
            command_files: Arc::clone(&self.command_files),
        }
    }

    /// Rule U (§5.5) for an observer that no edit reaches
    /// ([`Report::edit_reaches`]) and whose job's verdict, `post`, the state
    /// table accepted as `verified` or `mismatch`: whether it is `unchanged`
    /// (no rule matched a key of it, and in a migration it has no
    /// [`LINKER_TEXT_COUNTER`]). Folds [`IdenticalFold`].
    fn rule_u(
        &mut self,
        index: u64,
        observer: &Digest,
        main: &[u8],
        pre: &Shard,
        post: &Shard,
    ) -> bool {
        if self.migration_edits == Some(false) {
            return false;
        }
        if post.rule_use.as_ref().is_some_and(|u| u.uses.iter().any(|x| x.via != 0)) {
            self.identical.rule_matched += 1;
            return false;
        }
        // The migration can change the entity that the text names.
        if self.migration_edits.is_some() && counter(post, LINKER_TEXT_COUNTER).is_some() {
            return false;
        }
        self.identical.unchanged += 1;
        if post.verdict.as_ref().is_some_and(|v| v.kind == VerdictKind::Mismatch) {
            self.identical.overruled.insert(index, *observer);
        }
        if !equal_group_sums(pre, post) {
            self.identical.walks_differ.insert(index, main.to_vec());
        }
        true
    }

    /// Rule U's fold ([`Report::add_unchanged_with_job_at`]).
    pub fn identical(&self) -> &IdenticalFold {
        &self.identical
    }

    /// Folds the `rule_use` of a `verified` or `mismatch` shard (§9.2): the
    /// rules used, the stale pairs with the entities they stand for, the
    /// kept keys seen and their names. Whether the observer is stale.
    fn fold_rule_use(&mut self, index: u64, main: &[u8], shard: &Shard, u: &RuleUse) -> bool {
        let mut is_stale = false;
        self.rule_use_folded += 1;
        for x in &u.uses {
            let r = usize::try_from(x.rule).unwrap_or(usize::MAX);
            if x.via != 0 || x.direct != 0 || x.kept_via != 0 {
                self.used_rules[r] = true;
            }
            if x.direct != 0 || x.kept_via != 0 {
                let pair = Stale {
                    rule: x.rule,
                    observer: shard.observer,
                    direct: x.direct,
                    kept_via: x.kept_via,
                };
                let entities: Vec<_> = u
                    .named
                    .iter()
                    .filter(|n| n.how != How::KeptUnfit && n.rule == x.rule)
                    .cloned()
                    .collect();
                // `named_agrees` checked the rows are no more than the
                // counts.
                let entities_more = (x.direct + x.kept_via) - entities.len() as u64;
                let rowless_more = rowless(shard, x.rule);
                let main = main.to_vec();
                let at = StaleAt { stale: pair, main, entities, entities_more, rowless_more };
                is_stale = true;
                if self.stale.insert((x.rule, index), at).is_none() {
                    self.stale_count += 1;
                }
            }
        }
        for k in &u.kept {
            // Checked against the table by `ours` (A4).
            if let Some(n) = usize::try_from(k.index).ok().and_then(|i| self.kept_seen.get_mut(i)) {
                n.seen += 1;
                n.held += u64::from(k.held > 0);
                n.via += u64::from(k.via > 0);
                n.unfit += u64::from(k.unfit > 0);
            }
        }
        // A name for each kept key an entity listed has: a `kept_via`
        // row's key is the kept key it moved, a `kept_unfit` row's rule
        // the key's index.
        for x in &u.named {
            let i = match x.how {
                How::KeptUnfit => usize::try_from(x.rule).ok(),
                How::KeptVia => self.kept.binary_search(&x.key).ok(),
                How::Direct => None,
            };
            if let Some(n) = i.and_then(|i| self.kept_seen.get_mut(i))
                && n.name.as_ref().is_none_or(|m| x.name < *m)
            {
                n.name = Some(x.name.clone());
            }
        }
        is_stale
    }

    /// The `spellings` of a shard that `read_sections` reads: folded with
    /// `fold`, else checked.
    fn fold_spellings(
        &mut self,
        index: u64,
        observer: &Digest,
        main: &[u8],
        s: &Shard,
        (fold, no_edit): (bool, bool),
    ) -> Result<(), String> {
        let position = usize::try_from(index).unwrap_or(usize::MAX);
        if let (Some(o), Some(section)) = (&mut self.overlay, &s.spellings)
            && !o.fold.is_empty()
        {
            let inputs = s.inputs.as_deref().unwrap_or(&[]);
            if fold {
                let not_asked = no_edit
                    .then(|| migration::not_asked(&o.overlay, observer, s.inputs.as_deref()))
                    .flatten();
                let not_asked = |i| not_asked.as_ref().is_some_and(|not_asked| not_asked(i));
                let added = o
                    .fold
                    .add_except(position, inputs, section, not_asked)
                    .map_err(|e| refused_spellings(&e))?;
                if added.first {
                    self.firsts.insert(position, (*observer, main.to_vec()));
                }
                if added.not_asked > 0 {
                    let (observer, main) = (*observer, main.to_vec());
                    let row = BaseReader { observer, main, obligations: added.not_asked };
                    o.base_readers.insert(index, row);
                }
            } else if let Err(e) = o.fold.check(inputs, section) {
                return Err(refused_spellings(&e));
            }
        }
        Ok(())
    }

    /// The `spellings` and `rule_use` of an `ok` shard the state table
    /// accepted as `state`, of the observer at plan position `index`; the
    /// reason if the fold refuses the section (the shard is then not this
    /// run's, and nothing of it is read). An unverifiable shard's post-image
    /// may not be the run's (§9.3, §10.6): its sections are checked (by
    /// `ours` and the overlay's fold), not folded. `no_edit` as in
    /// `record_state`. `Ok(true)` when the observer is stale (it recorded a
    /// stale pair).
    fn read_sections(
        &mut self,
        index: u64,
        observer: &Digest,
        main: &[u8],
        s: &Shard,
        (state, no_edit): (State, bool),
    ) -> Result<bool, String> {
        let mut is_stale = false;
        let fold = matches!(state, State::Verified | State::Mismatch);
        self.fold_spellings(index, observer, main, s, (fold, no_edit))?;
        // Section 44 (WP-180 fix round 4): a fact about the post-image, read
        // whatever the verdict (`ours` refused it under no rule), after
        // the one check that can refuse the shard.
        if let Some(p) = &s.ownership_pending {
            let at = PendingAt {
                sites: s.pending_sites,
                observer: *observer,
                main: main.to_vec(),
                pending: p.clone(),
            };
            self.ownership_pending.insert(index, at);
        }
        // Section 47 (WP-180 limit (iii) option (c)): informational, folded
        // across every accepted `ok` shard (does not affect verdict).
        self.fold_limit_iii(index, main, s);
        if let Some(t) = &s.token_homes {
            let verified = state == State::Verified;
            self.token_homes.insert(index, (main.to_vec(), verified, t.clone()));
        }
        if let Some(cuts) = &s.read_only_cuts {
            self.fold_read_only_cuts(index, main, cuts);
        }
        // Section 68 (`one_sided_derived`, ignorable) and `Verdict::only_pre` /
        // `only_post`: report-only fold over every compared shard (including
        // observers Rule U later marks `unchanged`).
        if fold {
            if let Some(v) = &s.verdict {
                self.one_sided_pre_total = self.one_sided_pre_total.saturating_add(v.only_pre);
                self.one_sided_post_total = self.one_sided_post_total.saturating_add(v.only_post);
            }
            if let Some(section) = &s.one_sided_derived {
                self.fold_one_sided_derived(index, main, section);
            }
        }
        if let (true, Some(u)) = (fold, &s.rule_use) {
            is_stale = self.fold_rule_use(index, main, s, u);
            if !u.created.is_empty() {
                self.fold_imports(index, u, s);
                is_stale = u.uses.iter().any(|x| self.stale.contains_key(&(x.rule, index)));
            }
        }
        // WP-143 Item 5: informational surplus counts over `verified` and
        // `mismatch` shards, folded per rule.
        if let (true, Some(surplus)) = (fold, &s.surplus) {
            for x in surplus {
                let entry = self.surplus.entry(x.rule).or_default();
                entry.0 = entry.0.saturating_add(x.references);
                entry.1 += 1;
            }
        }
        // WP-144: section 34 (`existing_use`), folded over verified and
        // mismatch shards only (as `rule_use.kept` is).
        if let (true, Some(e)) = (fold, &s.existing_use) {
            for &i in &e.existing {
                // Checked against `Declared.existing` by `ours`.
                if let Some(n) = usize::try_from(i).ok().and_then(|i| self.existing_seen.get_mut(i))
                {
                    *n += 1;
                }
            }
            for &i in &e.local {
                // Checked against `Declared.existing_local` by `ours`.
                if let Some(n) =
                    usize::try_from(i).ok().and_then(|i| self.existing_local_seen.get_mut(i))
                {
                    *n += 1;
                }
            }
        }
        // WP-118 R7.3: section 33, whatever the verdict.
        if let Some(r) = &s.rebuilt_use {
            let fold = &mut self.rebuilt;
            for &i in &r.relied {
                // Checked against the list by `ours`.
                if let Some(n) = usize::try_from(i).ok().and_then(|i| fold.relied.get_mut(i)) {
                    *n += 1;
                }
            }
            for d in &r.declares {
                let row = fold.declares.entry((d.file.clone(), d.rule)).or_default();
                row.observers += 1;
                row.mapped = row.mapped.max(d.mapped);
                row.left = row.left.max(d.left);
                row.left_kept = row.left_kept.max(d.left_kept);
            }
            for h in &r.hints {
                fold.hints.entry(h.clone()).or_default().insert(index, main.to_vec());
            }
        }
        // WP-189 (`spec/verify.md` §9.3, `m4-trusted-base-gaps.md` §3.3):
        // fold section 58 (`relaxed`) over verified and mismatch shards,
        // grouping changed set sites by `(Accepted.pattern, ChangedSite.index)`.
        if let (true, Some(relaxed)) = (fold, &s.relaxed) {
            self.fold_relaxed_patterns(index, observer, main, relaxed);
        }
        Ok(is_stale)
    }

    fn fold_relaxed_patterns(
        &mut self,
        index: u64,
        observer: &Digest,
        main: &[u8],
        relaxed: &[slip_model::relaxed::Accepted],
    ) {
        let mut observer_had_patterns = false;
        let mut seen_keys: BTreeSet<Digest> = BTreeSet::new();
        for a in relaxed {
            if a.changed.is_empty() {
                continue;
            }
            observer_had_patterns = true;
            let site_count = a.changed.len() as u64;
            let exposed = a.changed.iter().any(|c| c.flags & CHANGED_EXPOSED != 0);
            let first_in_observer = seen_keys.insert(a.key);
            match self.patterns.accepted_keys.get_mut(&a.key) {
                Some(entry) => {
                    if first_in_observer {
                        entry.observers = entry.observers.saturating_add(1);
                    }
                    entry.sites = entry.sites.max(site_count);
                    entry.exposed |= exposed;
                    if index < entry.first_at
                        || (index == entry.first_at && entry.name.is_empty() && !a.name.is_empty())
                    {
                        entry.first_at = index;
                        entry.file.clone_from(&a.file);
                        entry.name.clone_from(&a.name);
                    }
                }
                None => {
                    self.patterns.accepted_keys.insert(
                        a.key,
                        PatternKeyEntry {
                            file: a.file.clone(),
                            name: a.name.clone(),
                            observers: 1,
                            sites: site_count,
                            first_at: index,
                            exposed,
                        },
                    );
                }
            }
            self.patterns.pairs = self.patterns.pairs.saturating_add(1);
            self.patterns.sites = self.patterns.sites.saturating_add(site_count);
            for cs in &a.changed {
                let witnessed = cs.rows > 0;
                let owned = cs.flags & CHANGED_OWNED != 0;
                self.patterns.any_owned |= owned;
                let track = self.pattern_premise.requested;
                match self.patterns.by_site.get_mut(&(a.pattern, cs.index)) {
                    Some(entry) => {
                        entry.witnessed |= witnessed;
                        entry.all_owned &= owned;
                        if track {
                            entry.participants.insert(index);
                        }
                        if index < entry.first_at {
                            entry.first_at = index;
                            entry.key = a.key;
                            entry.file.clone_from(&a.file);
                            entry.name.clone_from(&a.name);
                        }
                    }
                    None => {
                        self.patterns.by_site.insert(
                            (a.pattern, cs.index),
                            PatternSite {
                                key: a.key,
                                file: a.file.clone(),
                                name: a.name.clone(),
                                index: cs.index,
                                witnessed,
                                all_owned: owned,
                                participants: track.then_some(index).into_iter().collect(),
                                first_at: index,
                            },
                        );
                    }
                }
            }
        }
        if observer_had_patterns {
            if self.pattern_premise.requested {
                self.patterns.participants.insert(index, (*observer, main.to_vec()));
            }
            self.patterns.observers = self.patterns.observers.saturating_add(1);
        }
    }

    /// Folds the `names_changed` and `strings_changed` notes (and WP-136
    /// unmarked-invalid counts) of a compared shard, returning how many strict
    /// findings (`--strict-names` / `--strict-strings`) they contribute.
    fn fold_notes(&mut self, index: u64, main: &[u8], ours: Option<&Shard>, state: State) -> u64 {
        let Some(s) = ours.filter(|_| matches!(state, State::Verified | State::Mismatch)) else {
            return 0;
        };
        self.record_unmarked_invalid(
            counter(s, "digest.invalid.unmarked")
                .unwrap_or(0)
                .saturating_add(counter(s, "verify.invalid.unmarked.pre").unwrap_or(0)),
        );
        let notes = s.names.as_ref().map_or(&[][..], |n| n.notes.as_slice());
        for n in notes {
            self.note(index, main, n);
        }
        if let Some(count) = counter(s, DEFERRED_STRINGS).filter(|&n| n > 0) {
            let unwitnessed = counter(s, UNWITNESSED_STRINGS).unwrap_or(0);
            self.deferred_strings
                .insert(index, DeferredStrings { main: main.to_vec(), count, unwitnessed });
        }
        let mut string_count = 0u64;
        for a in s.relaxed.as_deref().unwrap_or_default().iter().filter(|a| a.strings > 0) {
            self.string_note(index, main, a);
            string_count += 1;
        }
        (if self.strict.names { notes.len() as u64 } else { 0 })
            .saturating_add(if self.strict.strings { string_count } else { 0 })
    }

    /// Folds one note of the observer at plan position `index` into the
    /// run's notes (each key once).
    fn note(&mut self, index: u64, main: &[u8], n: &NameNote) {
        match self.names.get_mut(&n.key) {
            None => {
                let g = NameGroup {
                    observers: 1,
                    first: main.to_vec(),
                    first_at: index,
                    name: n.name.clone(),
                    file: n.file.clone(),
                };
                self.names.insert(n.key, g);
            }
            Some(g) => {
                g.observers += 1;
                if index < g.first_at {
                    g.first_at = index;
                    main.clone_into(&mut g.first);
                    n.name.clone_into(&mut g.name);
                    n.file.clone_into(&mut g.file);
                }
            }
        }
    }

    /// The run's notes in the report's order: by name, then key.
    fn sorted_names(&self) -> Vec<(&Digest, &NameGroup)> {
        let mut v: Vec<_> = self.names.iter().collect();
        v.sort_by(|a, b| (&a.1.name, a.0).cmp(&(&b.1.name, b.0)));
        v
    }

    /// How many keys were noted `names_changed` in this run (each once,
    /// whatever the number of observers that noted it).
    pub fn names_changed(&self) -> usize {
        self.names.len()
    }

    /// Folds one accepted stringised-argument entry (`strings > 0`) of the
    /// observer at plan position `index` into the run's string notes (each key
    /// once).
    fn string_note(&mut self, index: u64, main: &[u8], a: &slip_model::relaxed::Accepted) {
        match self.strings.get_mut(&a.key) {
            None => {
                let g = StringGroup {
                    observers: 1,
                    first: main.to_vec(),
                    first_at: index,
                    name: a.name.clone(),
                    file: a.file.clone(),
                    count: a.strings,
                };
                self.strings.insert(a.key, g);
            }
            Some(g) => {
                g.observers += 1;
                g.count = g.count.max(a.strings);
                if index < g.first_at {
                    g.first_at = index;
                    main.clone_into(&mut g.first);
                    a.name.clone_into(&mut g.name);
                    a.file.clone_into(&mut g.file);
                }
            }
        }
    }

    /// The run's string notes in the report's order: by name, then key.
    fn sorted_strings(&self) -> Vec<(&Digest, &StringGroup)> {
        let mut v: Vec<_> = self.strings.iter().collect();
        v.sort_by(|a, b| (&a.1.name, a.0).cmp(&(&b.1.name, b.0)));
        v
    }

    /// How many keys were noted `strings_changed` in this run (each once,
    /// whatever the number of observers that noted it).
    pub fn strings_changed(&self) -> usize {
        self.strings.len()
    }

    /// Total changed string-site markers across unique keys noted
    /// `strings_changed` in this run (`m4-trusted-base-gaps.md` §4.3).
    pub fn string_markers(&self) -> u64 {
        self.strings.values().map(|g| g.count).fold(0u64, u64::saturating_add)
    }

    /// Folds one listed finding of the observer at plan position `index`
    /// into its group.
    fn group(&mut self, index: u64, main: &[u8], f: &Finding, about: About<'_>) {
        let id = (kind_index(f.kind) as u8, f.key);
        match self.groups.get_mut(&id) {
            None => {
                let g = FindingGroup {
                    observers: 1,
                    last: index,
                    first: main.to_vec(),
                    first_at: index,
                    shown: f.clone(),
                    shown_at: index,
                    cause: about.cause.map(str::to_owned),
                    field: about.field.map(str::to_owned),
                    reason: about.reason.map(str::to_owned),
                    attempt: about.attempt,
                };
                self.groups.insert(id, g);
            }
            Some(g) => {
                if g.last != index {
                    g.observers += 1;
                    g.last = index;
                }
                if index < g.first_at {
                    g.first_at = index;
                    main.clone_into(&mut g.first);
                }
                // A named finding over an unnamed one, then the lower
                // position; within one observer, the first listed.
                let (named, shown_named) = (!f.name.is_empty(), !g.shown.name.is_empty());
                if (named && !shown_named) || (named == shown_named && index < g.shown_at) {
                    g.shown = f.clone();
                    g.shown_at = index;
                    g.cause = about.cause.map(str::to_owned);
                    g.field = about.field.map(str::to_owned);
                    g.reason = about.reason.map(str::to_owned);
                    g.attempt = about.attempt;
                }
            }
        }
    }

    /// The run's verdict over the observers added so far (§7, §9.3, §9.6):
    /// [`combine`] of the states' verdict, the stale pairs, the obligations
    /// that did not pass, and the ownership conflicts + unkeyable entries.
    pub fn verdict(&self) -> RunVerdict {
        self.verdict_with_gate(self.run_wide_failure())
    }

    fn verdict_with_gate(&self, run_wide_failure: bool) -> RunVerdict {
        let states = if self.any_bad
            || !self.pattern_residue().is_empty()
            || !self.strings_by_outcome.is_empty()
            || !self.entities_by_outcome.is_empty()
        {
            RunVerdict::NotVerified
        } else if self.selected > 0 && self.all_good {
            RunVerdict::Verified
        } else {
            RunVerdict::Incomplete
        };
        combine(
            states,
            self.stale_count,
            usize::from(run_wide_failure),
            0,
            self.ownership_pending().count(),
        )
    }

    /// Whether a report-wide condition prevents certifying any observer
    /// independently of its state, stale pairs and pending ownership.
    pub fn run_wide_failure(&self) -> bool {
        (self.pattern_premise.requested && !self.closed_world_complete())
            || self.spellings().iter().any(|o| !o.passed())
            || self.ownership.as_ref().is_some_and(|o| o.issue_count() > 0)
            || self.kept_rejected().next().is_some()
    }

    /// IDs in a verified or unchanged observer state, before the agreement
    /// and run-wide gates. The migration harness reports these explicitly.
    pub fn accepting_observers(&self) -> Vec<Digest> {
        let rejected: BTreeSet<_> = self.not_verified.values().map(|item| item.observer).collect();
        self.observers.iter().filter(|id| !rejected.contains(*id)).copied().collect()
    }

    /// The observers this run does not accept in either tier, in plan order,
    /// with the word of the report for why: the state, or `stale`.
    pub fn refused_readers(&self) -> Vec<(Digest, &'static str)> {
        let by_outcome = self.outcome_observers();
        let mut out: BTreeMap<u64, (Digest, &'static str)> =
            self.stale.iter().map(|(&(_, p), s)| (p, (s.stale.observer, "stale"))).collect();
        for (&p, n) in &self.not_verified {
            if !by_outcome.contains_key(&p) {
                out.insert(p, (n.observer, n.state.name()));
            }
        }
        out.into_values().collect()
    }

    /// Whether this run proves where a kept key is (§9.2, WP-220 fix
    /// round 2): every observer of the plan selected, and each one's
    /// `rule_use` folded (`verified` or `mismatch`). Under `--only`, or
    /// with an observer whose rule use was not read, a key no folded
    /// observer held is listed and changes no verdict: the run claims
    /// less, or is not verified for another reason.
    fn kept_complete(&self) -> bool {
        self.selected == self.header.plan_observers && self.rule_use_folded == self.selected
    }

    /// The kept keys that make the run not verified (§9.2), with their
    /// fold: one an entity of an unfit kind has in some folded observer,
    /// or, when [`Report::kept_complete`], one no folded observer held.
    fn kept_rejected(&self) -> impl Iterator<Item = (&Digest, &KeptSeen)> {
        let complete = self.kept_complete();
        self.kept
            .iter()
            .zip(&self.kept_seen)
            .filter(move |(_, n)| n.unfit > 0 || (complete && n.held == 0))
    }

    /// Every stale pair (§9.2), sorted by `(rule, plan position)`.
    pub fn stale(&self) -> &[Stale] {
        self.stale_flat.get_or_init(|| self.stale.values().map(|s| s.stale).collect())
    }

    /// The entities each stale pair stands for, in the order of
    /// [`Report::stale`]: what the shard listed, and how many with an
    /// ownership row it did not. No plan moves the others (WP-571).
    pub fn stale_entities(
        &self,
    ) -> impl Iterator<Item = (&Stale, &[u8], &[slip_model::agreement::Named], u64)> {
        self.stale.values().map(|s| {
            let more = s.entities_more.saturating_sub(s.rowless_more);
            (&s.stale, s.main.as_slice(), s.entities.as_slice(), more)
        })
    }

    /// The rules no `ok` shard of this run used (§9.2), ascending: indices
    /// of `Declared.rules`. Empty for a run without rules.
    pub fn unused(&self) -> Vec<u64> {
        (0u64..).zip(&self.used_rules).filter(|(_, u)| !**u).map(|(i, _)| i).collect()
    }

    /// Per-rule surplus reference counts folded across `verified` and
    /// `mismatch` observers (`spec/verify.md` §8, §9.4; WP-143 Item 5):
    /// `(rule, references, observers)`, ascending by rule; informational.
    pub fn surplus(&self) -> Vec<(u64, u64, u64)> {
        self.surplus.iter().map(|(&rule, &(refs, obs))| (rule, refs, obs)).collect()
    }

    /// The outcome of every obligation of the overlay (§10.3, §10.6), in
    /// its order; empty for a run without an overlay or obligations.
    pub fn spellings(&self) -> &[Outcome] {
        self.outcomes
            .get_or_init(|| self.overlay.as_ref().map_or_else(Vec::new, |o| o.fold.outcomes()))
    }

    /// The header the report was made with.
    pub(crate) fn header(&self) -> &Header {
        &self.header
    }

    /// The overlay given to [`Report::overlay`], if any.
    pub(crate) fn overlay_given(&self) -> Option<&Overlay> {
        self.overlay.as_ref().map(|o| &o.overlay)
    }

    /// The observer at plan position `position` that is the `first` of an
    /// obligation's failure.
    pub(crate) fn first_at(&self, position: usize) -> Option<&(Digest, Vec<u8>)> {
        self.firsts.get(&position)
    }

    /// The number of observers in each state, in the order of [`State::ALL`].
    pub fn states(&self) -> [u64; 7] {
        self.states
    }

    /// Observers eligible for the outcome tier, in plan order.
    pub fn verified_by_outcome(&self) -> Vec<Digest> {
        self.outcome_observers()
            .into_iter()
            .map(|(pos, (waiver, _))| {
                waiver.map_or_else(|| self.patterns.participants[&pos].0, |w| w.observer)
            })
            .collect()
    }

    fn outcome_observers(&self) -> OutcomeObservers<'_> {
        if self.pattern_premise.requested && !self.closed_world_complete() {
            return BTreeMap::new();
        }
        let mut rows: BTreeMap<_, _> =
            self.by_outcome.iter().map(|(&pos, row)| (pos, (Some(row), 0))).collect();
        for (&pos, &residue) in self.pattern_residue() {
            if self.pattern_outcome(pos, residue) {
                rows.entry(pos).or_default().1 = residue.sites;
            } else {
                rows.remove(&pos);
            }
        }
        rows
    }

    /// §9.3 `outcome_verdict`: the run's tier of [`Report::acceptance`]
    /// (§7.4, WP-284), by its name in the report.
    fn outcome_verdict(&self) -> &'static str {
        match self.acceptance().run {
            acceptance::Tier::Strict => "verified",
            acceptance::Tier::ByOutcome => "verified_by_outcome",
            acceptance::Tier::NotAccepted => "not_verified",
        }
    }

    /// The groups in report order: by `(rank, name, key)` (§7.1).
    fn sorted_groups(&self) -> Vec<&FindingGroup> {
        let mut v: Vec<&FindingGroup> = self.groups.values().collect();
        v.sort_by(|a, b| {
            (a.shown.kind.rank(), &a.shown.name, a.shown.key).cmp(&(
                b.shown.kind.rank(),
                &b.shown.name,
                b.shown.key,
            ))
        });
        v
    }

    /// The exemption entries in the order `changed`, `created`, `removed`
    /// (by key), then `kept` (§9.2, WP-111, by key), then `existing` and
    /// `existing_local` (§9.2, WP-144, in their ascending order).
    fn exemptions(&self) -> Vec<ExemptionRow<'_>> {
        let lists =
            [("changed", &self.changed), ("created", &self.created), ("removed", &self.removed)];
        let mut out = Vec::new();
        for (list, keys) in lists {
            for k in keys {
                out.push(ExemptionRow {
                    list,
                    key: *k,
                    file: None,
                    observers: self.used.get(k).copied().unwrap_or(0),
                });
            }
        }
        for (k, n) in self.kept.iter().zip(&self.kept_seen) {
            out.push(ExemptionRow { list: "kept", key: *k, file: None, observers: n.seen });
        }
        for (k, &n) in self.existing.iter().zip(&self.existing_seen) {
            out.push(ExemptionRow { list: "existing", key: *k, file: None, observers: n });
        }
        for (e, &n) in self.existing_local.iter().zip(&self.existing_local_seen) {
            out.push(ExemptionRow {
                list: "existing_local",
                key: e.key,
                file: Some(&e.file),
                observers: n,
            });
        }
        out
    }

    /// The keys of `Declared.kept` no read shard of this run has (§9.2),
    /// ascending: reported like an exemption no observer needed.
    pub fn unseen_kept(&self) -> Vec<Digest> {
        self.kept
            .iter()
            .zip(&self.kept_seen)
            .filter(|(_, n)| n.seen == 0)
            .map(|(k, _)| *k)
            .collect()
    }

    /// Per key of `Declared.kept`, in its order (§9.2, §9.4, WP-220 fix
    /// round 2): the key and the folded observers that held it, reached it
    /// through a rule, and found it of an unfit kind.
    pub fn kept(&self) -> Vec<(Digest, u64, u64, u64)> {
        self.kept.iter().zip(&self.kept_seen).map(|(k, n)| (*k, n.held, n.via, n.unfit)).collect()
    }

    /// The keys of `Declared.existing` no folded shard of this run matched
    /// (§9.2, WP-144), ascending: reported like a `kept` key with 0
    /// observers, changing no verdict.
    pub fn unseen_existing(&self) -> Vec<Digest> {
        self.existing
            .iter()
            .zip(&self.existing_seen)
            .filter(|(_, n)| **n == 0)
            .map(|(k, _)| *k)
            .collect()
    }

    /// The entries of `Declared.existing_local` no folded shard of this run
    /// matched (§9.2, WP-144), ascending: reported like a `kept` key with 0
    /// observers, changing no verdict.
    pub fn unseen_existing_local(&self) -> Vec<ExistingLocal> {
        self.existing_local
            .iter()
            .zip(&self.existing_local_seen)
            .filter(|(_, n)| **n == 0)
            .map(|(e, _)| e.clone())
            .collect()
    }

    fn observers_json(&self, outcome_count: u64) -> Value {
        let mut observers =
            vec![("plan", uv(self.header.plan_observers)), ("selected", uv(self.selected))];
        for s in State::ALL {
            observers.push((s.name(), uv(self.states[s.index()])));
        }
        observers.push(("indeterminate_only", uv(self.indeterminate_only)));
        observers.push(("verified_by_outcome", uv(outcome_count)));
        if self.pattern_premise.requested {
            let verified = if self.closed_world_complete() {
                self.accepted
                    .iter()
                    .filter(|(pos, (_, _, state))| {
                        *state == State::Verified
                            && !self.pattern_residue().contains_key(pos)
                            && !self.entities_by_outcome.contains_key(pos)
                    })
                    .count() as u64
            } else {
                0
            };
            observers.push(("strict_verified", uv(verified)));
        }
        obj(observers)
    }

    fn findings_json(&self) -> Value {
        let mut groups: Vec<Value> = self
            .sorted_groups()
            .into_iter()
            .map(|g| {
                let f = &g.shown;
                let mut members = vec![
                    ("kind", Value::Str(kind_name(f.kind).to_owned())),
                    ("key", opt_digest(f.key.as_ref())),
                    ("name", Value::Str(f.name.clone())),
                    ("observers", uv(g.observers)),
                    ("first", bytes(&g.first)),
                    ("file", bytes(&f.file)),
                    ("pre", opt_digest(f.pre.as_ref())),
                    ("post", opt_digest(f.post.as_ref())),
                    ("where", f.location.as_ref().map_or(Value::Null, where_json)),
                ];
                if f.kind.has_cause() {
                    members.push(("cause", g.cause.clone().map_or(Value::Null, Value::Str)));
                }
                if let Some(field) = &g.field {
                    members.push(("field", Value::Str(field.clone())));
                }
                if let Some(reason) = &g.reason {
                    members.push(("reason", Value::Str(reason.clone())));
                }
                if let Some(a) = g.attempt {
                    if let Some(k) = a.holder {
                        members.push(("holder", digest(&k)));
                    }
                    if let Some(k) = a.outer {
                        members.push(("outer", digest(&k)));
                    }
                }
                obj(members)
            })
            .collect();
        groups.extend(self.strict_names_groups());
        groups.extend(self.strict_strings_groups());
        obj(vec![
            ("total", uv(self.total)),
            ("listed", uv(self.listed)),
            ("groups", Value::Array(groups)),
        ])
    }

    /// The JSON document of §7.1.
    pub fn to_json(&self) -> Value {
        let h = &self.header;
        let image = h
            .image
            .iter()
            .map(|(s, p)| obj(vec![("subject", bytes(s)), ("post", bytes(p))]))
            .collect();
        let outcome = self.outcome_observers();
        let not_verified = self.not_verified_json();
        let exemptions = self
            .exemptions()
            .into_iter()
            .map(|e| {
                let mut m = vec![("list", Value::Str(e.list.to_owned())), ("key", digest(&e.key))];
                if let Some(f) = e.file {
                    m.push(("file", bytes(f)));
                }
                if e.list == "changed" {
                    m.push(("scope", Value::Str(self.scope.name().to_owned())));
                }
                m.push(("observers", uv(e.observers)));
                obj(m)
            })
            .collect();
        let mut members = vec![
            ("report", Value::Str(REPORT.to_owned())),
            ("plan", digest(&h.plan)),
            ("closed_world", Value::Bool(self.pattern_premise.declared)),
            ("closed_world_effective", Value::Bool(self.closed_world_complete())),
            ("strict_patterns", Value::Bool(self.pattern_premise.strict)),
            ("round", uv(h.round)),
            ("declared", digest(&h.declared)),
            ("rules", digest(&h.rules)),
            ("image", Value::Array(image)),
        ];
        if let Some(o) = &self.overlay {
            members.push(("overlay", digest(&o.id)));
        }
        members.extend([
            ("limit", uv(h.limit)),
            ("locate", uv(h.locate)),
            ("verdict", Value::Str(self.verdict().name().to_owned())),
            ("observers", self.observers_json(outcome.len() as u64)),
            ("findings", self.findings_json()),
            ("not_verified", Value::Array(not_verified)),
            ("exemptions", Value::Array(exemptions)),
        ]);
        if !self.cause_rows.is_empty() {
            members.push(("causes", self.causes_json()));
        }
        if !self.not_waived.is_empty() {
            members.push(("not_waived", self.not_waived_json()));
        }
        if !self.class_rows.is_empty() {
            members.push(("classes", self.classes_json()));
        }
        if self.overlay.is_some() {
            members.push(("overlay_read", self.overlay_read_json()));
        }
        if self.pattern_premise.declared || !self.entities_by_outcome.is_empty() {
            members.push(("outcome_verdict", Value::Str(self.outcome_verdict().to_owned())));
        }
        if !outcome.is_empty() {
            members.push(self.by_outcome_json(&outcome));
        }
        if !self.names.is_empty() {
            members.push((NAMES_CHANGED, self.names_json()));
        }
        if !self.strings.is_empty() {
            members.push(("strings", self.strings_json()));
        }
        if self.has_rules() {
            members.push(("agreement", self.agreement_json()));
        }
        // §9.3, §9.4 (WP-290): only when a limit applies, so a run with a
        // namespace rule keeps its report byte for byte.
        let limits = self.limits_json();
        if !limits.is_empty() {
            members.push(("limits", Value::Array(limits)));
        }
        if let Some(o) = &self.ownership {
            members.push(("ownership", ownership_json(o, &self.ownership_counters)));
        }
        if self.has_rebuilt() {
            members.push(("rebuilt", self.rebuilt_json()));
        }
        if self.has_obligations() {
            members.push(("spellings", self.spellings_json()));
        }
        if self.patterns.pairs > 0 {
            members.push(("patterns", self.patterns_json()));
        }
        if self.unmarked_invalid_decls > 0 {
            members.push(("unmarked_invalid", self.unmarked_invalid_json()));
        }
        if let Some(v) = self.identical_json() {
            members.push(("identical", v));
        }
        members.extend(self.records_json());
        members.push(("run", bytes(&h.run)));
        obj(members)
    }

    /// What the ignorable sections 68 and 71 tell, when there is any.
    fn records_json(&self) -> Vec<(&'static str, Value)> {
        let mut members = Vec::new();
        if self.has_one_sided_derived() {
            members.push(("one_sided_derived", self.one_sided_derived_json()));
        }
        if !self.fresh_names.is_empty() {
            members.push(("fresh_name", self.fresh_name_json()));
        }
        let (readers, keys) = Self::fresh_name_counts(&self.outcome_observers());
        if readers > 0 {
            let of = obj(vec![("readers", uv(readers)), ("keys", uv(keys))]);
            members.push((
                "decided_by_records",
                obj(vec![("readers", uv(readers)), ("fresh_name", of)]),
            ));
        }
        members
    }

    /// Rule U's fold (§5.5, §7.1): present when some observer given with
    /// its pre shard read no overlay file and its job compared.
    fn identical_json(&self) -> Option<Value> {
        let f = &self.identical;
        if f.unchanged == 0 && f.rule_matched == 0 {
            return None;
        }
        Some(obj(vec![
            ("unchanged", uv(f.unchanged)),
            ("rule_matched", uv(f.rule_matched)),
            (WALKS_DIFFER_COUNTER, uv(f.walks_differ.len() as u64)),
            ("walks_differ", Value::Array(f.walks_differ.values().map(|m| bytes(m)).collect())),
        ]))
    }

    /// Rule U's line (§5.5, `spec/edits.md` §10.5), when [`Report::identical`]
    /// has an observer: `identical: unchanged <n>, rule matched <n>,
    /// walks differ <n>`, and one `walks differ <main>` line per observer
    /// of the counter.
    pub fn identical_lines(&self) -> String {
        let f = &self.identical;
        if f.unchanged == 0 && f.rule_matched == 0 {
            return String::new();
        }
        let mut s = format!(
            "identical: unchanged {}, rule matched {}, walks differ {}\n",
            f.unchanged,
            f.rule_matched,
            f.walks_differ.len()
        );
        for m in f.walks_differ.values() {
            let _ = writeln!(s, "walks differ {}", escape(m));
        }
        s
    }

    fn patterns_json(&self) -> Value {
        let p = self.patterns();
        let notes = p
            .notes
            .iter()
            .map(|n| {
                obj(vec![
                    ("key", digest(&n.key)),
                    ("file", bytes(&n.file)),
                    ("name", Value::Str(n.name.clone())),
                    ("observers", uv(n.observers)),
                    ("sites", uv(n.sites)),
                ])
            })
            .collect();
        let unwitnessed = p
            .unwitnessed
            .iter()
            .map(|u| {
                obj(vec![
                    ("key", digest(&u.key)),
                    ("file", bytes(&u.file)),
                    ("name", Value::Str(u.name.clone())),
                    ("index", uv(u.index)),
                ])
            })
            .collect();
        let mut fields = vec![
            ("accepted", uv(p.accepted)),
            ("pairs", uv(p.pairs)),
            ("sites", uv(p.sites)),
            ("notes", Value::Array(notes)),
            ("unwitnessed", Value::Array(unwitnessed)),
        ];
        if self.pattern_premise.requested {
            fields.push((
                "residue_observers",
                Value::Array(
                    self.pattern_residue()
                        .iter()
                        .map(|(&pos, residue)| {
                            obj(vec![
                                ("observer", digest(&self.patterns.participants[&pos].0)),
                                ("sites", uv(residue.sites)),
                            ])
                        })
                        .collect(),
                ),
            ));
        }
        obj(fields)
    }

    fn unmarked_invalid_json(&self) -> Value {
        obj(vec![
            ("observers", uv(self.unmarked_invalid_observers)),
            ("declarations", uv(self.unmarked_invalid_decls)),
        ])
    }

    fn record_unmarked_invalid(&mut self, count: u64) {
        if count > 0 {
            self.unmarked_invalid_observers += 1;
            self.unmarked_invalid_decls = self.unmarked_invalid_decls.saturating_add(count);
        }
    }

    /// §7.1 `causes` (WP-279): per cause of the listed indeterminate
    /// finding groups (`null`: a group no `causes` section names), by
    /// groups descending then cause.
    fn cause_table(&self) -> Vec<CauseLine<'_>> {
        let mut by: BTreeMap<Option<&str>, (u64, u64)> = BTreeMap::new();
        for g in self.groups.values().filter(|g| g.shown.kind.has_cause()) {
            let row = by.entry(g.cause.as_deref()).or_default();
            row.0 += 1;
            if g.shown.pre.is_some() && g.shown.pre == g.shown.post {
                row.1 += 1;
            }
        }
        let mut out: Vec<CauseLine<'_>> = by
            .into_iter()
            .map(|(cause, (groups, same))| CauseLine {
                cause,
                groups,
                observers: self
                    .cause_rows
                    .get(&cause.map(str::to_owned))
                    .map_or(0, |r| r.observers),
                same,
            })
            .collect();
        out.sort_by(|a, b| b.groups.cmp(&a.groups).then_with(|| a.cause.cmp(&b.cause)));
        out
    }

    fn causes_json(&self) -> Value {
        Value::Array(
            self.cause_table()
                .into_iter()
                .map(|c| {
                    obj(vec![
                        ("cause", c.cause.map_or(Value::Null, |c| Value::Str(c.to_owned()))),
                        ("groups", uv(c.groups)),
                        ("observers", uv(c.observers)),
                        ("pre_equals_post", uv(c.same)),
                    ])
                })
                .collect(),
        )
    }

    /// §7.1 `not_waived` (WP-279): the refused observers' `not_waived`,
    /// summed by `(rule, cause, kind)`, in that order.
    fn not_waived_json(&self) -> Value {
        Value::Array(
            self.not_waived
                .iter()
                .map(|((rule, cause, kind), row)| {
                    obj(vec![
                        ("rule", Value::Str(rule.clone())),
                        ("cause", Value::Str(cause.clone())),
                        ("kind", Value::Str(kind.clone())),
                        ("observers", uv(row.observers)),
                        ("keys", uv(row.keys)),
                    ])
                })
                .collect(),
        )
    }

    /// §7.1 `classes` (WP-287): per class of the determinate findings of
    /// the `blame` sections, its observers and findings, by class.
    fn classes_json(&self) -> Value {
        Value::Array(
            self.class_rows
                .iter()
                .map(|(class, row)| {
                    obj(vec![
                        ("class", Value::Str(class.clone())),
                        ("observers", uv(row.observers)),
                        ("keys", uv(row.keys)),
                    ])
                })
                .collect(),
        )
    }

    /// §7.1 `overlay_read` (WP-287): per state of §7, in its order, the
    /// observers whose graded image read a file of the overlay and those
    /// whose did not; a state with neither is left out.
    fn overlay_read_json(&self) -> Value {
        Value::Array(
            State::ALL
                .iter()
                .filter_map(|s| {
                    let (read, not_read) = self.overlay_read[s.index()];
                    (read + not_read > 0).then(|| {
                        obj(vec![
                            ("state", Value::Str(s.name().to_owned())),
                            ("read", uv(read)),
                            ("not_read", uv(not_read)),
                        ])
                    })
                })
                .collect(),
        )
    }

    fn blame_text(&self, out: &mut String) {
        for (class, row) in &self.class_rows {
            let _ = writeln!(out, "class {class} observers {} keys {}", row.observers, row.keys);
        }
        if self.overlay.is_some() {
            for s in State::ALL {
                let (read, not_read) = self.overlay_read[s.index()];
                if read + not_read > 0 {
                    let _ =
                        writeln!(out, "overlay_read {} read {read} not_read {not_read}", s.name());
                }
            }
        }
    }

    fn causes_text(&self, out: &mut String) {
        for c in self.cause_table() {
            let _ = writeln!(
                out,
                "cause {} groups {} observers {} pre_equals_post {}",
                c.cause.unwrap_or("-"),
                c.groups,
                c.observers,
                c.same
            );
        }
        for ((rule, cause, kind), row) in &self.not_waived {
            let _ = writeln!(
                out,
                "not_waived {rule} {cause} {kind} observers {} keys {}",
                row.observers, row.keys
            );
        }
    }

    /// §7.1 (WP-342): a `mismatch` observer is in the tier when its shard
    /// has a `by_outcome` section (which the state table checked); `shard`
    /// is `None` under a strict note, which makes another finding.
    fn tier(&mut self, index: u64, observer: &Digest, main: &[u8], shard: Option<&Shard>) {
        if let Some(b) = shard.and_then(|s| s.by_outcome.as_ref()) {
            let section = b.clone();
            self.by_outcome.insert(
                index,
                ByOutcomeAt {
                    observer: *observer,
                    main: main.to_vec(),
                    section,
                    fresh_name: false,
                },
            );
        } else if let Some(keys) = shard.and_then(|s| self.decided_by_records(s)) {
            let section = ByOutcome {
                keys,
                waived: Vec::new(),
                templates: Vec::new(),
                templates_more: 0,
                nominations: Vec::new(),
            };
            self.by_outcome.insert(
                index,
                ByOutcomeAt { observer: *observer, main: main.to_vec(), section, fresh_name: true },
            );
        }
    }

    /// The findings of a `mismatch` shard when its section 71 decides it:
    /// under the premise, with every condition held, when each finding is an
    /// equal key whose substitutions alone are not accounted for. Of a batch
    /// of renames, section 72 does, when it holds of every rename in it.
    fn decided_by_records(&self, shard: &Shard) -> Option<u64> {
        let facts =
            Some(fresh_facts(shard)).filter(|f| self.fresh_name_premise && !f.is_empty())?;
        let findings = shard.verdict.as_ref()?.total;
        facts.iter().all(|f| f.is_held() && f.keys > 0 && f.keys == findings).then_some(findings)
    }

    /// How many observers and keys the records of the front end decide.
    fn fresh_name_counts(outcome: &OutcomeObservers<'_>) -> (u64, u64) {
        outcome
            .values()
            .filter_map(|(w, _)| w.filter(|w| w.fresh_name))
            .fold((0, 0), |(n, keys), w| (n + 1, keys + w.section.keys))
    }

    /// `decided by records: ...`, when they decide an observer.
    pub fn decided_by_records_text(&self, out: &mut String) {
        let (readers, keys) = Self::fresh_name_counts(&self.outcome_observers());
        if readers > 0 {
            let _ = writeln!(
                out,
                "decided by records: {readers}, of which fresh_name: {readers} readers, {keys} keys"
            );
        }
    }

    /// §7.1 `verified_by_outcome` (WP-342): the member, per observer of
    /// the tier, in plan order, its section 49.
    fn by_outcome_json(&self, outcome: &OutcomeObservers<'_>) -> (&'static str, Value) {
        let list = outcome
            .iter()
            .map(|(&pos, &(waiver, sites))| {
                let (observer, main) = self.outcome_identity(pos, waiver);
                let section = waiver.map(|w| &w.section);
                let waived = section
                    .into_iter()
                    .flat_map(|s| &s.waived)
                    .map(|w| {
                        obj(vec![
                            ("cause", Value::Str(w.cause.clone())),
                            ("kind", Value::Str(w.kind.clone())),
                            ("keys", uv(w.keys)),
                        ])
                    })
                    .collect();
                let templates = section
                    .into_iter()
                    .flat_map(|s| &s.templates)
                    .map(|t| obj(vec![("name", Value::Str(t.name.clone())), ("keys", uv(t.keys))]))
                    .collect();
                let mut fields = vec![
                    ("observer", digest(observer)),
                    ("main", bytes(main)),
                    ("keys", uv(section.map_or(0, |s| s.keys))),
                    ("waived", Value::Array(waived)),
                    ("templates", Value::Array(templates)),
                    ("templates_more", uv(section.map_or(0, |s| s.templates_more))),
                ];
                if let Some(s) = section
                    && !s.nominations.is_empty()
                {
                    let directives = s
                        .nominations
                        .iter()
                        .flat_map(|pair| {
                            pair.sites.iter().map(|site| {
                                obj(vec![
                                    ("removed", digest(&pair.removed)),
                                    ("added", digest(&pair.added)),
                                    ("file", bytes(&site.file)),
                                    ("line", uv(site.line)),
                                    ("column", uv(site.column)),
                                    ("witnesses", uv(0)),
                                ])
                            })
                        })
                        .collect();
                    fields.push(("nominations", Value::Array(directives)));
                }
                if sites > 0 {
                    fields.push(("pattern_sites", uv(sites)));
                }
                if waiver.is_some_and(|w| w.fresh_name) {
                    fields.push(("decided_by", Value::Str("fresh_name".to_owned())));
                }
                obj(fields)
            })
            .collect();
        ("verified_by_outcome", Value::Array(list))
    }

    fn outcome_identity<'a>(
        &'a self,
        pos: u64,
        waiver: Option<&'a ByOutcomeAt>,
    ) -> (&'a Digest, &'a [u8]) {
        if let Some(w) = waiver {
            (&w.observer, &w.main)
        } else {
            let (observer, main) = &self.patterns.participants[&pos];
            (observer, main)
        }
    }

    /// The observer's outcome evidence and waived sites, in plan order.
    fn by_outcome_text(&self, out: &mut String, outcome: &OutcomeObservers<'_>) {
        for (&pos, &(waiver, sites)) in outcome.iter().take(TEXT_MAX) {
            let (_, main) = self.outcome_identity(pos, waiver);
            let section = waiver.map(|w| &w.section);
            let _ = writeln!(
                out,
                "verified_by_outcome {} keys {}",
                path(main),
                section.map_or(0, |s| s.keys)
            );
            if sites > 0 {
                let _ = writeln!(out, "  waived pattern_unwitnessed {sites}");
            }
            if waiver.is_some_and(|w| w.fresh_name) {
                out.push_str("  decided by records: fresh_name\n");
            }
            if let Some(s) = section {
                for w in &s.waived {
                    let _ =
                        writeln!(out, "  waived {} {} {}", text(&w.cause), text(&w.kind), w.keys);
                }
                for t in &s.templates {
                    let _ = writeln!(out, "  template {} {}", t.keys, text(&t.name));
                }
                if s.templates_more > 0 {
                    let _ = writeln!(out, "  template: {} more", s.templates_more);
                }
            }
        }
        if outcome.len() > TEXT_MAX {
            let _ = writeln!(out, "verified_by_outcome: {} more", outcome.len() - TEXT_MAX);
        }
        // The template summary is capped. Every accepted directive is
        // listed, even when the observer is beyond that cap.
        for (waiver, _) in outcome.values() {
            if let Some(w) = waiver {
                for pair in &w.section.nominations {
                    for site in &pair.sites {
                        let _ = writeln!(
                            out,
                            "nomination {} {}:{}:{} witnesses 0",
                            path(&w.main),
                            path(&site.file),
                            site.line,
                            site.column
                        );
                    }
                }
            }
        }
    }

    fn not_verified_json(&self) -> Vec<Value> {
        self.not_verified
            .iter()
            .map(|(pos, n)| {
                let mut fields = vec![
                    ("observer", digest(&n.observer)),
                    ("main", bytes(&n.main)),
                    ("state", Value::Str(n.state.name().to_owned())),
                    ("message", Value::Str(n.message.clone())),
                    ("findings", uv(n.findings)),
                    ("indeterminate", uv(n.indeterminate)),
                    ("listed", uv(n.listed)),
                ];
                if n.nominations > 0 {
                    fields.push(("nominations", uv(n.nominations)));
                }
                if n.nominations_clear > 0 {
                    fields.push(("nominations_clear", uv(n.nominations_clear)));
                }
                // §7.4 `string_qualified_name` (WP-285).
                if let Some(&sites) = self.string_qualified.get(pos) {
                    fields.push(("string_qualified_name", uv(sites)));
                }
                if !n.not_waived.is_empty() {
                    fields.push((
                        "not_waived",
                        Value::Array(n.not_waived.iter().map(not_waived_json).collect()),
                    ));
                }
                if !n.classes.is_empty() {
                    let classes = n.classes.iter().map(|c| {
                        obj(vec![("class", Value::Str(c.class.clone())), ("keys", uv(c.keys))])
                    });
                    fields.push(("classes", Value::Array(classes.collect())));
                }
                if let Some(read) = n.overlay_read {
                    fields.push(("overlay_read", Value::Bool(read)));
                }
                if let Some((state, message)) = &n.independent {
                    fields.push((
                        "independent",
                        obj(vec![
                            ("state", Value::Str(state.name().to_owned())),
                            ("message", Value::Str(message.clone())),
                        ]),
                    ));
                }
                obj(fields)
            })
            .collect()
    }

    /// Under `--strict-names`, each noted key is a finding group of kind
    /// `names_changed`, after every other kind; without it, none.
    fn strict_names_groups(&self) -> Vec<Value> {
        if !self.strict.names {
            return Vec::new();
        }
        self.sorted_names()
            .into_iter()
            .map(|(k, g)| {
                obj(vec![
                    ("kind", Value::Str(NAMES_CHANGED.to_owned())),
                    ("key", digest(k)),
                    ("name", Value::Str(g.name.clone())),
                    ("observers", uv(g.observers)),
                    ("first", bytes(&g.first)),
                    ("file", bytes(&g.file)),
                    ("pre", Value::Null),
                    ("post", Value::Null),
                    ("where", Value::Null),
                ])
            })
            .collect()
    }

    /// §7.1 `names_changed` (WP-112): the count of keys and the first
    /// [`TEXT_MAX`] in the report's order.
    fn names_json(&self) -> Value {
        let listed = self
            .sorted_names()
            .into_iter()
            .take(TEXT_MAX)
            .map(|(k, g)| {
                obj(vec![
                    ("key", digest(k)),
                    ("name", Value::Str(g.name.clone())),
                    ("file", bytes(&g.file)),
                    ("observers", uv(g.observers)),
                    ("first", bytes(&g.first)),
                ])
            })
            .collect();
        obj(vec![("total", uv(self.names.len() as u64)), ("listed", Value::Array(listed))])
    }

    /// Under `--strict-strings`, each noted string-change key is a finding
    /// group of kind `strings_changed`, ranked with `names_changed` after
    /// every other kind; without it, none.
    fn strict_strings_groups(&self) -> Vec<Value> {
        if !self.strict.strings {
            return Vec::new();
        }
        self.sorted_strings()
            .into_iter()
            .map(|(k, g)| {
                obj(vec![
                    ("kind", Value::Str(STRINGS_CHANGED.to_owned())),
                    ("key", digest(k)),
                    ("name", Value::Str(g.name.clone())),
                    ("observers", uv(g.observers)),
                    ("first", bytes(&g.first)),
                    ("file", bytes(&g.file)),
                    ("pre", Value::Null),
                    ("post", Value::Null),
                    ("where", Value::Null),
                ])
            })
            .collect()
    }

    /// §7.1 `strings` (`m4-trusted-base-gaps.md` §4.3, WP-188): count of keys
    /// (`changed`), total markers (`markers`), and the first [`TEXT_MAX`]
    /// entries in the report's order.
    fn strings_json(&self) -> Value {
        let listed = self
            .sorted_strings()
            .into_iter()
            .take(TEXT_MAX)
            .map(|(k, g)| {
                obj(vec![
                    ("key", digest(k)),
                    ("name", Value::Str(g.name.clone())),
                    ("file", bytes(&g.file)),
                    ("count", uv(g.count)),
                    ("observers", uv(g.observers)),
                    ("first", bytes(&g.first)),
                ])
            })
            .collect();
        let mut report = vec![
            ("changed", uv(self.strings.len() as u64)),
            ("markers", uv(self.string_markers())),
            ("listed", Value::Array(listed)),
        ];
        if !self.deferred_strings.is_empty() {
            let commands = self
                .deferred_strings
                .iter()
                .map(|(&index, row)| {
                    obj(vec![
                        ("index", uv(index)),
                        ("main", bytes(&row.main)),
                        ("count", uv(row.count)),
                        ("unwitnessed", uv(row.unwitnessed)),
                    ])
                })
                .collect();
            report.push(("deferred", Value::Array(commands)));
        }
        obj(report)
    }

    /// §9.4 `agreement`.
    fn agreement_json(&self) -> Value {
        let stale = self.stale.values().map(stale_json).collect();
        let mut members = vec![
            ("rules", uv(self.rules as u64)),
            ("stale", Value::Array(stale)),
            ("unused", Value::Array(self.unused().into_iter().map(uv).collect())),
        ];
        if !self.kept.is_empty() {
            let kept = self
                .kept
                .iter()
                .zip(&self.kept_seen)
                .map(|(k, n)| {
                    obj(vec![
                        ("key", digest(k)),
                        ("name", n.name.clone().map_or(Value::Null, Value::Str)),
                        ("held", uv(n.held)),
                        ("via", uv(n.via)),
                        ("unfit", uv(n.unfit)),
                    ])
                })
                .collect();
            members.push(("kept", Value::Array(kept)));
        }
        if !self.surplus.is_empty() {
            let surplus = self
                .surplus
                .iter()
                .map(|(&rule, &(references, observers))| {
                    obj(vec![
                        ("rule", uv(rule)),
                        ("references", uv(references)),
                        ("observers", uv(observers)),
                    ])
                })
                .collect();
            members.push(("surplus", Value::Array(surplus)));
        }
        if self.ownership_pending().next().is_some() {
            let pending = self
                .ownership_pending()
                .map(|p| {
                    obj(vec![
                        ("observer", digest(&p.observer)),
                        ("main", bytes(&p.main)),
                        (
                            "causes",
                            Value::Array(
                                p.pending.causes.iter().map(|c| Value::Str(c.clone())).collect(),
                            ),
                        ),
                        ("file", bytes(&p.pending.file)),
                        ("line", uv(p.pending.line)),
                        ("column", uv(p.pending.column)),
                    ])
                })
                .collect();
            members.push(("ownership_pending", Value::Array(pending)));
        }
        if !self.cmdline_skipped.is_empty() {
            // SF-F2: write every site to JSON; only the text output is capped
            // at TEXT_MAX (`see the report`).
            let listed = self
                .cmdline_skipped
                .iter()
                .map(|((file, line, col), site)| {
                    obj(vec![
                        ("file", bytes(file)),
                        ("line", uv(*line)),
                        ("column", uv(*col)),
                        (
                            "macros",
                            Value::Array(
                                site.macros.iter().map(|m| Value::Str(m.clone())).collect(),
                            ),
                        ),
                        ("groups", uv(site.groups)),
                        ("observers", uv(site.observers)),
                        ("first", bytes(&site.first)),
                    ])
                })
                .collect();
            let by_macro: Vec<Value> = self
                .cmdline_skipped_by_macro()
                .into_iter()
                .map(|(m, groups)| obj(vec![("macro", Value::Str(m)), ("groups", uv(groups))]))
                .collect();
            members.push((
                "cmdline_skipped",
                obj(vec![
                    ("groups", uv(self.cmdline_skipped_groups)),
                    ("sites", uv(self.cmdline_skipped.len() as u64)),
                    ("by_macro", Value::Array(by_macro)),
                    ("listed", Value::Array(listed)),
                ]),
            ));
        }
        members.extend(self.skipped_includes.to_json().map(|v| ("skipped_includes", v)));
        if !self.read_only_cuts.is_empty() {
            members.push(("read_only_cuts", self.read_only_cuts_json()));
        }
        members.extend(self.token_cover_json().map(|v| ("token_cover", v)));
        obj(members)
    }

    /// `agreement.token_cover` (`spec/verify.md` §9.4, WP-294): per declared
    /// token some observer compared mapped, the observers that read it,
    /// vouched it and had it covered, and the main files of those in which
    /// it is not instantiated; `None` when there is none.
    fn token_cover_json(&self) -> Option<Value> {
        let mains: Vec<&[u8]> = self.token_homes.values().map(|(m, _, _)| m.as_slice()).collect();
        let listed: Vec<Value> = self
            .token_cover()
            .iter()
            .map(|c| {
                let not: Vec<Value> = c.not_instantiated.iter().map(|&i| bytes(mains[i])).collect();
                obj(vec![
                    ("token", uv(c.token)),
                    ("read", uv(c.read)),
                    ("vouched", uv(c.vouched)),
                    ("covered", uv(c.covered)),
                    ("not_instantiated", Value::Array(not)),
                ])
            })
            .collect();
        (!listed.is_empty()).then_some(Value::Array(listed))
    }

    /// The cover check over the run's `token_homes` (`crate::tokens`), in
    /// plan order: `not_instantiated` indexes the observers that have the
    /// section, in plan order.
    pub fn token_cover(&self) -> Vec<crate::tokens::TokenCover> {
        let observed: Vec<crate::tokens::Observed<'_>> = self
            .token_homes
            .values()
            .map(|(_, verified, t)| crate::tokens::Observed { verified: *verified, tokens: t })
            .collect();
        crate::tokens::cover(&observed)
    }

    /// The declared tokens not instantiated in the run (residue
    /// `not_instantiated`, `spec/edits.md` §8.4), each with the main files
    /// of the observers in which it is not, ascending by token.
    pub fn not_instantiated_tokens(&self) -> Vec<(u64, Vec<&[u8]>)> {
        let mains: Vec<&[u8]> = self.token_homes.values().map(|(m, _, _)| m.as_slice()).collect();
        self.token_cover()
            .into_iter()
            .filter(|c| !c.not_instantiated.is_empty())
            .map(|c| (c.token, c.not_instantiated.iter().map(|&i| mains[i]).collect()))
            .collect()
    }

    /// JSON object for section 64 (`read_only_cuts`, `spec/verify.md` §9.4):
    /// `cuts` array (one object per cutter) and `cuts_more` count.
    fn read_only_cuts_json(&self) -> Value {
        let stale: BTreeSet<u64> = self.stale.keys().map(|&(_, p)| p).collect();
        let cuts = self
            .read_only_cuts
            .iter()
            .map(|(file, c)| {
                let affected: Vec<(&u64, &Vec<u8>)> = c
                    .observers
                    .iter()
                    .filter(|(p, _)| self.read_only_cuts_mismatch.contains(p) || stale.contains(p))
                    .collect();
                let first = affected
                    .first()
                    .copied()
                    .or_else(|| c.observers.iter().next())
                    .map_or(&[][..], |(_, m)| m.as_slice());
                obj(vec![
                    ("file", bytes(file)),
                    ("entered", Value::Array(c.all.entered.iter().map(|f| bytes(f)).collect())),
                    ("entered_more", uv(c.all.entered_more)),
                    ("tainted", Value::Array(c.all.tainted.iter().map(|f| bytes(f)).collect())),
                    ("tainted_more", uv(c.all.tainted_more)),
                    ("observers", uv(c.observers.len() as u64)),
                    ("affected_observers", uv(affected.len() as u64)),
                    ("first", bytes(first)),
                ])
            })
            .collect();
        let cuts_more = self.read_only_cuts_more.values().copied().max().unwrap_or(0);
        obj(vec![("cuts", Value::Array(cuts)), ("cuts_more", uv(cuts_more))])
    }

    /// WP-118 R7.3 `rebuilt`: every entry in its order with the observers
    /// that relied on it; the `declares` rows by `(file, rule)`, each count
    /// the greatest over observers; the hints by file, each with the
    /// observers that hinted it and the first of them by plan position.
    fn rebuilt_json(&self) -> Value {
        let f = &self.rebuilt;
        let entries = f
            .entries
            .iter()
            .zip(&f.relied)
            .map(|(e, &n)| obj(vec![("path", bytes(e)), ("observers", uv(n))]))
            .collect();
        let declares = f
            .declares
            .iter()
            .map(|((file, rule), d)| {
                obj(vec![
                    ("file", bytes(file)),
                    ("rule", uv(*rule)),
                    ("observers", uv(d.observers)),
                    ("mapped", uv(d.mapped)),
                    ("left", uv(d.left)),
                    ("left_kept", uv(d.left_kept)),
                ])
            })
            .collect();
        let hints = f
            .hints
            .iter()
            .map(|(file, at)| {
                let (first, main) =
                    at.iter().next().map_or((None, &[][..]), |(p, m)| (Some(*p), &m[..]));
                let directory =
                    first.and_then(|p| f.directories.get(&p)).map_or(&[][..], |d| &d[..]);
                obj(vec![
                    ("file", bytes(file)),
                    ("directory", bytes(directory)),
                    ("observers", uv(at.len() as u64)),
                    ("first", bytes(main)),
                ])
            })
            .collect();
        obj(vec![
            ("entries", Value::Array(entries)),
            ("declares", Value::Array(declares)),
            ("hints", Value::Array(hints)),
        ])
    }

    /// The lines of WP-118 R7.3 and R1.3: per entry `rebuilt … relied on`
    /// or `unused rebuilt`; per `declares` row with `left > 0` a `rebuilt
    /// file` line, at most [`REBUILT_FILE_MAX`]; per hinted file a `hint:`
    /// line over the observers that are `mismatch` or stale for a rule,
    /// and only those, at most [`HINT_MAX`].
    ///
    /// The transform commands print the same lines ([`Report::rebuilt_lines`]).
    fn rebuilt_text(&self, out: &mut String) {
        if !self.has_rebuilt() {
            return;
        }
        let f = &self.rebuilt;
        for (e, &n) in f.entries.iter().zip(&f.relied) {
            if n > 0 {
                let _ = writeln!(out, "rebuilt {} relied on by {n} observer(s)", path(e));
            } else {
                let _ = writeln!(out, "unused rebuilt {}", path(e));
            }
        }
        let left: Vec<_> = f.declares.iter().filter(|(_, d)| d.left > 0).collect();
        for ((file, rule), d) in left.iter().take(REBUILT_FILE_MAX) {
            let what = if d.left == 1 { "entity" } else { "entities" };
            let _ = writeln!(
                out,
                "rebuilt file {} still declares {} {what} under the name rule {rule} says was left (not regenerated)",
                path(file),
                d.left
            );
        }
        if left.len() > REBUILT_FILE_MAX {
            let _ = writeln!(
                out,
                "rebuilt file: {} more (see the report)",
                left.len() - REBUILT_FILE_MAX
            );
        }
        let stale: BTreeSet<u64> = self.stale.keys().map(|&(_, p)| p).collect();
        let shown: Shown<'_> = f
            .hints
            .iter()
            .map(|(file, at)| {
                let bad = at
                    .iter()
                    .filter(|(p, _)| f.mismatch.contains(p) || stale.contains(p))
                    .collect::<Vec<_>>();
                (file, bad)
            })
            .filter(|(_, bad)| !bad.is_empty())
            .collect();
        for (file, bad) in shown.iter().take(HINT_MAX) {
            let (p, main) = bad[0];
            let directory = f.directories.get(p).map_or(&[][..], |d| &d[..]);
            let _ = writeln!(
                out,
                "hint: {} is read-only, is under the build directory {}, and makes code of the run read-only in {} observer(s) (first {}); if the build writes it again from source, pass --rebuilt {} (only if no binary outside this run was compiled against it)",
                path(file),
                path(directory),
                bad.len(),
                path(main),
                path(file)
            );
        }
        if shown.len() > HINT_MAX {
            let _ = writeln!(out, "hint: {} more (see the report)", shown.len() - HINT_MAX);
        }
    }

    /// The lines of WP-118 R7.3 and R1.3 alone (empty when the report has
    /// no `"rebuilt"` member), for the transform commands' output
    /// (`spec/edits.md` §10.5, after the `agreement:` line).
    pub fn rebuilt_lines(&self) -> String {
        let mut out = String::new();
        self.rebuilt_text(&mut out);
        out
    }

    /// The failed obligations of §10.5, in the obligations' order:
    /// `(index, why, observers, first's main file, found, name)`.
    fn failed_spellings(&self) -> Vec<FailedAt<'_>> {
        self.spellings()
            .iter()
            .enumerate()
            .filter_map(|(i, o)| match o {
                Outcome::Passed { .. } => None,
                Outcome::Unseen => Some(FailedAt {
                    index: i,
                    why: "unseen",
                    observers: 0,
                    first: None,
                    found: None,
                    name: "",
                }),
                Outcome::DenotesOther { observers, first, found, name } => Some(FailedAt {
                    index: i,
                    why: "denotes_other",
                    observers: *observers,
                    first: Some(self.first_at(*first).map_or_else(
                        || unreachable!("the report records the first observer of every failure"),
                        |(_, m)| m.as_slice(),
                    )),
                    found: *found,
                    name,
                }),
            })
            .collect()
    }

    /// §10.5 `spellings`.
    fn spellings_json(&self) -> Value {
        let Some(o) = &self.overlay else { unreachable!("spellings without an overlay") };
        let outcomes = self.spellings();
        let passed = outcomes.iter().filter(|o| o.passed()).count() as u64;
        let failed = self
            .failed_spellings()
            .into_iter()
            .map(|f| {
                let Some(ob) = o.overlay.obligation(f.index) else {
                    unreachable!("the fold has one outcome per obligation of the overlay")
                };
                // A spelling's range, or a head obligation's end and the
                // member's spelling (WP-385).
                let place = match ob {
                    ObligationAt::Spelled(s) => vec![("lo", uv(s.lo)), ("hi", uv(s.hi))],
                    ObligationAt::Head(h, m) => {
                        vec![("hi", uv(h.hi)), ("ident", bytes(&m.ident))]
                    }
                };
                let mut fields = vec![("file", bytes(o.fold.path_of(f.index)))];
                fields.extend(place);
                fields.extend([
                    ("key", digest(&ob.key())),
                    ("why", Value::Str(f.why.to_owned())),
                    ("observers", uv(f.observers)),
                    ("first", f.first.map_or(Value::Null, bytes)),
                    ("found", opt_digest(f.found.as_ref())),
                    ("name", Value::Str(f.name.to_owned())),
                ]);
                obj(fields)
            })
            .collect();
        let mut fields = vec![
            ("obligations", uv(outcomes.len() as u64)),
            ("passed", uv(passed)),
            ("failed", Value::Array(failed)),
        ];
        if !o.base_readers.is_empty() {
            let row = |r: &BaseReader| {
                obj(vec![
                    ("observer", digest(&r.observer)),
                    ("main", bytes(&r.main)),
                    ("obligations", uv(r.obligations)),
                ])
            };
            let rows = o.base_readers.values().map(row).collect();
            fields.push(("base_readers", Value::Array(rows)));
        }
        obj(fields)
    }

    /// §7.1 from `plan` to `exemption`: the caller adds `wall`, `peak_rss`,
    /// `run`, `report` and prints `verdict_line()` last.
    ///
    /// Every path and every string from a shard is written as `escape`
    /// gives it, so none can write a line or a control sequence; a key is
    /// its first 16 hexadecimal digits (`-` for a finding without one); a
    /// line's last word is left out when it is empty, so no line ends in a
    /// blank.
    pub fn to_text(&self) -> String {
        let h = &self.header;
        let mut out = String::new();
        let _ = writeln!(out, "plan {}", h.plan);
        let _ = writeln!(
            out,
            "closed_world {} effective {}, strict_patterns {}",
            self.pattern_premise.declared,
            self.closed_world_complete(),
            self.pattern_premise.strict
        );
        let _ = writeln!(out, "round {}", h.round);
        let _ = writeln!(out, "declared {} rules {}", h.declared, h.rules);
        if let Some(o) = &self.overlay {
            let _ = writeln!(out, "image overlay {}", o.id);
        } else if h.image.is_empty() {
            out.push_str("image identity\n");
        }
        for (s, p) in &h.image {
            let _ = writeln!(out, "image {} => {}", path(s), path(p));
        }
        let _ = writeln!(out, "selected {} of {}", self.selected, h.plan_observers);
        for s in State::ALL {
            let _ = writeln!(out, "observer {} {}", s.name(), self.states[s.index()]);
        }
        let _ = writeln!(out, "mismatch indeterminate_only {}", self.indeterminate_only);
        let outcome = self.outcome_observers();
        let _ = writeln!(out, "mismatch verified_by_outcome {}", outcome.len());
        self.decided_by_records_text(&mut out);
        if self.pattern_premise.declared || !self.entities_by_outcome.is_empty() {
            let _ = writeln!(out, "outcome_verdict {}", self.outcome_verdict());
        }
        let groups = self.sorted_groups();
        let strict_names = if self.strict.names { self.sorted_names() } else { Vec::new() };
        let strict_strings = if self.strict.strings { self.sorted_strings() } else { Vec::new() };
        for g in groups.iter().take(TEXT_MAX) {
            let f = &g.shown;
            let key = f.key.map_or_else(|| "-".to_owned(), |k| short(&k));
            line(
                &mut out,
                &format!("finding {} {key} observers {}", kind_name(f.kind), g.observers),
                &[&text(&f.name)],
            );
            let _ = writeln!(out, "  first {}", path(&g.first));
            group_detail_text(g, &mut out);
            if let Some(sentence) = says(f) {
                let _ = writeln!(out, "  says {}", text(&sentence));
            }
            if let Some(w) = &f.location {
                site_line(&mut out, "  pre  ", &w.pre);
                site_line(&mut out, "  post ", &w.post);
            }
        }
        let mut shown = groups.len().min(TEXT_MAX);
        for (k, g) in strict_names.iter().take(TEXT_MAX.saturating_sub(shown)) {
            line(
                &mut out,
                &format!("finding {NAMES_CHANGED} {} observers {}", short(k), g.observers),
                &[&text(&g.name)],
            );
            let _ = writeln!(out, "  first {}", path(&g.first));
            shown += 1;
        }
        for (k, g) in strict_strings.iter().take(TEXT_MAX.saturating_sub(shown)) {
            line(
                &mut out,
                &format!("finding {STRINGS_CHANGED} {} observers {}", short(k), g.observers),
                &[&text(&g.name)],
            );
            let _ = writeln!(out, "  first {}", path(&g.first));
        }
        let _ = writeln!(
            out,
            "findings {} total, {} listed, {} group(s)",
            self.total,
            self.listed,
            groups.len() + strict_names.len() + strict_strings.len()
        );
        self.causes_text(&mut out);
        self.blame_text(&mut out);
        self.exemptions_text(&mut out);
        self.by_outcome_text(&mut out, &outcome);
        self.names_text(&mut out);
        self.strings_text(&mut out);
        self.agreement_text(&mut out);
        self.ownership_text(&mut out);
        self.rebuilt_text(&mut out);
        self.read_only_cuts_text(&mut out);
        self.one_sided_derived_text(&mut out);
        self.fresh_name_text(&mut out);
        self.spellings_text(&mut out);
        self.patterns_text(&mut out);
        if self.unmarked_invalid_decls > 0 {
            let _ = writeln!(
                out,
                "defect: unmarked invalid declarations: {} in {} observer(s)",
                self.unmarked_invalid_decls, self.unmarked_invalid_observers
            );
        }
        out
    }

    /// The lines of §7.1 `patterns`, when any pattern difference was accepted:
    /// summary counts, per-key `pattern_accepted` notes (WP-189 SF4, at most
    /// [`TEXT_MAX`], then how many more), and any unwitnessed site lines.
    fn patterns_text(&self, out: &mut String) {
        if self.patterns.pairs == 0 {
            return;
        }
        let p = self.patterns();
        let _ = writeln!(
            out,
            "pattern differences accepted {} in {} observers, sites {}, unwitnessed {}",
            p.accepted,
            p.observers,
            p.sites,
            p.unwitnessed.len()
        );
        for n in p.notes.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "note: pattern_accepted: {} @ {} ({} observer(s), {} site(s))",
                text(&n.name),
                path(&n.file),
                n.observers,
                n.sites
            );
        }
        if p.notes.len() > TEXT_MAX {
            let _ = writeln!(
                out,
                "note: pattern_accepted: {} more (see the report)",
                p.notes.len() - TEXT_MAX
            );
        }
        for u in p.unwitnessed.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "  unwitnessed pattern: {} #{} @ {}",
                text(&u.name),
                u.index,
                path(&u.file)
            );
        }
        if p.unwitnessed.len() > TEXT_MAX {
            let _ = writeln!(
                out,
                "  unwitnessed pattern: {} more (see the report)",
                p.unwitnessed.len() - TEXT_MAX
            );
        }
    }

    /// The `exemption` lines of [`Report::to_text`].
    fn exemptions_text(&self, out: &mut String) {
        for e in self.exemptions() {
            if e.list == "changed" {
                let scope = self.scope.name();
                let _ = writeln!(out, "declared {scope} {}", short(&e.key));
            }
            match e.file {
                None => {
                    let _ = writeln!(
                        out,
                        "exemption {} {} observers {}",
                        e.list,
                        short(&e.key),
                        e.observers
                    );
                }
                Some(f) => {
                    let _ = writeln!(
                        out,
                        "exemption {} {} observers {} {}",
                        e.list,
                        short(&e.key),
                        e.observers,
                        path(f)
                    );
                }
            }
        }
    }

    /// The lines of §7.1 `names_changed`, when the run has a note: one per
    /// key, at most [`TEXT_MAX`], then how many more.
    fn names_text(&self, out: &mut String) {
        let names = self.sorted_names();
        for (_, g) in names.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "note: name-derived string changed: {} @ {}",
                text(&g.name),
                path(&g.file)
            );
        }
        if names.len() > TEXT_MAX {
            let _ = writeln!(out, "note: {} more (see the report)", names.len() - TEXT_MAX);
        }
    }

    /// The `strings_changed` lines of a transform's output (`spec/edits.md`
    /// §10.5, WP-285): [`Report::strings_text`]'s lines, every changed
    /// string literal's key with its file, name and count; empty when the
    /// run changed none.
    ///
    /// Then, without a namespace rule, one line when some observer kept a
    /// string site strict because a mark is a qualified name (§7.4
    /// `string_qualified_name`): how many sites, in how many observers.
    pub fn strings_lines(&self) -> String {
        let mut out = String::new();
        self.strings_text(&mut out);
        if !self.string_qualified.is_empty() {
            let sites = self.string_qualified.values().fold(0u64, |a, &n| a.saturating_add(n));
            let _ = writeln!(
                out,
                "note: stringised qualified name refused: sites {sites}, observers {}",
                self.string_qualified.len()
            );
        }
        out
    }

    /// The lines of §7.1 `strings_changed` (`m4-trusted-base-gaps.md` §4.3,
    /// WP-188), when the run has a string note: one per key, at most
    /// [`TEXT_MAX`], then how many more.
    fn strings_text(&self, out: &mut String) {
        for (index, row) in &self.deferred_strings {
            let _ = writeln!(
                out,
                "note: observer deferred to instantiations {} (command {index}, {})",
                path(&row.main),
                row.count
            );
            if row.unwitnessed > 0 {
                let _ = writeln!(
                    out,
                    "note: accepted with no instantiation observed {} (command {index}, {})",
                    path(&row.main),
                    row.unwitnessed
                );
            }
        }
        let strings = self.sorted_strings();
        for (_, g) in strings.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "note: stringised argument changed {} {} ({})",
                path(&g.file),
                text(&g.name),
                g.count,
            );
        }
        if strings.len() > TEXT_MAX {
            let _ = writeln!(
                out,
                "note: stringised argument changed: {} more",
                strings.len() - TEXT_MAX
            );
        }
    }

    /// The lines of §9.4, when the run has rules.
    fn agreement_text(&self, out: &mut String) {
        if self.has_rules() {
            let unused = self.unused();
            let _ = writeln!(
                out,
                "agreement rules {} stale {} unused {}",
                self.rules,
                self.stale_count,
                unused.len()
            );
            for s in self.stale.values().take(TEXT_MAX) {
                let _ = writeln!(
                    out,
                    "stale rule {} direct {} kept_via {} {}",
                    s.stale.rule,
                    s.stale.direct,
                    s.stale.kept_via,
                    path(&s.main)
                );
                // The entities the counts stand for (WP-220 fix round 2):
                // `left` (`direct`; `-` for a key with a cause) and `moved`
                // (`kept_via`), at most `ENTITIES_TEXT_MAX` of each.
                for (how, word) in [(How::Direct, "left"), (How::KeptVia, "moved")] {
                    let of: Vec<_> = s.entities.iter().filter(|n| n.how == how).collect();
                    for n in of.iter().take(ENTITIES_TEXT_MAX) {
                        let key = if n.keyed { short(&n.key) } else { "-".to_owned() };
                        let _ = writeln!(out, "  {word} {key} {}", n.name);
                    }
                    if of.len() > ENTITIES_TEXT_MAX {
                        let _ = writeln!(out, "  {word}: {} more", of.len() - ENTITIES_TEXT_MAX);
                    }
                }
                if s.entities_more > 0 {
                    let _ = writeln!(out, "  not listed: {} (see the report)", s.entities_more);
                }
            }
            if self.stale_count > TEXT_MAX {
                let _ =
                    writeln!(out, "stale: {} more (see the report)", self.stale_count - TEXT_MAX);
            }
            for r in unused {
                let _ = writeln!(out, "unused rule {r}");
            }
            for (k, n) in self.kept.iter().zip(&self.kept_seen) {
                if n.held > 0 && n.via == 0 && n.unfit == 0 {
                    continue;
                }
                let _ = write!(
                    out,
                    "kept {} held {} via {} unfit {}",
                    short(k),
                    n.held,
                    n.via,
                    n.unfit
                );
                match &n.name {
                    Some(name) => {
                        let _ = writeln!(out, " {name}");
                    }
                    None => out.push('\n'),
                }
            }
            self.ownership_pending_text(out);
            self.cmdline_skipped_text(out);
            self.token_cover_text(out);
            for (&rule, &(references, observers)) in &self.surplus {
                let _ = writeln!(
                    out,
                    "surplus rule {rule} references {references} observers {observers}"
                );
            }
            let unverifiable = self
                .not_verified
                .values()
                .filter(|n| {
                    n.independent.as_ref().map_or(n.state, |(state, _)| *state)
                        == State::Unverifiable
                })
                .count();
            if unverifiable > 0 {
                let _ = writeln!(
                    out,
                    "agreement read {} of {} observers: rule use of {unverifiable} unverifiable not read",
                    self.rule_use_folded, self.selected
                );
            }
        }
    }

    /// The cover check's lines (`spec/verify.md` §9.4, WP-294): with a
    /// declared token compared mapped, one line of counts, then one line per
    /// token not instantiated and observer, at most [`TEXT_MAX`].
    pub fn token_cover_text(&self, out: &mut String) {
        let all = self.token_cover();
        if all.is_empty() {
            return;
        }
        let not = self.not_instantiated_tokens();
        let why = if not.is_empty() {
            ""
        } else {
            " (no observer instantiates them and no verified observer vouches the same copy: \
             residue not_instantiated)"
        };
        let _ = writeln!(
            out,
            "dependent tokens: compared mapped {}, not instantiated {}{why}",
            all.len(),
            not.len(),
        );
        let lines: Vec<(u64, &[u8])> =
            not.iter().flat_map(|(t, mains)| mains.iter().map(move |m| (*t, *m))).collect();
        for (t, main) in lines.iter().take(TEXT_MAX) {
            let _ = writeln!(out, "token not instantiated: #{t} in {}", path(main));
        }
        if lines.len() > TEXT_MAX {
            let more = lines.len() - TEXT_MAX;
            let _ = writeln!(out, "token not instantiated: {more} more (see the report)");
        }
    }

    /// The `ownership pending` lines of §9.4 (WP-180 fix round 4): one per
    /// observer whose shard has section 44, at most [`TEXT_MAX`], then
    /// `ownership pending: <n> more (see the report)`, when the section
    /// bars the run ([`Report::ownership_pending`]); else the `limit
    /// open_configuration` lines of the same observers (§9.4, WP-290),
    /// capped the same way. Also printed by `rename` and `check` among
    /// their detail lines.
    pub fn ownership_pending_text(&self, out: &mut String) {
        let pending: Vec<&PendingAt> = self.ownership_pending().collect();
        for p in pending.iter().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "ownership pending {} at {} (no rule matched a key of {}; a dependency's own \
                 build may enter the group)",
                p.pending.causes.join(", "),
                opener_at(&p.pending),
                path(&p.main)
            );
        }
        if pending.len() > TEXT_MAX {
            let more = pending.len() - TEXT_MAX;
            let _ = writeln!(out, "ownership pending: {more} more (see the report)");
        }
        let limits: Vec<&PendingAt> = self.open_configurations().map(|(_, p)| p).collect();
        for p in limits.iter().take(TEXT_MAX) {
            let _ = writeln!(out, "{}", open_configuration_line(&p.pending, &p.main));
        }
        if limits.len() > TEXT_MAX {
            let more = limits.len() - TEXT_MAX;
            let _ = writeln!(out, "limit open_configuration: {more} more (see the report)");
        }
    }

    /// The `limits` member of the JSON report (§9.4, WP-290): one
    /// `open_configuration` entry per observer whose section 44 does not
    /// bar the run, in plan order. Empty when there is none.
    fn limits_json(&self) -> Vec<Value> {
        self.limits().iter().map(acceptance::Limit::to_json).collect()
    }

    /// Folds one `ok` shard's limit (iii) counts: its section 47
    /// ([`Report::fold_cmdline_skipped`]), the files it read (for the
    /// skipped includes' unread ones, WP-242), and its
    /// `verify.ownership.cmdline_once_guard_skips` counter (WP-247 fix
    /// round 1; summed, informational).
    fn fold_limit_iii(&mut self, index: u64, main: &[u8], s: &Shard) {
        if let Some(cs) = &s.cmdline_skipped {
            self.fold_cmdline_skipped(index, main, cs);
        }
        if self.has_rules() {
            for input in s.inputs.iter().flatten() {
                let post = self
                    .header
                    .image
                    .iter()
                    .find(|(_, post)| slip_model::transform::covers(post, &input.path));
                self.skipped_includes.add_read(match post {
                    Some((subject, post)) => {
                        [&subject[..], &input.path[post.len()..]].concat().into()
                    }
                    None => input.path[..].into(),
                });
            }
        }
        if let Some(n) = counter(s, CMDLINE_ONCE_GUARD_COUNTER).filter(|&n| n > 0) {
            self.cmdline_once_guard_skips = self.cmdline_once_guard_skips.saturating_add(n);
            self.ownership_counters
                .insert(CMDLINE_ONCE_GUARD_COUNTER.to_owned(), self.cmdline_once_guard_skips);
        }
    }

    /// Folds one observer's section 47 (`cmdline_skipped`, §2.1 limit (iii);
    /// WP-180 limit (iii) option (c)) into the report, order-independently.
    fn fold_cmdline_skipped(
        &mut self,
        index: u64,
        main: &[u8],
        entries: &[slip_model::ownership::CmdlineSkipped],
    ) {
        use std::collections::btree_map::Entry;
        for x in entries {
            self.cmdline_skipped_groups = self.cmdline_skipped_groups.saturating_add(x.count);
            for m in &x.macros {
                let c = self.cmdline_skipped_by_macro.entry(m.clone()).or_insert(0);
                *c = c.saturating_add(x.count);
            }
            let key = (x.file.clone(), x.line, x.column);
            match self.cmdline_skipped.entry(key) {
                Entry::Vacant(e) => {
                    e.insert(CmdlineSite {
                        macros: x.macros.iter().cloned().collect(),
                        groups: x.count,
                        observers: 1,
                        first_at: index,
                        first: main.to_vec(),
                    });
                }
                Entry::Occupied(mut e) => {
                    let site = e.get_mut();
                    site.groups = site.groups.saturating_add(x.count);
                    site.observers += 1;
                    for m in &x.macros {
                        site.macros.insert(m.clone());
                    }
                    if index < site.first_at {
                        site.first_at = index;
                        site.first = main.to_vec();
                    }
                }
            }
        }
        if self.cmdline_skipped_groups > 0 {
            self.ownership_counters
                .insert(CMDLINE_SKIPPED_COUNTER.to_owned(), self.cmdline_skipped_groups);
        }
    }

    /// The `cmdline skipped group` note lines of §9.4 (WP-180 limit (iii)
    /// option (c)): summary count line followed by up to [`TEXT_MAX`]
    /// per-site lines, then `note: cmdline skipped group: <n> more (see the
    /// report)`. Empty when none occurred. Also printed by `slip check` /
    /// `slip rename` among their detail lines. First the skipped includes
    /// ([`skipped_includes::Fold::text`], WP-242), and, when not 0, the
    /// `verify.ownership.cmdline_once_guard_skips` note (WP-247 fix round 1).
    pub fn cmdline_skipped_text(&self, out: &mut String) {
        self.skipped_includes.text(out);
        if self.cmdline_once_guard_skips > 0 {
            let _ = writeln!(
                out,
                "note: {CMDLINE_ONCE_GUARD_COUNTER} {} (guard or once skip of a read-only file \
                 decided by a command-line macro or forced include; another build's flags may \
                 enter the file; not refused, limit (iii))",
                self.cmdline_once_guard_skips,
            );
        }
        if self.cmdline_skipped.is_empty() {
            return;
        }
        let _ = writeln!(
            out,
            "note: {CMDLINE_SKIPPED_COUNTER} {} across {} site(s) (command-line macro skipped \
             read-only conditional group; not refused, limit (iii))",
            self.cmdline_skipped_groups,
            self.cmdline_skipped.len(),
        );
        let top = self.cmdline_skipped_by_macro();
        if !top.is_empty() {
            let total_macros = self.cmdline_skipped_by_macro.len();
            let parts: Vec<String> = top.iter().map(|(m, c)| format!("{}={c}", text(m))).collect();
            if total_macros > CMDLINE_BY_MACRO_MAX {
                let _ = writeln!(
                    out,
                    "note: cmdline skipped by macro (top {} of {total_macros}): {}",
                    top.len(),
                    parts.join(", "),
                );
            } else {
                let _ = writeln!(out, "note: cmdline skipped by macro: {}", parts.join(", "));
            }
        }
        for ((file, line, col), site) in self.cmdline_skipped.iter().take(TEXT_MAX) {
            let at =
                if *line == 0 { path(file) } else { format!("{}:{}:{}", path(file), line, col) };
            let macros: Vec<String> = site.macros.iter().map(|m| text(m)).collect();
            let _ = writeln!(
                out,
                "note: cmdline skipped group at {at} ({}) in {} observer(s) (first {})",
                macros.join(", "),
                site.observers,
                path(&site.first),
            );
        }
        if self.cmdline_skipped.len() > TEXT_MAX {
            let more = self.cmdline_skipped.len() - TEXT_MAX;
            let _ = writeln!(out, "note: cmdline skipped group: {more} more (see the report)");
        }
    }

    /// Folds one observer's section 64 (`read_only_cuts`, §9.3, §9.4)
    /// into `self.read_only_cuts`, order-independently across shards.
    /// Informational: never affects the verdict.
    fn fold_read_only_cuts(
        &mut self,
        index: u64,
        main: &[u8],
        section: &slip_model::ownership::ReadOnlyCuts,
    ) {
        for c in &section.cuts {
            let slot = self.read_only_cuts.entry(c.file.clone()).or_default();
            slot.observers.insert(index, main.to_vec());
            slot.all.add(c);
        }
        if section.cuts_more > 0 {
            self.read_only_cuts_more.insert(index, section.cuts_more);
        }
    }

    /// Folds one `mismatch` or stale observer's section 64 into each
    /// cutter's `affected` files, the text note's lists (§9.4; PR #69 fix
    /// round 4). Called after [`Report::fold_read_only_cuts`] for the same
    /// shard, so every cutter has its slot.
    fn fold_read_only_cuts_affected(
        &mut self,
        section: &slip_model::ownership::ReadOnlyCuts,
        pending: Option<u64>,
    ) {
        for c in &section.cuts {
            let slot = self.read_only_cuts.entry(c.file.clone()).or_default();
            if let Some(index) = pending {
                slot.pending.push((index, c.clone()));
            } else {
                slot.affected.add(c);
            }
        }
    }

    /// The `note: read-only includer` lines of §9.4 (section 64): one per
    /// read-only cutter that made owned or rebuilt headers read-only in at
    /// least one `mismatch` or stale observer, regardless of whether the
    /// cutter lies under `cmd.directory`, at most [`HINT_MAX`], then
    /// `note: read-only includer: <n> more (see the report)`. The counts
    /// and the lists cover the `mismatch` or stale observers only (the
    /// lists fold `ReadOnlyCutFold::affected`). Every count folded across
    /// shards is exact only when no shard it folds dropped items at a cap;
    /// otherwise it is printed as a bound (§9.4, "Folded counts"). Also printed by `slip check` / `slip rename` among their
    /// detail lines.
    pub fn read_only_cuts_text(&self, out: &mut String) {
        type ShownCuts<'a> = Vec<(&'a Vec<u8>, &'a ReadOnlyCutFold, Vec<(&'a u64, &'a Vec<u8>)>)>;
        if self.read_only_cuts.is_empty() {
            return;
        }
        let stale: BTreeSet<u64> = self.stale.keys().map(|&(_, p)| p).collect();
        let affected = |p: &u64| self.read_only_cuts_mismatch.contains(p) || stale.contains(p);
        let shown: ShownCuts<'_> = self
            .read_only_cuts
            .iter()
            .map(|(file, c)| {
                let bad = c.observers.iter().filter(|(p, _)| affected(p)).collect::<Vec<_>>();
                (file, c, bad)
            })
            .filter(|(_, _, bad)| !bad.is_empty())
            .collect();
        // The affected observers that dropped cutters at the 16-cutter cap,
        // each with its count and the last cutter it kept: it kept the first
        // 16 in path order (§9.3), so every cutter it dropped sorts after
        // that one.
        let dropping: Vec<(u64, u64, &Vec<u8>)> = self
            .read_only_cuts_more
            .iter()
            .filter(|(p, _)| affected(p))
            .filter_map(|(&p, &m)| {
                let last = self
                    .read_only_cuts
                    .iter()
                    .rev()
                    .find(|(_, c)| c.observers.contains_key(&p))
                    .map(|(f, _)| f)?;
                Some((p, m, last))
            })
            .collect();
        let is_explicit_readonly = |file: &[u8]| {
            self.files.as_ref().is_some_and(|o| {
                matches!(o.class_of(file), (slip_model::transform::FileClass::ReadOnly, Some(_)))
            })
        };
        for (file, c, bad) in shown.iter().take(HINT_MAX) {
            let (_, main) = bad[0];
            // An affected observer that did not list this cutter, but may
            // have dropped it at its cap, may be one more; its files through
            // the cutter are then unknown too, so no list is exact.
            let unknown =
                dropping.iter().any(|&(p, _, last)| !c.observers.contains_key(&p) && *file > last);
            let at_least = if unknown { "at least " } else { "" };
            let mut details = Vec::new();
            // The lists fold only the shards of `mismatch` or stale
            // observers (`affected`), the scope the note names (§9.4).
            let mut a = std::borrow::Cow::Borrowed(&c.affected);
            for (index, cut) in &c.pending {
                if affected(index) {
                    a.to_mut().add(cut);
                }
            }
            if !a.entered.is_empty() || unknown {
                details.push(format!(
                    "entered: {}",
                    format_cut_files(&a.entered, a.entered_more, unknown)
                ));
            }
            if !a.tainted.is_empty() || unknown {
                details.push(format!(
                    "WP-180 tainted: {}",
                    format_cut_files(&a.tainted, a.tainted_more, unknown)
                ));
            }
            let detail_suffix = if details.is_empty() {
                String::new()
            } else {
                format!("; {}", details.join("; "))
            };
            if is_explicit_readonly(file) {
                let _ = writeln!(
                    out,
                    "note: read-only includer {} made owned or rebuilt header(s) read-only in \
                     {at_least}{} observer(s) (first {}{detail_suffix}); this cut may explain the \
                     mismatch (read-only by your --readonly choice)",
                    path(file),
                    bad.len(),
                    path(main),
                );
            } else {
                let _ = writeln!(
                    out,
                    "note: read-only includer {} made owned or rebuilt header(s) read-only in \
                     {at_least}{} observer(s) (first {}{detail_suffix}); this cut may explain the \
                     mismatch — pass --rebuilt {} (or its directory) if compiled from source in \
                     every binary that holds its names, or add it (or its directory) to --owned \
                     if Slip may edit it and rename its entities (in either case, only if no \
                     binary outside this run was compiled against it or that directory)",
                    path(file),
                    bad.len(),
                    path(main),
                    path(file),
                );
            }
        }
        let shown_files: Vec<&Vec<u8>> = shown.iter().map(|(f, _, _)| *f).collect();
        read_only_cuts_more_line(out, &shown_files, &dropping);
    }

    /// Whether the report recorded any unmarked one-sided derived key count or
    /// entry.
    fn has_one_sided_derived(&self) -> bool {
        self.one_sided_pre_total > 0
            || self.one_sided_post_total > 0
            || !self.one_sided_derived.is_empty()
    }

    /// Folds one compared shard's section 68 (`one_sided_derived`) into
    /// `self.one_sided_derived`, order-independently across shards.
    fn fold_one_sided_derived(
        &mut self,
        index: u64,
        main: &[u8],
        section: &OneSidedDerivedSection,
    ) {
        for e in &section.entries {
            let rank = (e.name.is_empty(), index);
            match self.one_sided_derived.get_mut(&(e.side, e.key)) {
                Some(slot) => {
                    slot.observers += 1;
                    if index < slot.first_pos {
                        slot.first_pos = index;
                        slot.first = main.to_vec();
                    }
                    if rank < slot.shown_rank {
                        slot.shown_rank = rank;
                        slot.file.clone_from(&e.file);
                        slot.name.clone_from(&e.name);
                        slot.site_file.clone_from(&e.site_file);
                        slot.line = e.line;
                        slot.column = e.column;
                    }
                }
                None => {
                    self.one_sided_derived.insert(
                        (e.side, e.key),
                        OneSidedGroup {
                            side: e.side,
                            key: e.key,
                            file: e.file.clone(),
                            name: e.name.clone(),
                            site_file: e.site_file.clone(),
                            line: e.line,
                            column: e.column,
                            observers: 1,
                            first_pos: index,
                            first: main.to_vec(),
                            shown_rank: rank,
                        },
                    );
                }
            }
        }
    }

    fn sorted_one_sided_derived(&self) -> Vec<&OneSidedGroup> {
        let mut out: Vec<&OneSidedGroup> = self.one_sided_derived.values().collect();
        out.sort_by(|a, b| {
            (a.side, &a.file, &a.name, a.key).cmp(&(b.side, &b.file, &b.name, b.key))
        });
        out
    }

    /// JSON object for section 68 (`one_sided_derived`): total counts and every
    /// folded group with its side, key, display name, file, first-mark site,
    /// observer count and earliest observer main file.
    fn one_sided_derived_json(&self) -> Value {
        let listed = self
            .sorted_one_sided_derived()
            .into_iter()
            .map(|g| {
                let site = if g.site_file.is_empty() && g.line == 0 {
                    Value::Null
                } else {
                    obj(vec![
                        ("file", bytes(&g.site_file)),
                        ("line", uv(g.line)),
                        ("column", uv(g.column)),
                    ])
                };
                obj(vec![
                    ("side", Value::Str(g.side.name().to_owned())),
                    ("key", digest(&g.key)),
                    ("name", Value::Str(g.name.clone())),
                    ("file", bytes(&g.file)),
                    ("site", site),
                    ("observers", uv(g.observers)),
                    ("first", bytes(&g.first)),
                ])
            })
            .collect();
        obj(vec![
            ("only_pre", uv(self.one_sided_pre_total)),
            ("only_post", uv(self.one_sided_post_total)),
            ("listed", Value::Array(listed)),
        ])
    }

    /// `spec/landed/verify/WP-948.md`: per refused reader, in plan order,
    /// the conditions of the fresh-name rule, each with the first written
    /// name that fails it. Only of a reader that the rule could decide: with
    /// `keys` 0 something else refuses it, whatever the names are.
    pub fn fresh_name_text(&self, out: &mut String) {
        let decidable = || self.fresh_names.values().flatten().filter(|f| f.facts.keys > 0);
        for f in decidable().take(TEXT_MAX) {
            let _ = writeln!(
                out,
                "fresh_name {} {} to {} keys {}",
                path(&f.main),
                text(&f.facts.was),
                text(&f.facts.now),
                f.facts.keys
            );
            for (word, c) in f.facts.conditions() {
                let _ = write!(out, "  {word} {}", c.state.name());
                if !c.why.is_empty() {
                    let _ = write!(out, ": {}", text(&c.why));
                }
                if !c.name.is_empty() {
                    let _ = write!(out, ": {}", text(&c.name));
                }
                if !c.file.is_empty() {
                    let _ = write!(out, " at {}:{}:{}", path(&c.file), c.line, c.column);
                }
                out.push('\n');
            }
            let _ = writeln!(
                out,
                "  not parsed: skipped group {}, unexpanded macro body {}, dropped argument {}",
                f.facts.skipped_group, f.facts.unexpanded_body, f.facts.dropped_argument
            );
            if f.facts.stringized + f.facts.pasted > 0 {
                let _ = writeln!(
                    out,
                    "  only in a made token: stringized {}, pasted {}",
                    f.facts.stringized, f.facts.pasted
                );
            }
        }
        let more = decidable().skip(TEXT_MAX).count();
        if more > 0 {
            let _ = writeln!(out, "fresh_name: {more} more");
        }
    }

    /// The conditions for every refused reader, `keys` 0 included, for
    /// `to_json`.
    fn fresh_name_json(&self) -> Value {
        let rows = self.fresh_names.values().flatten().map(|f| {
            let mut fields = vec![
                ("observer", digest(&f.observer)),
                ("main", bytes(&f.main)),
                ("keys", uv(f.facts.keys)),
                ("was", Value::Str(f.facts.was.clone())),
                ("now", Value::Str(f.facts.now.clone())),
            ];
            for (word, c) in f.facts.conditions() {
                let mut row = vec![("state", Value::Str(c.state.name().to_owned()))];
                if !c.why.is_empty() {
                    row.push(("why", Value::Str(c.why.clone())));
                }
                if !c.name.is_empty() {
                    row.push(("name", Value::Str(c.name.clone())));
                }
                if !c.file.is_empty() {
                    row.push(("file", bytes(&c.file)));
                    row.push(("line", uv(c.line)));
                    row.push(("column", uv(c.column)));
                }
                fields.push((word, obj(row)));
            }
            fields.push(("skipped_group", uv(f.facts.skipped_group)));
            fields.push(("unexpanded_body", uv(f.facts.unexpanded_body)));
            fields.push(("dropped_argument", uv(f.facts.dropped_argument)));
            fields.push(("stringized", uv(f.facts.stringized)));
            fields.push(("pasted", uv(f.facts.pasted)));
            obj(fields)
        });
        Value::Array(rows.collect())
    }

    /// Text lines for section 68 (`one_sided_derived`), naming each folded
    /// unmarked one-sided derived key (side, key, observer count, name, first
    /// observer, and position). Report-only.
    pub fn one_sided_derived_text(&self, out: &mut String) {
        if !self.has_one_sided_derived() {
            return;
        }
        let groups = self.sorted_one_sided_derived();
        for g in groups.iter().take(TEXT_MAX) {
            line(
                out,
                &format!(
                    "one_sided_derived {} {} observers {}",
                    g.side.name(),
                    short(&g.key),
                    g.observers
                ),
                &[&text(&g.name)],
            );
            let _ = writeln!(out, "  first {}", path(&g.first));
            if !g.site_file.is_empty() || g.line > 0 {
                let where_pos = if g.line > 0 {
                    format!("{}:{}:{}", path(&g.site_file), g.line, g.column)
                } else {
                    path(&g.site_file)
                };
                let _ = writeln!(out, "  at {where_pos}");
            } else if !g.file.is_empty() {
                let _ = writeln!(out, "  at {}", path(&g.file));
            }
        }
        if groups.len() > TEXT_MAX {
            let _ = writeln!(out, "one_sided_derived: {} more", groups.len() - TEXT_MAX);
        }
        let _ = writeln!(
            out,
            "one_sided_derived: {} only_pre, {} only_post, {} group(s)",
            self.one_sided_pre_total,
            self.one_sided_post_total,
            groups.len(),
        );
    }

    /// The `ownership` lines of §9.6 (conflicts and unkeyable entries, without
    /// the summary header), for `slip check` / `slip rename` detail output.
    pub fn ownership_lines(&self) -> String {
        let mut out = String::new();
        self.ownership_detail_lines(&mut out);
        out
    }

    /// The lines of §9.6, when an ownership fold result is attached.
    fn ownership_text(&self, out: &mut String) {
        let Some(o) = &self.ownership else { return };
        let _ = writeln!(
            out,
            "ownership observers {} of {} conflicts {} unkeyable {}",
            o.folded_observers, self.selected, o.total_conflicts, o.total_unkeyable
        );
        self.ownership_detail_lines(out);
    }

    fn ownership_detail_lines(&self, out: &mut String) {
        let Some(o) = &self.ownership else { return };
        let shown_conflicts = o.conflicts.len().min(TEXT_MAX);
        for c in o.conflicts.iter().take(TEXT_MAX) {
            let made_place = place_text(&c.made_file, c.made_line, c.made_column);
            let fixed_place = place_text(&c.fixed_file, c.fixed_line, c.fixed_column);
            let through = if c.fixed_through.is_empty() {
                String::new()
            } else {
                format!(" through {}", path(&c.fixed_through))
            };
            line(
                out,
                &format!(
                    "ownership {} {} {} made {made_place} rule {} observers {} first {} \
                     fixed {fixed_place}{through} observers {} first {}",
                    c.kind.name(),
                    short(&c.key),
                    text(&c.name),
                    c.made_rule,
                    c.made_observers,
                    path(&c.made_first_main),
                    c.fixed_observers,
                    path(&c.fixed_first_main),
                ),
                &[],
            );
            let advice = match c.kind {
                ConflictKind::Split => {
                    "the dependency still declares the old name: keep it with `kept`, or move \
                     the dependency's declaration as part of the edit"
                }
                ConflictKind::Merge => {
                    "the moved entity lands on one a dependency already declares (or entered \
                     through a read-only file): rename it as it moves, or keep it with `kept`"
                }
            };
            let _ = writeln!(out, "  says {advice}");
        }
        if o.total_conflicts > shown_conflicts as u64 {
            let _ = writeln!(
                out,
                "ownership: {} more conflict(s) (see the report)",
                o.total_conflicts - shown_conflicts as u64
            );
        }
        let shown_unkeyable = o.unkeyable.len().min(TEXT_MAX);
        for u in o.unkeyable.iter().take(TEXT_MAX) {
            let at = place_text(&u.file, u.line, u.column);
            let rule_part = u.rule.map_or_else(String::new, |r| format!(" rule {r}"));
            let through_part = if u.through.is_empty() {
                String::new()
            } else {
                format!(" through {}", path(&u.through))
            };
            let name_part =
                if u.name.is_empty() { String::new() } else { format!(" {}", text(&u.name)) };
            let _ = writeln!(
                out,
                "ownership unkeyable {} {}{name_part} {at}{rule_part}{through_part} observers {} \
                 first {}",
                u.kind.name(),
                short(&u.key),
                u.observers,
                path(&u.first_main),
            );
            let advice = match u.kind {
                UnkeyableKind::Made => {
                    "its post-image key could not be formed, so the ownership fold cannot check \
                     it for a merge (fail closed)"
                }
                UnkeyableKind::Fixed => {
                    "its as-if-owned key could not be formed, so the ownership fold cannot check \
                     it for agreement (fail closed)"
                }
            };
            let _ = writeln!(out, "  says {advice}");
        }
        if o.total_unkeyable > shown_unkeyable as u64 {
            let _ = writeln!(
                out,
                "ownership: {} more unkeyable (see the report)",
                o.total_unkeyable - shown_unkeyable as u64
            );
        }
    }

    /// The lines of §10.5, when the overlay has obligations.
    fn spellings_text(&self, out: &mut String) {
        if let Some(o) = self.overlay.as_ref().filter(|_| self.has_obligations()) {
            let outcomes = self.spellings();
            let passed = outcomes.iter().filter(|o| o.passed()).count();
            let failed = self.failed_spellings();
            let _ = writeln!(
                out,
                "spelling obligations {} passed {passed} failed {}",
                outcomes.len(),
                failed.len()
            );
            for f in failed.iter().take(TEXT_MAX) {
                let Some(ob) = o.overlay.obligation(f.index) else {
                    unreachable!("the fold has one outcome per obligation of the overlay")
                };
                let place = match ob {
                    ObligationAt::Spelled(s) => format!("{}-{}", s.lo, s.hi),
                    ObligationAt::Head(h, m) => {
                        format!("{} head {}", h.hi, text(&String::from_utf8_lossy(&m.ident)))
                    }
                };
                line(
                    out,
                    &format!(
                        "spelling {} {}:{place} {} observers {}",
                        f.why,
                        path(o.fold.path_of(f.index)),
                        short(&ob.key()),
                        f.observers
                    ),
                    &[&text(f.name)],
                );
            }
            if failed.len() > TEXT_MAX {
                let _ =
                    writeln!(out, "spelling: {} more (see the report)", failed.len() - TEXT_MAX);
            }
            for r in o.base_readers.values().take(TEXT_MAX) {
                let _ = writeln!(
                    out,
                    "spelling base reader {} obligations {}",
                    path(&r.main),
                    r.obligations
                );
            }
            if o.base_readers.len() > TEXT_MAX {
                let more = o.base_readers.len() - TEXT_MAX;
                let _ = writeln!(out, "spelling base reader: {more} more (see the report)");
            }
        }
    }

    /// The last line of the text (§7.1).
    pub fn verdict_line(&self) -> &'static str {
        match self.verdict() {
            RunVerdict::Verified => "verdict verified",
            RunVerdict::NotVerified => "verdict not verified",
            RunVerdict::Incomplete => "verdict incomplete",
        }
    }

    /// The lines for standard error (§7.1): one per entry of
    /// `not_verified`, at most [`TEXT_MAX`], then `slip: and <n> more (see
    /// the report)`. Each ends in a newline.
    pub fn error_lines(&self) -> String {
        let mut out = String::new();
        for n in self.not_verified.values().take(TEXT_MAX) {
            let message = if n.state == State::Mismatch {
                format!("{} finding(s), {} indeterminate", n.findings, n.indeterminate)
            } else {
                text(n.message.lines().next().unwrap_or(""))
            };
            let _ = writeln!(out, "slip: {}: {}: {message}", n.state.name(), path(&n.main));
        }
        if self.not_verified.len() > TEXT_MAX {
            let more = self.not_verified.len() - TEXT_MAX;
            let _ = writeln!(out, "slip: and {more} more (see the report)");
        }
        out
    }
}

/// The message of a shard whose `spellings` the fold refuses (WP-121):
/// the fold's reason, which names the section itself (`spellings: …`),
/// after one prefix.
fn refused_spellings(e: &str) -> String {
    let e = e.strip_prefix("spellings: ").unwrap_or(e);
    format!("the shard's spellings are refused: {e}")
}

/// One entry of the report's `exemptions` list (`changed`, `created`,
/// `removed`, `kept`, `existing`, `existing_local`).
struct ExemptionRow<'a> {
    list: &'static str,
    key: Digest,
    file: Option<&'a [u8]>,
    observers: u64,
}

/// A failed obligation as the report shows it (§10.5).
struct FailedAt<'r> {
    index: usize,
    why: &'static str,
    observers: u64,
    /// The main file of the first observer it failed in; `None` for
    /// `unseen`.
    first: Option<&'r [u8]>,
    found: Option<Digest>,
    name: &'r str,
}

/// `head` and then each non-empty word of `tail`, blank-separated.
fn line(out: &mut String, head: &str, tail: &[&str]) {
    out.push_str(head);
    for w in tail {
        if !w.is_empty() {
            out.push(' ');
            out.push_str(w);
        }
    }
    out.push('\n');
}

fn site_line(out: &mut String, prefix: &str, s: &Site) {
    let place = if s.file.is_empty() {
        "-".to_owned()
    } else {
        format!("{}:{}:{}", path(&s.file), s.line, s.column)
    };
    line(out, &format!("{prefix}{place}"), &[&text(&s.node), &text(&s.what)]);
}

/// A key's first 16 hexadecimal digits.
fn short(d: &Digest) -> String {
    let mut s = d.to_string();
    s.truncate(16);
    s
}

/// Where a section 44 opener is: `<file>:<line>:<column>`, or the file
/// alone when the record gave it no line (§9.4).
fn opener_at(p: &slip_model::ownership::Pending) -> String {
    if p.line == 0 { path(&p.file) } else { format!("{}:{}:{}", path(&p.file), p.line, p.column) }
}

/// The line of one `open_configuration` limit (§9.4, WP-290), for the
/// report, for `rename` and `check`, and for `apply` from the stored
/// result: the opener first, so the user knows where to look, then the
/// causes and the observer's main file `main`, both printed as every
/// path of the report is.
pub fn open_configuration_line(p: &slip_model::ownership::Pending, main: &[u8]) -> String {
    format!(
        "limit open_configuration at {} in {}: {} (a group this build skips holds an \
         inclusion; a configuration no compile command enters may read the changed entities, \
         and this run does not check it)",
        opener_at(p),
        path(main),
        p.causes.join(", ")
    )
}

fn path(bytes: &[u8]) -> String {
    escape(bytes)
}

/// The sentence of a `derived_only_pre` or `derived_only_post` finding
/// (§7.1 `says`, WP-155, `spec/landed/verify/WP-155.md` §3); `None` for
/// every other kind. The entity is the finding's name without the resolved
/// unit's `::<definition>`; the mark is one bit, so the sentence names no
/// particular reason (an initialiser, a destructor, an attribute).
fn says(f: &Finding) -> Option<String> {
    let now = match f.kind {
        FindingKind::DerivedOnlyPre => "is no longer instantiated",
        FindingKind::DerivedOnlyPost => "is now instantiated",
        _ => return None,
    };
    let name = f.name.strip_suffix("::<definition>").unwrap_or(&f.name);
    let who = if name.is_empty() { "the entity".to_owned() } else { format!("`{name}`") };
    Some(format!(
        "{who} {now} in this translation unit (the translation unit emits it unreferenced: \
         its initialiser or destructor runs, or it is a `constructor`, `destructor` or `used` \
         function or variable)"
    ))
}

fn text(s: &str) -> String {
    escape(s.as_bytes())
}

// ---------------------------------------------------------------------------
// JSON values as `spec/model.md` §10 renders them

fn obj(members: Vec<(&str, Value)>) -> Value {
    Value::Object(members.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// A `uv`: a number below 2^53, else its decimal string.
fn uv(v: u64) -> Value {
    if v < 1 << 53 { Value::Int(i128::from(v)) } else { Value::Str(v.to_string()) }
}

fn digest(d: &Digest) -> Value {
    Value::Str(d.to_string())
}

fn opt_digest(d: Option<&Digest>) -> Value {
    d.map_or(Value::Null, digest)
}

/// Bytes: a string if UTF-8, else `{ "hex": … }` in lower case.
fn bytes(b: &[u8]) -> Value {
    if let Ok(s) = std::str::from_utf8(b) {
        return Value::Str(s.to_owned());
    }
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    obj(vec![("hex", Value::Str(s))])
}

fn site_json(s: &Site) -> Value {
    obj(vec![
        ("file", bytes(&s.file)),
        ("line", uv(s.line)),
        ("column", uv(s.column)),
        ("node", Value::Str(s.node.clone())),
        ("what", Value::Str(s.what.clone())),
    ])
}

fn where_json(w: &Where) -> Value {
    obj(vec![("pre", site_json(&w.pre)), ("post", site_json(&w.post))])
}

/// `file:line:col`, or `-` when `file` is empty.
fn place_text(file: &[u8], line_no: u64, col: u64) -> String {
    if file.is_empty() {
        "-".to_owned()
    } else if line_no == 0 {
        path(file)
    } else {
        format!("{}:{line_no}:{col}", path(file))
    }
}

/// §9.4: one stale pair of `agreement.stale`, with the entities its
/// counts stand for (WP-220 fix round 2).
fn stale_json(s: &StaleAt) -> Value {
    obj(vec![
        ("rule", uv(s.stale.rule)),
        ("observer", digest(&s.stale.observer)),
        ("main", bytes(&s.main)),
        ("direct", uv(s.stale.direct)),
        ("kept_via", uv(s.stale.kept_via)),
        (
            "entities",
            Value::Array(
                s.entities
                    .iter()
                    .map(|n| {
                        obj(vec![
                            ("how", Value::Str(n.how.word().to_owned())),
                            ("key", digest(&n.key)),
                            ("keyed", Value::Bool(n.keyed)),
                            ("name", Value::Str(n.name.clone())),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("entities_more", uv(s.entities_more)),
    ])
}

/// §9.6 `ownership` JSON member (`slip.verify.v1`).
fn ownership_json(o: &OwnershipFoldResult, counters: &BTreeMap<String, u64>) -> Value {
    let conflicts = o
        .conflicts
        .iter()
        .map(|c| {
            obj(vec![
                ("kind", Value::Str(c.kind.name().to_owned())),
                ("key", digest(&c.key)),
                ("name", Value::Str(c.name.clone())),
                (
                    "made",
                    obj(vec![
                        ("file", bytes(&c.made_file)),
                        ("line", uv(c.made_line)),
                        ("column", uv(c.made_column)),
                        ("rule", uv(c.made_rule)),
                        ("observers", uv(c.made_observers)),
                        ("first_position", uv(c.made_first)),
                        ("first", bytes(&c.made_first_main)),
                    ]),
                ),
                (
                    "fixed",
                    obj(vec![
                        ("file", bytes(&c.fixed_file)),
                        ("through", bytes(&c.fixed_through)),
                        ("line", uv(c.fixed_line)),
                        ("column", uv(c.fixed_column)),
                        ("observers", uv(c.fixed_observers)),
                        ("first_position", uv(c.fixed_first)),
                        ("first", bytes(&c.fixed_first_main)),
                    ]),
                ),
            ])
        })
        .collect();
    let unkeyable = o
        .unkeyable
        .iter()
        .map(|u| {
            obj(vec![
                ("kind", Value::Str(u.kind.name().to_owned())),
                ("key", digest(&u.key)),
                ("name", Value::Str(u.name.clone())),
                ("file", bytes(&u.file)),
                ("through", bytes(&u.through)),
                ("rule", u.rule.map_or(Value::Null, uv)),
                ("line", uv(u.line)),
                ("column", uv(u.column)),
                ("observers", uv(u.observers)),
                ("first_position", uv(u.first)),
                ("first", bytes(&u.first_main)),
            ])
        })
        .collect();
    let mut fields = vec![
        ("observers", uv(o.folded_observers)),
        (
            "conflicts",
            obj(vec![("total", uv(o.total_conflicts)), ("listed", Value::Array(conflicts))]),
        ),
        (
            "unkeyable",
            obj(vec![("total", uv(o.total_unkeyable)), ("listed", Value::Array(unkeyable))]),
        ),
    ];
    if !counters.is_empty() {
        fields.push((
            "counters",
            Value::Object(counters.iter().map(|(k, &v)| (k.clone(), uv(v))).collect()),
        ));
    }
    obj(fields)
}

/// The last `note: read-only includer` line (§9.4, "Folded counts"): the
/// cutters not named, from the `shown` cutters (path order) and the
/// affected observers that `dropping` cutters at the 16-cutter cap, each
/// as `(plan position, count dropped, last cutter kept)`.
fn read_only_cuts_more_line(
    out: &mut String,
    shown: &[&Vec<u8>],
    dropping: &[(u64, u64, &Vec<u8>)],
) {
    // Cutters not named: the shown ones past HINT_MAX, plus those the
    // dropping observers left out. Observer `p`'s dropped cutters sort
    // after `last`, so at most the shown cutters sorting after `last` are
    // among them: at least `m` minus those are unnamed. At most the sum
    // of every `m` are.
    let past = (shown.len().saturating_sub(HINT_MAX)) as u64;
    let lower = dropping
        .iter()
        .map(|&(_, m, last)| m.saturating_sub(shown.iter().filter(|&&f| f > last).count() as u64))
        .max()
        .unwrap_or(0);
    let upper = dropping.iter().fold(0u64, |a, &(_, m, _)| a.saturating_add(m));
    let (lower, upper) = (past.saturating_add(lower), past.saturating_add(upper));
    if upper > 0 {
        let count = if lower == upper {
            format!("{upper}")
        } else if lower > 0 {
            format!("at least {lower}")
        } else {
            format!("up to {upper}")
        };
        let _ = writeln!(out, "note: read-only includer: {count} more (see the report)");
    }
}

/// Formats up to 4 paths from a read-only cut's folded `entered` or
/// `tainted` set, then the files not shown (§9.4, "Folded counts"). `more`
/// is the greatest count any one shard omitted past its 16; `unknown` says
/// an affected observer that did not list the cutter may have dropped it at
/// its 16-cutter cap, so its files through the cutter are missing here.
/// When neither holds, every file is in `files` and `+N more` is exact.
/// Otherwise the true number is unknown and `at least N more` gives a lower
/// bound from what is known (the union, or the 16 kept plus `more` of the
/// shard that omitted most, whichever is larger), or `maybe more` when that
/// bound shows nothing past the paths printed.
fn format_cut_files(files: &BTreeSet<Vec<u8>>, more: u64, unknown: bool) -> String {
    const MAX_SHOWN: u64 = 4;
    let max_shown = MAX_SHOWN as usize;
    let mut parts: Vec<String> = files.iter().take(max_shown).map(|f| path(f)).collect();
    let listed = files.len() as u64;
    if more == 0 && !unknown {
        if listed > MAX_SHOWN {
            parts.push(format!("+{} more", listed - MAX_SHOWN));
        }
    } else {
        let kept = slip_model::ownership::ReadOnlyCut::FILES_MAX as u64;
        let total = if more == 0 { listed } else { listed.max(kept.saturating_add(more)) };
        match total.saturating_sub(MAX_SHOWN) {
            0 => parts.push("maybe more".to_owned()),
            n => parts.push(format!("at least {n} more")),
        }
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp492_mixed_waived_total_checks_each_overflow() {
        assert_eq!(waived_total(u64::MAX - 3, 1, 1), Some(u64::MAX));
        assert_eq!(waived_total(u64::MAX, 1, 0), None);
        assert_eq!(waived_total(u64::MAX - 2, 1, 1), None);
        assert_eq!(waived_total(0, 0, u64::MAX / 2 + 1), None);
    }

    // Counts by kind already rejects an impossible sum over all
    // kinds. Exercise each independent tier check directly as well.
    fn waiver_counts(defaults: u64, sites: u64, derived: u64) -> [u64; FindingKind::COUNT] {
        [0, 0, 0, defaults, sites, derived, 0, 0, 0]
    }

    #[test]
    fn wp486_mixed_default_count_must_match_in_both_directions() {
        for found in [1, 3] {
            assert!(!waiver_counts_agree(&waiver_counts(found, 3, 4), 2, 3, 0, 9));
        }
    }

    #[test]
    fn wp486_mixed_site_count_must_match_in_both_directions() {
        for found in [2, 4] {
            assert!(!waiver_counts_agree(&waiver_counts(2, found, 4), 2, 3, 0, 9));
        }
    }

    #[test]
    fn wp486_direct_and_derived_counts_are_both_exact() {
        for (direct, derived) in [(1, 2), (0, 3), (3, 0)] {
            let mut counts = waiver_counts(2, derived, 4);
            counts[0] = direct;
            assert!(waiver_counts_agree(&counts, 2, 3, 0, 9));
            for index in [0, 4] {
                let mut wrong = counts;
                wrong[index] += 1;
                assert!(!waiver_counts_agree(&wrong, 2, 3, 0, 9));
                if counts[index] > 0 {
                    wrong[index] -= 2;
                    assert!(!waiver_counts_agree(&wrong, 2, 3, 0, 9));
                }
            }
        }
    }

    #[test]
    fn wp486_changed_sum_must_not_saturate_or_wrap() {
        let mut counts = waiver_counts(0, 1, 0);
        counts[0] = u64::MAX;
        assert!(!waiver_counts_agree(&counts, 0, u64::MAX, 0, u64::MAX));
        assert!(!waiver_counts_agree(&counts, 0, 0, 0, 0));
    }

    #[test]
    fn wp486_mixed_waiver_total_must_match_in_both_directions() {
        let counts = waiver_counts(2, 3, 4);
        assert!(waiver_counts_agree(&counts, 2, 3, 0, 9));
        for total in [8, 10] {
            assert!(!waiver_counts_agree(&counts, 2, 3, 0, total));
        }
    }

    #[test]
    fn wp486_mixed_waiver_total_checks_each_addition() {
        let max = u64::MAX;
        assert!(waiver_counts_agree(&waiver_counts(1, 2, max - 3), 1, 2, 0, max));
        // The first addition wraps to zero or the second wraps to one.
        assert!(!waiver_counts_agree(&waiver_counts(1, 1, max), 1, 1, 0, 1));
        assert!(!waiver_counts_agree(&waiver_counts(1, 2, max - 1), 1, 2, 0, 1));
    }

    /// Each kind has its own check. None relies on another to notice.
    #[test]
    fn wp492_each_kind_of_finding_is_exact_on_its_own() {
        let counts = [1, 5, 5, 2, 3, 4, 0, 0, 0];
        assert!(waiver_counts_agree(&counts, 2, 4, 5, 20));
        for index in 0..counts.len() {
            let mut wrong = counts;
            wrong[index] += 1;
            assert!(!waiver_counts_agree(&wrong, 2, 4, 5, 20), "{index}");
        }
        for (defaults, sites, pairs, total) in
            [(3, 4, 5, 21), (2, 5, 5, 21), (2, 4, 6, 22), (1, 5, 5, 20)]
        {
            assert!(!waiver_counts_agree(&counts, defaults, sites, pairs, total));
        }
    }

    fn finding(kind: FindingKind, key: Option<Digest>) -> Finding {
        Finding {
            kind,
            key,
            file: Vec::new(),
            pre: None,
            post: None,
            name: String::new(),
            location: None,
        }
    }

    /// The gate's one predicate (WP-264, WP-609): a finding that says
    /// something changed names its key and counts, an indeterminate one does
    /// neither, and a derived one that the shard's own tier waived neither.
    #[test]
    fn definite_findings_say_that_something_changed() {
        let digest = |b: u8| Digest([b; 32]);
        for (kind, _) in BY_KIND {
            let derived = matches!(
                kind,
                FindingKind::DerivedChanged
                    | FindingKind::DerivedOnlyPre
                    | FindingKind::DerivedOnlyPost
            );
            let findings = [
                finding(kind, Some(digest(1))),
                finding(FindingKind::Indeterminate, Some(digest(7))),
                finding(FindingKind::DerivedIndeterminate, Some(digest(8))),
            ];
            for waived in [false, true] {
                let row = Definite { count: 0, findings: &findings, recorded: 0, waived };
                let keys: Vec<_> = row.listed().filter_map(|f| f.key).collect();
                let undecided =
                    matches!(kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate);
                let named = !(undecided || derived && waived);
                assert_eq!(keys, if named { vec![digest(1)] } else { vec![] }, "{kind:?}");
            }
        }
    }

    /// WP-609: where the verdict counts a recorded part that differs, the
    /// indeterminate findings that can be the counted one are listed.
    #[test]
    fn a_recorded_part_that_differs_lists_its_unit() {
        let digest = |b: u8| Digest([b; 32]);
        for kind in [FindingKind::Indeterminate, FindingKind::DerivedIndeterminate] {
            let of = |key, pre: Option<u8>, post: Option<u8>| Finding {
                pre: pre.map(digest),
                post: post.map(digest),
                ..finding(kind, Some(digest(key)))
            };
            let findings = [
                of(1, Some(8), Some(9)),
                of(2, Some(8), Some(8)),
                of(3, Some(8), None),
                of(4, None, Some(8)),
                of(5, None, None),
            ];
            for (recorded, expected) in [(0, &[][..]), (1, &[1, 3, 4, 5])] {
                let row =
                    Definite { count: recorded, findings: &findings, recorded, waived: false };
                let keys: Vec<_> = row.listed().filter_map(|f| f.key).collect();
                let expected: Vec<_> = expected.iter().copied().map(digest).collect();
                assert_eq!(keys, expected, "{kind:?} {recorded}");
            }
        }
    }
}
