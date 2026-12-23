//! The uncapped section 49 census at the join of WP-291 and WP-492.

use super::{Counter, FindingKind, MAP_OK, Shard, State, finding, key, mismatch, state};
use slip_model::verdict::{ByOutcome, ClearedNomination, DirectiveSite, Waived, WaivedTemplate};
use slip_verify::run::{NOMINATIONS_CLEAR_COUNTER, NOMINATIONS_COUNTER, SITES_ACCEPTED_COUNTER};

fn outcome(pair: bool, site: bool) -> Shard {
    let mut findings = Vec::new();
    let mut waived = Vec::new();
    let mut nominations = Vec::new();
    if site {
        waived.push(Waived { cause: "declared_site".into(), kind: "d.h:2:3".into(), keys: 1 });
    }
    if pair {
        findings.push(finding(FindingKind::Removed, 1, "d.h", ""));
        findings.push(finding(FindingKind::Added, 2, "d.h", ""));
        nominations.push(ClearedNomination {
            removed: key(1),
            added: key(2),
            sites: vec![DirectiveSite { file: b"d.h".to_vec(), line: 7, column: 3 }],
        });
        waived.push(Waived {
            cause: "nomination/clear".into(),
            kind: "using_directive".into(),
            keys: 2,
        });
    }
    if site {
        findings.push(finding(FindingKind::DerivedChanged, 3, "d.h", ""));
    }
    findings.push(finding(FindingKind::DerivedIndeterminate, 4, "d.h", ""));
    waived.push(Waived { cause: "substitution/unaccounted".into(), kind: "class".into(), keys: 1 });
    let keys = findings.len() as u64;
    let mut shard = mismatch(1, findings);
    shard.by_outcome = Some(ByOutcome {
        keys,
        waived,
        templates: vec![WaivedTemplate { name: "Box".into(), keys: 1 + u64::from(site) }],
        templates_more: 0,
        nominations,
    });
    shard.counters.push(Counter { name: "verify.outcome.waived".into(), value: keys });
    if pair {
        for name in [NOMINATIONS_COUNTER, NOMINATIONS_CLEAR_COUNTER] {
            shard.counters.push(Counter { name: name.into(), value: 2 });
        }
    }
    if site {
        shard.counters.push(Counter { name: SITES_ACCEPTED_COUNTER.into(), value: 1 });
    }
    shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
    shard.validate().unwrap();
    shard
}

fn set(shard: &mut Shard, name: &str, value: u64) {
    shard.counters.iter_mut().find(|c| c.name == name).unwrap().value = value;
}

fn rejected(shard: &Shard) {
    shard.validate().expect("a well-formed section for the run fold to check");
    assert_eq!(state(Some(shard), MAP_OK), State::Failed);
}

#[test]
fn wp492_mixed_census_and_each_rule_alone() {
    for (pair, site) in [(true, false), (false, true), (true, true)] {
        let mut shard = outcome(pair, site);
        assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch);
        shard.verdict.as_mut().unwrap().findings.clear();
        assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch);
    }
}

#[test]
fn wp492_mixed_one_site_short() {
    let mut shard = outcome(true, true);
    set(&mut shard, SITES_ACCEPTED_COUNTER, 0);
    rejected(&shard);

    // Preserve the waived total and all pair counts. A direct change
    // hidden by truncation cannot fill the declared site's slot.
    // Only a declaration at its edit sites can waive one (WP-478), so
    // the run's fold decides, which knows the declaration's scope.
    let mut shard = outcome(true, true);
    shard.verdict.as_mut().unwrap().findings.truncate(2);
    set(&mut shard, "verify.findings.derived_changed", 0);
    set(&mut shard, "verify.findings.changed", 1);
    shard.validate().unwrap();
    let whole = super::declared(&[3], &[], &[]);
    for (declared, want) in
        [(whole.clone(), State::Failed), (whole.at_edit_sites(), State::Mismatch)]
    {
        let mut report = super::Report::new(super::header(vec![], 1), &declared);
        report.add(&shard.observer, b"/a.cpp", Some(&shard), MAP_OK);
        assert_eq!(report.states()[super::at(want)], 1, "{}", report.to_text());
        let accepted = report.verified_by_outcome().len();
        assert_eq!(accepted, usize::from(want == State::Mismatch));
    }
}

#[test]
fn wp492_mixed_truncated_pair_requires_each_side() {
    for missing in ["removed", "added"] {
        let mut shard = outcome(true, true);
        shard.verdict.as_mut().unwrap().findings.clear();
        set(&mut shard, &format!("verify.findings.{missing}"), 0);
        set(&mut shard, "verify.findings.changed", 1);
        rejected(&shard);
    }
}

#[test]
fn wp492_mixed_one_pair_short() {
    let mut shard = outcome(true, true);
    shard.verdict.as_mut().unwrap().findings.clear();
    let section = shard.by_outcome.as_mut().unwrap();
    section.nominations.clear();
    section.waived.retain(|w| w.cause != "nomination/clear");
    section.waived[1].keys += 2;
    section.templates[0].keys += 2;
    shard
        .counters
        .retain(|c| !matches!(c.name.as_str(), NOMINATIONS_CLEAR_COUNTER | NOMINATIONS_COUNTER));
    rejected(&shard);
}

#[test]
fn wp492_mixed_site_key_cannot_be_a_pair_side_or_the_reverse() {
    for (kind, wrong_key) in [(FindingKind::Removed, 3), (FindingKind::DerivedChanged, 1)] {
        let mut shard = outcome(true, true);
        let findings = &mut shard.verdict.as_mut().unwrap().findings;
        findings.retain(|f| f.kind == kind);
        findings[0].key = Some(key(wrong_key));
        rejected(&shard);
    }
}

#[test]
fn wp492_mixed_fold_rejects_overflow_before_matching_a_pair() {
    let mut shard = outcome(true, true);
    shard.verdict.as_mut().unwrap().findings.clear();
    set(&mut shard, "verify.findings.derived_indeterminate", u64::MAX);
    rejected(&shard);
}

/// One count per finding kind, with exactly the sources that admit them.
struct Census {
    pairs: u8,
    defaults: u8,
    direct: u8,
    indirect: u8,
    derived: u8,
}

const JOINT: Census = Census { pairs: 1, defaults: 2, direct: 1, indirect: 2, derived: 2 };

fn joint(c: &Census) -> Shard {
    let mut findings = Vec::new();
    let mut nominations = Vec::new();
    for i in 0..c.pairs {
        let (removed, added) = (20 + i, 30 + i);
        nominations.push(ClearedNomination {
            removed: key(removed),
            added: key(added),
            sites: vec![DirectiveSite { file: b"d.h".to_vec(), line: 7, column: 3 }],
        });
    }
    for (kind, first, n) in [
        (FindingKind::Changed, 10, c.direct),
        (FindingKind::Removed, 20, c.pairs),
        (FindingKind::Added, 30, c.pairs),
        (FindingKind::DerivedChanged, 50, c.indirect),
        (FindingKind::Indeterminate, 60, c.defaults),
        (FindingKind::DerivedIndeterminate, 70, c.derived),
    ] {
        findings.extend((first..first + n).map(|k| finding(kind, k, "d.h", "")));
    }
    let sites = u64::from(c.direct + c.indirect);
    let directives = 2 * u64::from(c.pairs);
    let waived: Vec<Waived> = [
        (slip_verify::outcome::DEFAULT_PENDING, "default_argument", c.defaults.into()),
        ("declared_site", "d.h:2:3", sites),
        ("nomination/clear", "using_directive", directives),
        ("substitution/unaccounted", "class", c.derived.into()),
    ]
    .into_iter()
    .filter(|w| w.2 != 0)
    .map(|(cause, kind, keys)| Waived { cause: cause.into(), kind: kind.into(), keys })
    .collect();
    let keys = findings.len() as u64;
    let mut shard = mismatch(1, findings);
    shard.by_outcome = Some(ByOutcome {
        keys,
        waived,
        templates: (keys > directives)
            .then(|| WaivedTemplate { name: "Box".into(), keys: keys - directives })
            .into_iter()
            .collect(),
        templates_more: 0,
        nominations,
    });
    shard.counters.push(Counter { name: "verify.outcome.waived".into(), value: keys });
    for (name, value) in [
        (NOMINATIONS_COUNTER, directives),
        (NOMINATIONS_CLEAR_COUNTER, directives),
        (SITES_ACCEPTED_COUNTER, sites),
    ] {
        if value != 0 {
            shard.counters.push(Counter { name: name.into(), value });
        }
    }
    shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
    shard.validate().unwrap();
    shard
}

fn get(shard: &Shard, name: &str) -> u64 {
    shard.counters.iter().find(|c| c.name == name).unwrap().value
}

/// A surplus of any kind beside a deficit of any other leaves the total
/// and the waived count as they were. With no listed finding only the
/// count of each kind can tell. The two kinds Rule S admits share a source.
#[test]
fn wp492_joint_sources_never_lend_a_finding_to_each_other() {
    const KINDS: [&str; 10] = [
        "changed",
        "removed",
        "added",
        "indeterminate",
        "derived_changed",
        "derived_indeterminate",
        "derived_only_pre",
        "derived_only_post",
        "side_effect_moved",
        "side_effect_unplaced",
    ];
    let mut shard = joint(&JOINT);
    assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch);
    shard.verdict.as_mut().unwrap().findings.clear();
    assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch);
    let mut refused = 0;
    for from in KINDS {
        for to in KINDS.into_iter().filter(|&to| to != from) {
            let (less, more) = (format!("verify.findings.{from}"), format!("verify.findings.{to}"));
            let Some(rest) = get(&shard, &less).checked_sub(1) else { continue };
            let mut moved = shard.clone();
            set(&mut moved, &less, rest);
            let n = get(&shard, &more) + 1;
            set(&mut moved, &more, n);
            if [from, to].iter().all(|k| k.ends_with("changed")) {
                assert_eq!(state(Some(&moved), MAP_OK), State::Mismatch, "{from} to {to}");
            } else {
                moved.validate().unwrap();
                assert_eq!(state(Some(&moved), MAP_OK), State::Failed, "{from} to {to}");
                refused += 1;
            }
        }
    }
    assert_eq!(refused, 6 * (KINDS.len() - 1) - 2);
}

/// The same from the other side: the counts of findings stay, and one
/// source claims a finding that belongs to another.
#[test]
fn wp492_joint_one_finding_cannot_have_two_sources() {
    let truncated = || {
        let mut shard = joint(&JOINT);
        shard.verdict.as_mut().unwrap().findings.clear();
        shard
    };
    let claim = |shard: &mut Shard, defaults: u64, sites: u64| {
        let waived = &mut shard.by_outcome.as_mut().unwrap().waived;
        waived[0].keys = defaults;
        waived[1].keys = sites;
        set(shard, SITES_ACCEPTED_COUNTER, sites);
    };
    let mut shard = truncated();
    claim(&mut shard, 2, 3);
    assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch);
    // One claimed twice, then one of each source claimed by the other.
    for (defaults, sites) in [(3, 3), (2, 4), (1, 4), (3, 2)] {
        let mut shard = truncated();
        claim(&mut shard, defaults, sites);
        rejected(&shard);
    }
    // A pair more, for a default and a site less.
    let mut shard = truncated();
    claim(&mut shard, 1, 2);
    let section = shard.by_outcome.as_mut().unwrap();
    let mut second = section.nominations[0].clone();
    (second.removed, second.added) = (key(21), key(31));
    section.nominations.push(second);
    section.waived[2].keys = 4;
    for name in [NOMINATIONS_COUNTER, NOMINATIONS_CLEAR_COUNTER] {
        set(&mut shard, name, 4);
    }
    rejected(&shard);

    // A listed finding on the key of a pair, of a kind another source
    // admits. Every count is right, so only the key can tell.
    for kind in [
        FindingKind::Changed,
        FindingKind::Indeterminate,
        FindingKind::DerivedChanged,
        FindingKind::DerivedIndeterminate,
    ] {
        for side in [20, 30] {
            let mut shard = joint(&JOINT);
            let findings = &mut shard.verdict.as_mut().unwrap().findings;
            findings.retain(|f| f.kind == kind);
            findings.truncate(1);
            assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch, "{kind:?}");
            shard.verdict.as_mut().unwrap().findings[0].key = Some(key(side));
            rejected(&shard);
        }
    }
}

/// A clear pair waives its own two findings. A `changed` or an
/// `indeterminate` finding with no source of its own refuses the shard,
/// listed or beyond the limit.
#[test]
fn wp492_joint_clear_pair_carries_no_other_finding() {
    let clean = Census { pairs: 1, defaults: 0, direct: 0, indirect: 0, derived: 1 };
    assert_eq!(state(Some(&joint(&clean)), MAP_OK), State::Mismatch);
    for (kind, name) in [
        (FindingKind::Changed, "changed"),
        (FindingKind::Indeterminate, "indeterminate"),
        (FindingKind::DerivedChanged, "derived_changed"),
    ] {
        let mut shard = joint(&clean);
        set(&mut shard, "verify.findings.derived_indeterminate", 0);
        set(&mut shard, &format!("verify.findings.{name}"), 1);
        let mut other = shard.verdict.as_mut().unwrap().findings.pop().unwrap();
        let unlisted = shard.clone();
        other.kind = kind;
        let findings = &mut shard.verdict.as_mut().unwrap().findings;
        findings.push(other);
        findings.sort_by_key(|f| f.kind.rank());
        rejected(&shard);
        rejected(&unlisted);
    }
}

/// The two rules side by side in one report. One reader has a waived
/// pending default and a clear pair. Each twin lacks one of the two.
#[test]
fn wp492_joint_pending_default_and_clear_pair_in_one_report() {
    use super::{Declared, Report, at, header};
    let both = joint(&Census { pairs: 1, defaults: 1, direct: 0, indirect: 0, derived: 0 });
    let refused = |mut shard: Shard, id: u8, rule: &str, findings: usize| {
        shard.observer = super::d(id);
        shard.by_outcome = None;
        shard.verdict.as_mut().unwrap().findings.truncate(findings);
        let c = shard.counters.iter_mut().find(|c| c.name == "verify.outcome.waived").unwrap();
        (c.name, c.value) = (format!("verify.outcome.refused.{rule}"), 1);
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        shard.validate().unwrap();
        shard
    };
    // The default does not match, then the pair has a witness.
    let default = refused(both.clone(), 2, "r1", 3);
    let mut pair = refused(both.clone(), 3, "r1", 3);
    let clear = pair.counters.iter_mut().find(|c| c.name == NOMINATIONS_CLEAR_COUNTER).unwrap();
    clear.name = slip_verify::run::NOMINATIONS_WITNESSED_COUNTER.into();
    let mut report = Report::new(header(vec![], 3), &Declared::none());
    for shard in [&both, &default, &pair] {
        report.add(&shard.observer, b"/a.cpp", Some(shard), MAP_OK);
    }
    assert_eq!(report.states()[at(State::Mismatch)], 3, "{}", report.to_text());
    assert_eq!(report.verified_by_outcome(), [both.observer]);
    let text = report.to_text();
    assert!(text.contains("waived ParamData/flags-default-arg-pending default_argument 1"));
    assert!(text.contains("waived nomination/clear using_directive 2"), "{text}");
    assert_eq!(text.matches(" witnesses 0\n").count(), 1);

    // What the corpus harness reads of the row: its direct findings are
    // the pair's, and the waived default counts as indeterminate.
    let json = report.to_json();
    let rows = json.get("not_verified").unwrap().as_array().unwrap();
    let id = both.observer.to_string();
    let row =
        rows.iter().find(|r| r.get("observer").unwrap().as_str() == Some(id.as_str())).unwrap();
    let n = |name| row.get(name).unwrap().as_u64().unwrap();
    assert_eq!((n("findings"), n("indeterminate")), (3, 1));
    assert_eq!((n("nominations"), n("nominations_clear")), (2, 2));

    // The section cannot be kept once either of the two is not clear.
    let mut wrong = both.clone();
    wrong.by_outcome.as_mut().unwrap().waived[0].cause = "ParamData/other".into();
    rejected(&wrong);
    let mut wrong = both;
    set(&mut wrong, NOMINATIONS_CLEAR_COUNTER, 0);
    rejected(&wrong);
}
