//! Section 71 (`fresh_name`, ignorable) of a verify shard: binary and JSON
//! round trips, its framing, and every invariant
//! (`spec/landed/verify/WP-948.md`). Work package WP-948.

use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::fresh_name::{FreshCondition, FreshName, FreshState, OneName, one_new_name};
use slip_model::json::parse;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::names::Names;
use slip_model::verdict::{Finding, FindingKind, Verdict, VerdictKind};
use slip_model::{Binding, Counter, Digest, Outcome, Phase, Shard, Status};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn finding() -> Finding {
    Finding {
        kind: FindingKind::DerivedIndeterminate,
        key: Some(d(0x10)),
        file: b"/src/a.cpp".to_vec(),
        name: "f".to_owned(),
        pre: None,
        post: None,
        location: None,
    }
}

fn shard(kind: VerdictKind, fresh_name: Option<FreshName>) -> Shard {
    let findings = if kind == VerdictKind::Mismatch { vec![finding()] } else { Vec::new() };
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![
            Counter { name: "verify.derived.only_post".to_owned(), value: 0 },
            Counter { name: "verify.derived.only_pre".to_owned(), value: 0 },
        ],
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        verdict: Some(Verdict {
            kind,
            pre: d(0x03),
            rules: d(0x04),
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: Vec::new(),
            total: findings.len() as u64,
            findings,
        }),
        edits: None,
        binding: Some(Binding { overlay: None, declared: d(0x02), pre: 0 }),
        rule_use: None,
        spellings: None,
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        negatives: None,
        found: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        outcome_digest: None,
        spelling_answers: None,
        uncovered: None,
        fresh_name,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

fn sample() -> FreshName {
    let place = (b"/src/a.h".to_vec(), 12, 5);
    let n2 = FreshCondition {
        file: place.0,
        line: place.1,
        column: place.2,
        ..FreshCondition::bare(FreshState::Fails, "a dependent name", "f")
    };
    FreshName {
        keys: 1,
        beside: 6,
        was: "f".to_owned(),
        now: "g".to_owned(),
        n1: FreshCondition::holds(),
        n2,
        n3: FreshCondition::bare(FreshState::Unknown, "not said", "f"),
        records: FreshCondition::holds(),
        others: FreshCondition::holds(),
        skipped_group: 1,
        unexpanded_body: 2,
        dropped_argument: 3,
        stringized: 4,
        pasted: 5,
        feature_test: 6,
    }
}

#[test]
fn wp948_section_71_round_trips_and_is_ignorable() {
    let s = shard(VerdictKind::Mismatch, Some(sample()));
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    assert_eq!(Shard::from_json(&s.to_json()).unwrap(), s);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"fresh_name\""), "{text}");
    assert_eq!(undump(&parse(text.as_bytes()).unwrap()).unwrap(), bytes);

    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids().filter(|&id| id != 71) {
        w.section(id, r.section(id).unwrap());
    }
    let without = shard(VerdictKind::Mismatch, None);
    assert_eq!(w.finish(), without.to_bytes());
}

#[test]
fn wp948_section_71_refuses_what_no_worker_writes() {
    let refused = |change: &dyn Fn(&mut FreshName), what: &str| {
        let mut f = sample();
        change(&mut f);
        let e = shard(VerdictKind::Mismatch, Some(f)).validate().unwrap_err();
        assert!(e.contains(what), "{e}");
    };
    refused(&|f| f.now.clone_from(&f.was), "not two names");
    refused(&|f| f.keys = 0, "beside no key");
    let stops = || FreshCondition::bare(FreshState::Fails, "why", "table");
    refused(&|f| f.others = stops(), "a finding that stops the reader");
    refused(&|f| f.n2.why.clear(), "without");
    refused(&|f| f.n1.why.push('x'), "with a reason");
    refused(&|f| f.n1.name.push('x'), "holds with a name");
    refused(&|f| f.n2.line = 0, "a part of a place");
    let verified = shard(VerdictKind::Verified, Some(sample()));
    let e = verified.validate().unwrap_err();
    assert!(e.contains("without a mismatch verdict"), "{e}");
}

/// Section 72: the same for each rename of a batch (WP-1005).
#[test]
fn wp1005_section_72_round_trips_is_ignorable_and_ordered() {
    let with = |list: Vec<FreshName>| {
        let mut s = shard(VerdictKind::Mismatch, None);
        s.fresh_names = Some(list);
        s
    };
    let other = FreshName { was: "p".to_owned(), now: "q".to_owned(), ..sample() };
    let s = with(vec![sample(), other.clone()]);
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    assert_eq!(Shard::from_json(&s.to_json()).unwrap(), s);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"fresh_names\""), "{text}");
    assert_eq!(undump(&parse(text.as_bytes()).unwrap()).unwrap(), bytes);
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids().filter(|&id| id != 72) {
        w.section(id, r.section(id).unwrap());
    }
    assert_eq!(w.finish(), shard(VerdictKind::Mismatch, None).to_bytes());

    let refused = |list, what: &str| {
        let e = with(list).validate().unwrap_err();
        assert!(e.contains(what), "{e}");
    };
    refused(Vec::new(), "is empty");
    refused(vec![other.clone(), sample()], "not strictly ascending");
    refused(vec![sample(), sample()], "not strictly ascending");
    refused(vec![sample(), FreshName { keys: 2, ..other.clone() }], "of other keys");
    refused(vec![sample(), FreshName { beside: 2, ..other.clone() }], "of other keys");
    // `others` fails only without keys, so both entries have none.
    let stopped = |name: &str, f: FreshName| {
        let others = FreshCondition::bare(FreshState::Fails, "why", name);
        FreshName { keys: 0, beside: 0, others, ..f }
    };
    let one = stopped("table", sample());
    with(vec![one.clone(), stopped("table", other.clone())]).validate().unwrap();
    refused(vec![one, stopped("list", other)], "of other keys");
    refused(vec![FreshName { now: "f".to_owned(), ..sample() }], "not two names");
}

/// The rule that leads from `now` back to `was` in scope `scope`.
fn rule(kind: KeyKind, scope: u8, was: &str, now: &str, disc: u8) -> Rule {
    let parent = Parent::Unit(d(scope));
    Rule {
        parent,
        kind,
        name: Name::Identifier(now.into()),
        disc: (kind == KeyKind::Function).then(|| d(disc)),
        to_parent: parent,
        to_name: Name::Identifier(was.into()),
    }
}

/// `spec/landed/edits/WP-998.md` §7: the rule of a namespace is one new name
/// only in a rename request, and only alone. The rules of the other kinds are
/// answered alike with and without the request.
#[test]
fn wp998_one_new_name() {
    let table = |rules: &[Rule]| RuleTable::new(rules.to_vec()).unwrap();
    let is = |namespace| Some(OneName { was: "a", now: "b", namespace });

    let space = rule(KeyKind::Namespace, 7, "a", "b", 0);
    let one = table(std::slice::from_ref(&space));
    assert_eq!(one_new_name(&one, true), is(true));
    assert_eq!(one_new_name(&one, false), None);
    let f = |scope, was, now, disc| rule(KeyKind::Function, scope, was, now, disc);
    for more in [f(7, "a", "b", 1), rule(KeyKind::Namespace, 8, "a", "b", 0)] {
        assert_eq!(one_new_name(&table(&[space.clone(), more]), true), None);
    }

    for request in [false, true] {
        assert_eq!(one_new_name(&table(&[f(7, "a", "b", 1)]), request), is(false));
        assert_eq!(
            one_new_name(&table(&[f(7, "a", "b", 1), f(7, "a", "b", 2)]), request),
            is(false)
        );
        let class = rule(KeyKind::Class, 7, "a", "b", 0);
        assert_eq!(one_new_name(&table(&[class]), request), is(false));
        assert_eq!(one_new_name(&table(&[]), request), None);
        for other in [f(8, "a", "b", 2), f(7, "c", "b", 2), f(7, "a", "c", 2)] {
            assert_eq!(one_new_name(&table(&[f(7, "a", "b", 1), other]), request), None);
        }
    }
}
