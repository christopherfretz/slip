//! `spec/landed/verify/WP-948.md` §4: which reader the records of the front
//! end decide. The shards are written by hand, so that N3 can be known.

use slip_model::fresh_name::{FreshCondition, FreshName, FreshState};
use slip_verify::run::acceptance::Tier;

use super::*;

/// A `mismatch` of `total` equal keys with a section 71 that holds.
fn decided(obs: u8, total: u64) -> Shard {
    let mut s = tier_shard(obs, total, false);
    s.fresh_name = Some(FreshName {
        keys: total,
        beside: 0,
        was: "f".to_owned(),
        now: "f2".to_owned(),
        n1: FreshCondition::holds(),
        n2: FreshCondition::holds(),
        n3: FreshCondition::holds(),
        records: FreshCondition::holds(),
        others: FreshCondition::holds(),
        skipped_group: 0,
        unexpanded_body: 0,
        dropped_argument: 0,
        stringized: 0,
        pasted: 0,
        feature_test: 0,
    });
    s.validate().unwrap();
    s
}

fn report(premise: bool, shard: &Shard) -> Report {
    let mut r = Report::new(header(vec![], 1), &Declared::none());
    r.set_fresh_name_premise(premise);
    r.add(&d(1), b"/a.cpp", Some(shard), MAP_OK);
    r
}

fn accepted(r: &Report) -> bool {
    r.acceptance().run == Tier::ByOutcome
}

#[test]
fn wp948_the_records_decide_a_reader_by_outcome() {
    let r = report(true, &decided(1, 3));
    assert!(accepted(&r));
    // Never strict, and the state stays.
    assert_eq!(r.verdict(), RunVerdict::NotVerified);
    assert_eq!(r.states()[at(State::Mismatch)], 1);
    assert_eq!(r.verified_by_outcome(), vec![d(1)]);
    let line = "decided by records: 1, of which fresh_name: 1 readers, 3 keys\n";
    assert!(r.to_text().contains(line), "{}", r.to_text());
    let j = r.to_json();
    let n = j.get("decided_by_records").unwrap().get("fresh_name").unwrap();
    assert_eq!(n.get("readers").unwrap().as_u64(), Some(1));
    assert_eq!(n.get("keys").unwrap().as_u64(), Some(3));
}

/// The names left out as operands of `#` and `##` are counted by their fate.
#[test]
fn wp970_the_report_counts_the_names_only_in_a_made_token() {
    let mut s = decided(1, 3);
    let of = |s: &Shard| {
        let r = report(true, s);
        let j = r.to_json();
        let row = &j.get("fresh_name").unwrap().as_array().unwrap()[0];
        let count = |word: &str| row.get(word).unwrap().as_u64().unwrap();
        (r.to_text(), [count("stringized"), count("pasted")])
    };
    let (text, counts) = of(&s);
    assert!(!text.contains("only in a made token"), "{text}");
    assert_eq!(counts, [0, 0]);
    for (stringized, pasted) in [(2, 1), (4, 0), (0, 5)] {
        let f = s.fresh_name.as_mut().unwrap();
        (f.stringized, f.pasted) = (stringized, pasted);
        let (text, counts) = of(&s);
        let line = format!("  only in a made token: stringized {stringized}, pasted {pasted}\n");
        assert!(text.contains(&line), "{text}");
        assert_eq!(counts, [stringized, pasted]);
    }
}

/// The operands of feature tests are counted beside them (WP-1079).
#[test]
fn wp1079_the_report_counts_the_operands_of_feature_tests() {
    let mut s = decided(1, 3);
    for count in [0, 7] {
        s.fresh_name.as_mut().unwrap().feature_test = count;
        let r = report(true, &s);
        let line = format!("  operand of a feature test: {count}\n");
        assert_eq!(r.to_text().contains(&line), count > 0, "{}", r.to_text());
        let j = r.to_json();
        let row = &j.get("fresh_name").unwrap().as_array().unwrap()[0];
        assert_eq!(row.get("feature_test").unwrap().as_u64(), Some(count));
    }
}

/// Test 12: a script or a migration with the same rows never sets it.
#[test]
fn wp948_without_the_premise_the_records_decide_nothing() {
    let r = report(false, &decided(1, 3));
    assert!(!accepted(&r) && r.verified_by_outcome().is_empty());
    assert!(!r.to_text().contains("decided by records"), "{}", r.to_text());
    assert!(r.to_json().get("decided_by_records").is_none());
    // Nor does a report that nobody told.
    let mut r = Report::new(header(vec![], 1), &Declared::none());
    r.add(&d(1), b"/a.cpp", Some(&decided(1, 3)), MAP_OK);
    assert!(!accepted(&r));
}

#[test]
fn wp948_a_condition_that_is_not_held_decides_nothing() {
    let conditions: [fn(&mut FreshName) -> &mut FreshCondition; 4] =
        [|f| &mut f.n1, |f| &mut f.n2, |f| &mut f.n3, |f| &mut f.records];
    for (i, condition) in conditions.iter().enumerate() {
        for state in [FreshState::Fails, FreshState::Unknown] {
            let mut s = decided(1, 3);
            *condition(s.fresh_name.as_mut().unwrap()) = FreshCondition::bare(state, "why", "f");
            let r = report(true, &s);
            assert!(!accepted(&r), "condition {i} {state:?}");
            let word = ["n1", "n2", "n3", "records"][i];
            let line = format!("  {word} {}: why: f\n", state.name());
            assert!(r.to_text().contains(&line), "{}", r.to_text());
        }
    }
}

/// Test 11: the job gives `keys` 0 when another finding speaks against the
/// reader; a number that is not the verdict's decides nothing either.
#[test]
fn wp948_another_finding_beside_the_equal_ones() {
    for keys in [0, 2, 4] {
        let mut s = decided(1, 3);
        s.fresh_name.as_mut().unwrap().keys = keys;
        assert!(!accepted(&report(true, &s)), "{keys}");
    }
}

/// `spec/landed/verify/WP-1066.md` §3: the keys and the findings beside them
/// are all of the reader's, and the lines count the keys alone.
#[test]
fn wp1066_the_findings_beside_the_keys_are_counted_apart() {
    let of = |keys: u64, beside: u64| {
        let mut s = decided(1, 3);
        let f = s.fresh_name.as_mut().unwrap();
        (f.keys, f.beside) = (keys, beside);
        report(true, &s)
    };
    let r = of(2, 1);
    assert!(accepted(&r));
    let text = r.to_text();
    assert!(text.contains("of which fresh_name: 1 readers, 2 keys\n"), "{text}");
    assert!(text.contains("verified_by_outcome /a.cpp keys 3\n"), "{text}");
    let j = r.to_json();
    let n = j.get("decided_by_records").unwrap().get("fresh_name").unwrap();
    assert_eq!(n.get("keys").unwrap().as_u64(), Some(2));
    let row = &j.get("fresh_name").unwrap().as_array().unwrap()[0];
    assert_eq!(row.get("beside").unwrap().as_u64(), Some(1));
    // None, or a number that is not the verdict's.
    for (keys, beside) in [(0, 0), (2, 0), (2, 2), (3, 1), (1, 1), (1, u64::MAX)] {
        assert!(!accepted(&of(keys, beside)), "{keys} {beside}");
    }
    assert!(
        report(true, &decided(1, 3)).to_json().get("fresh_name").unwrap().as_array().unwrap()[0]
            .get("beside")
            .is_none()
    );
}

/// §4: the report names the finding that stops a reader which the names would
/// let pass, and says nothing of it where a name fails too.
#[test]
fn wp1066_the_report_names_the_finding_that_stops_the_reader() {
    let mut s = decided(1, 3);
    let f = s.fresh_name.as_mut().unwrap();
    f.keys = 0;
    f.others = FreshCondition::bare(FreshState::Fails, "why", "table");
    let r = report(true, &s);
    assert!(!accepted(&r));
    let text = r.to_text();
    assert!(text.contains("  others fails: why: table\n"), "{text}");
    let j = r.to_json();
    let row = &j.get("fresh_name").unwrap().as_array().unwrap()[0];
    let others = row.get("others").unwrap();
    assert_eq!(others.get("name").unwrap().as_str(), Some("table"));

    s.fresh_name.as_mut().unwrap().n2 = FreshCondition::bare(FreshState::Fails, "why", "f");
    let text = report(true, &s).to_text();
    assert!(!text.contains("fresh_name"), "{text}");
    // A condition that holds has no line.
    let text = report(true, &decided(1, 3)).to_text();
    assert!(text.contains("  records holds\n") && !text.contains("others"), "{text}");
}

/// One reader that the records do not decide refuses the run.
#[test]
fn wp948_every_reader_has_to_be_accepted() {
    let mut r = Report::new(header(vec![], 2), &Declared::none());
    r.set_fresh_name_premise(true);
    r.add(&d(1), b"/a.cpp", Some(&decided(1, 3)), MAP_OK);
    r.add(&d(2), b"/b.cpp", Some(&tier_shard(2, 3, false)), MAP_OK);
    assert!(!accepted(&r));
    assert_eq!(r.verified_by_outcome(), vec![d(1)]);
}
