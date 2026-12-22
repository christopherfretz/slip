use super::*;

fn judged(at: &Site) -> Round {
    let mut round = Round::default();
    let row = round.sites.entry(at.clone()).or_default();
    row.readers.insert(Digest([1; 32]));
    row.failure = true;
    row.requested = true;
    round
}

#[test]
fn wp556_dropped_atomic_and_absent_sites_keep_their_distinct_reasons() {
    let at = site(b"/src/a.h", 1, 3);
    let mut proposals = Proposals::default();
    proposals.observe(at.clone(), &[Digest([2; 32])], Reason::None);
    let mut ladders = proposals.reduce(|_, _| Base { rank: 1, start: true });
    ladders.sites.get_mut(&at).unwrap().unit = Some(Digest([3; 32]));
    for reason in ["atomic", "dropped", "no_recorded_rejected_range"] {
        let mut round = judged(&at);
        let mut batch = Batch::forward(&Ledger::default());
        assert!(batch.unavailable("forward", &ladders, &at));
        round.record(batch);
        let mut summary = BTreeMap::new();
        let rows = round.rows(&[], &[], &mut summary);
        assert_eq!(summary, BTreeMap::from([(reason.to_owned(), 1)]));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("site"), Some(&blame::location(&at)));
        let replies = rows[0].get("repairs").unwrap().as_array().unwrap();
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].get("reason").unwrap().as_str(), Some(reason));
        ladders.sites.remove(&at);
        if reason == "atomic" {
            ladders.dropped.insert(at.clone(), site(b"/src/a.h", 2, 4));
        } else {
            ladders.dropped.clear();
        }
    }
}

#[test]
#[should_panic(expected = "unexplained forward site")]
fn wp556_a_refuted_site_missing_from_the_forward_loop_is_an_internal_error() {
    let mut round = judged(&site(b"/gen.inc", 12, 16));
    round.record(Batch::forward(&Ledger::default()));
}

#[test]
#[should_panic(expected = "unexplained retreat_tier_1 site")]
fn wp556_a_missing_retreat_decision_cannot_hide_behind_a_forward_skip() {
    let at = site(b"/gen.inc", 12, 16);
    let mut round = judged(&at);
    let mut batch = Batch::forward(&Ledger::default());
    batch.skip(&at, "wrap", "no_free_anchor");
    round.record(batch);
    round.record(Batch::default());
}

#[test]
fn wp556_the_merged_unit_is_named_on_offer_and_on_refusal_to_repeat_it() {
    let at = site(b"/h", 1, 3);
    let d = Delta::Step { site: [1; 32], write: [2; 32] };
    let alias = Delta::Insert { kind: "old_spelling_alias", anchor: [3; 32], text: [4; 32] };
    let unit = Unit::new([d.clone(), alias]);
    let mut round = judged(&at);
    let mut ledger = Ledger::default();
    let mut batch = Batch::forward(&ledger);
    batch.offer(&at, "spelling_step", &Unit::one(d.clone()));
    round.record(batch);
    ledger.history.push((unit.deltas.clone(), Decision::Proposed));
    let control = protocol::ImageId { plan: [5; 32], overlay: [6; 32], declared: [7; 32] };
    ledger.history.push((
        unit.deltas.clone(),
        Decision::Refuted { control, readers: BTreeSet::from([[1; 32]]) },
    ));
    let mut batch = Batch::forward(&ledger);
    batch.blocked(&at, "spelling_step", &ledger, &d);
    round.record(batch);
    let rows = round.rows(&ledger.history, &[], &mut BTreeMap::new());
    let repairs = rows[0].get("repairs").unwrap().as_array().unwrap();
    assert_eq!(repairs[0].get("unit"), Some(&unit_id(&unit.deltas)));
    assert_eq!(repairs[1].get("prior_unit"), repairs[0].get("unit"));
    assert_eq!(repairs[1].get("reason").unwrap().as_str(), Some("already_refuted"));
}

#[test]
fn wp556_illegal_import_retains_the_non_ready_reason_and_language_cause() {
    let at = site(b"/gen.inc", 12, 16);
    let mut table = Physical::default();
    table
        .alias_skips
        .entry(b"/gen.inc".to_vec())
        .or_default()
        .entry((12, 16))
        .or_default()
        .insert("declarator_id".into());
    let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([Digest([3; 32])]);
    let mut ladders = Ladders::default();
    let kind = "old_spelling_alias";
    let picked = Trials::default().choose(
        Context { table: &table, rule: &rule },
        &mut ladders,
        &at,
        &AliasCuts::default(),
        true,
        movers.clone(),
        &movers,
        &BTreeSet::new(),
        1,
        false,
        Some(kind),
    );
    assert!(matches!(&picked, Selection::Deferred(_)));
    let skip = proposals::selected(picked, kind).err().unwrap();
    assert!(ladders.sites.is_empty());
    let mut batch = Batch::forward(&Ledger::default());
    batch.skip(&at, kind, skip);
    let mut round = judged(&at);
    round.record(batch);
    let rows = round.rows(&[], &[], &mut BTreeMap::new());
    let [reply] = rows[0].get("repairs").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(reply.get("reason").and_then(Value::as_str), Some("no_uneditable_old_name"));
    assert_eq!(reply.get("cause").and_then(Value::as_str), Some("declarator_id"));
    assert!(reply.get("unit").is_none());
}

#[test]
fn wp556_a_late_trial_and_retry_keep_the_rejected_reader_and_unlocated_rows() {
    // A diagnostic without a range must not disappear behind a located row
    // for the same reader, or on a trial that never becomes the control.
    let at = site(b"/gen.inc", 12, 16);
    let id = [7; 32];
    let mut report = Report::default();
    let reader = protocol::Reader {
        rows: BTreeSet::from([[1; 32], [2; 32]]),
        untargeted: BTreeSet::from([[2; 32]]),
        ..protocol::Reader::default()
    };
    let accepted = protocol::Reader { accepted: true, ..protocol::Reader::default() };
    let requests = BTreeMap::from([(
        at.clone(),
        BTreeMap::from([(id, BTreeSet::from([[1; 32]])), ([8; 32], BTreeSet::from([[3; 32]]))]),
    )]);
    let readers = BTreeMap::from([(id, reader), ([8; 32], accepted)]);
    for (round, retry, why) in [(2, false, "not_control"), (3, true, "reader_retry")] {
        report.observe(round, &readers, &requests, &blame::Round::default(), retry);
        let mut counts = BTreeMap::new();
        let rows = report.rounds[&round].rows(&[], &[], &mut counts);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.get("reader") == Some(&Value::Str(Digest(id).to_string()))));
        assert_eq!(rows[0].get("site"), Some(&blame::location(&at)));
        assert_eq!(rows[1].get("site"), Some(&Value::Null));
        assert_eq!(rows[1].get("unlocated_rows"), Some(&json_u64(1)));
        assert_eq!(
            counts,
            BTreeMap::from([(why.to_owned(), 1), ("no_recorded_rejected_range".to_owned(), 1)])
        );
    }
}
