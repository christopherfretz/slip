use super::*;

/// Returning the opening to base retains the pin without crediting
/// the removed wrap in the pin ledger.
#[test]
fn wp466_settled_wrap_drops_the_pending_record() {
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Some(Context { table: &table, rule: &rule });
    let movers = BTreeSet::from([MOVING, OTHER]);
    let opening = site(FILE, 10, 16);
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, cx));
    let failed = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
    assert!(p.step(&failed, 2, false, &movers, cx));
    assert_eq!(p.ladders.sites[&opening].number(), 0);
    assert!(p.ladders.sites.iter().all(|(s, l)| !matches!(s, Site::Insert(_)) || l.number() == 0));
    assert!(p.pins.contains(&MOVING));
    assert!(!p.trials.pending.contains_key(&MOVING));
}

/// Two live wraps close over the same key (a declaration and the definition
/// of one class in two openings). Withdrawing one must keep the pin that the
/// other live wrap still needs.
#[test]
fn wp466_withdrawn_wrap_keeps_a_pin_another_live_wrap_needs() {
    let mut table = Physical::default();
    let mut rows = Vec::new();
    let mut anchors = BTreeMap::new();
    for base in [0u64, 200] {
        rows.push(Written {
            lo: base + 25,
            hi: base + 51,
            keys: BTreeSet::from([MOVING]),
            root_name: Some((base + 10, base + 16)),
            root_close: Some((base + 90, base + 91)),
        });
        anchors.insert((base + 25, base + 51), Some((base + 28, base + 50)));
    }
    table.declarations.insert(FILE.to_vec(), rows);
    table.anchors.insert(FILE.to_vec(), anchors);
    let mut pass = Sweep::default();
    for lo in [10, 210] {
        pass.proposals.add(Proposal {
            site: site(FILE, lo, lo + 6),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![MOVING],
            unit: vec![],
        });
    }
    pass.proposals.observe(site(FILE, 42, 43), &[MOVING], Reason::TagDeclares);
    pass.proposals.observe(site(FILE, 242, 243), &[MOVING], Reason::TagDeclares);
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Some(Context { table: &table, rule: &rule });
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed =
        BTreeMap::from([(site(FILE, 42, 43), "diagnostic"), (site(FILE, 242, 243), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, cx));
    assert_eq!(p.trials.records.len(), 2);
    assert!(p.trials.records.iter().all(|r| r.get("kind").unwrap().as_str() == Some("wrap")));
    assert_eq!(p.pins, BTreeSet::from([MOVING]));
    assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 1);
    assert_eq!(p.ladders.sites[&site(FILE, 210, 216)].number(), 1);
    // Refute only the first wrap's halves.
    let mut rejected: BTreeMap<_, _> = p
        .ladders
        .sites
        .iter()
        .filter(|(s, l)| matches!(s, Site::Insert(i) if i.at < 100) && l.number() == 1)
        .map(|(s, _)| (s.clone(), "diagnostic"))
        .collect();
    assert_eq!(rejected.len(), 2);
    assert!(p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
    assert!(p.pins.contains(&MOVING), "the second live wrap's pin was dropped");
    assert!(p.trials.pending.contains_key(&MOVING));
    assert!(p.trials.preserves(&site(FILE, 210, 216), &MOVING));
}

#[test]
fn wp466_wrap_must_also_cover_physical_dependants_in_the_opening() {
    for (lo, expected) in [(30, "wrap"), (62, "hard_pin"), (123, "wrap")] {
        let (mut p, mut table) = shared_opening();
        table.tie(MOVING, HELD);
        let opening = site(FILE, 10, 16);
        p.ladders.sites.get_mut(&opening).unwrap().subjects.insert(HELD);
        table.declarations.get_mut(FILE).unwrap().push(Written {
            lo,
            hi: lo + 4,
            keys: BTreeSet::from([HELD]),
            root_name: None,
            root_close: None,
        });
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
        assert!(p.step(
            &failed,
            1,
            false,
            &BTreeSet::from([MOVING, HELD, OTHER]),
            Some(Context { table: &table, rule: &rule })
        ));
        assert_eq!(p.trials.records[0].get("kind").unwrap().as_str(), Some(expected));
        assert_eq!(p.pins, BTreeSet::from([MOVING, HELD]));
        assert_eq!(p.ladders.sites[&opening].number() != 0, expected == "wrap");
    }
}

#[test]
fn wp466_wrap_retries_its_origin_for_any_refutation_in_the_opening() {
    for subjects in [BTreeSet::new(), BTreeSet::from([OTHER])] {
        let (mut p, table) = shared_opening();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Some(Context { table: &table, rule: &rule });
        let movers = BTreeSet::from([MOVING, OTHER]);
        let origin = site(FILE, 42, 43);
        assert!(p.step(&BTreeMap::from([(origin.clone(), "diagnostic")]), 1, false, &movers, cx));
        let at = site(FILE, 60, 61);
        p.ladders.sites.get_mut(&at).unwrap().subjects = subjects;
        let mut rejected = BTreeMap::from([(at, "binding")]);
        assert!(p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
        assert!(p.pins.is_empty() && p.trials.pending.is_empty());
        assert_eq!(rejected[&origin], "repair");
        assert!(
            p.ladders.sites.iter().all(|(s, l)| !matches!(s, Site::Insert(_)) || l.number() == 0)
        );
        assert!(p.step(&rejected, 2, false, &movers, cx));
        assert_eq!(p.evidence[0].get("repair").unwrap().as_str(), Some("hard_pin"));
        assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 0);
    }
}

#[test]
fn wp466_wrap_diagnostic_between_sites_uses_the_applied_opening() {
    use slip_model::overlay::OverlaySpan;
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let origin = site(FILE, 42, 43);
    assert!(p.step(
        &BTreeMap::from([(origin.clone(), "diagnostic")]),
        1,
        false,
        &BTreeSet::from([MOVING, OTHER]),
        Some(Context { table: &table, rule: &rule })
    ));
    let pre = Content { size: 150, content: MOVING };
    let post = Content { size: 188, content: OTHER };
    let overlay = Overlay {
        edits: HELD,
        files: vec![OverlayFile {
            path: FILE.to_vec(),
            pre,
            post,
            spans: vec![
                OverlaySpan { pre_lo: 10, pre_hi: 16, post_lo: 10, post_hi: 14 },
                OverlaySpan { pre_lo: 25, pre_hi: 25, post_lo: 23, post_hi: 43 },
                OverlaySpan { pre_lo: 51, pre_hi: 51, post_lo: 69, post_hi: 89 },
            ],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    // The closing brace lands at 128..129. Neither point names a ladder site.
    for (offset, hits) in [(124, true), (129, false)] {
        let mut verdict = publication::Verdict::default();
        verdict.rejected.entry(HELD).or_default().points.push((0, offset));
        let mut failures = BTreeMap::new();
        p.attribute(&verdict, &overlay, &mut failures);
        assert_eq!(failures.contains_key(&origin), hits);
    }
    // A replacement of this brace invalidates the extent, even without a
    // diagnostic. Adjacent insertions and edits to other braces do not.
    for (lo, hi, lost) in [(90, 91, true), (90, 90, false), (91, 91, false), (140, 141, false)] {
        let mut image = overlay.clone();
        let file = &mut image.files[0];
        file.spans.push(OverlaySpan { pre_lo: lo, pre_hi: hi, post_lo: lo + 38, post_hi: lo + 40 });
        file.post.size += 2 - (hi - lo);
        let mut failures = BTreeMap::new();
        p.attribute(&publication::Verdict::default(), &image, &mut failures);
        assert_eq!(failures.contains_key(&origin), lost, "{lo}..{hi}");
    }
}

#[test]
fn wp466_wrap_checks_writers_missing_from_the_block_inventory() {
    let (mut p, mut table) = shared_opening();
    let mut survey = slip_model::wire::Encoder::new();
    survey.count(1).bytes(FILE).uv(62).uv(66).uv(0).uv(0).bool(true).digest(&MOVING).uv(0).uv(0);
    table.add_written(survey.as_bytes()).unwrap();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(
        &failed,
        1,
        false,
        &BTreeSet::from([MOVING, OTHER]),
        Some(Context { table: &table, rule: &rule })
    ));
    assert_eq!(p.trials.records[0].get("kind").unwrap().as_str(), Some("hard_pin"));
}

#[test]
fn wp466_withdrawal_settles_both_halves_before_the_next_judge() {
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, Some(Context { table: &table, rule: &rule })));
    let mut slots = withdraw::Refuted::default();
    slots.keys.insert(OTHER);
    assert!(p.withdraw(&[], &publication::Verdict::default(), &table, &movers, 1, slots));
    assert!(p.trials.pending.is_empty());
    assert!(p.pins.contains(&MOVING));
    assert!(p.ladders.sites.values().all(|l| l.number() == 0));
    let events = p.withdrawal.json();
    let event = &events.get("events").unwrap().as_array().unwrap()[0];
    assert_eq!(event.get("writes"), Some(&json_u64(4)));
}

#[test]
fn wp466_a_cut_never_encloses_another_key() {
    for (lo, hi) in [(24, 26), (30, 31), (25, 51), (50, 55), (20, 57)] {
        let (_, mut table) = shared_opening();
        let row = table.declarations[FILE][0].clone();
        let mut survey = slip_model::wire::Encoder::new();
        survey.count(1).bytes(FILE).uv(lo).uv(hi).uv(0).uv(0).bool(true).digest(&OTHER).uv(0).uv(0);
        table.add_written(survey.as_bytes()).unwrap();
        assert!(table.wrap_runs(FILE, &row, &row.keys).is_none(), "{lo}..{hi}");
    }
}

#[test]
fn wp466_a_shared_span_requires_every_owner_and_agreed_guards() {
    let (_, mut table) = shared_opening();
    let row = &mut table.declarations.get_mut(FILE).unwrap()[0];
    row.keys.insert(HELD);
    let row = row.clone();
    assert!(table.wrap_runs(FILE, &row, &BTreeSet::from([MOVING])).is_none());
    assert_eq!(table.wrap_runs(FILE, &row, &row.keys).unwrap().len(), 1);
    let mut survey = slip_model::wire::Encoder::new();
    survey.count(1).bytes(FILE).uv(25).uv(51).uv(29).uv(50).bool(false);
    table.add_written(survey.as_bytes()).unwrap();
    assert!(table.wrap_runs(FILE, &row, &row.keys).is_none());
    assert_eq!(table.census(&[MOVING], &[]), (0, 0));
}
