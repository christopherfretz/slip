use super::*;

fn wrapped() -> (Projection, Physical) {
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.trials.pending[&MOVING].0.get("repair").unwrap().as_str(), Some("wrap"));
    assert!(p.trials.preserves(&site(FILE, 10, 16), &MOVING));
    (p, table)
}

#[test]
fn wp468_pending_wrap_covers_a_definition_only_inside_its_cut() {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let live = BTreeSet::from([MOVING, OTHER]);
    // The tag at 42 wraps [25, 51). A second failure can concern a
    // replacement list between the same two cuts or just beyond them.
    for (lo, covered) in [(44, true), (52, false)] {
        let (mut p, mut table) = shared_opening();
        let body = site(FILE, lo, lo + 6);
        let Site::Range(range) = &body else { unreachable!() };
        let mut definition = slip_reduce::fold::Body::default();
        definition.subjects.insert(MOVING);
        table.bodies.sites.insert(range.clone(), definition);
        let mut pass = Sweep::default();
        pass.readers.insert(FILE.to_vec(), MOVING);
        pass.bodies(&table, b"acme", |_| false).unwrap();
        let group = pass.finish(&Offers::default(), &ContestTally::default()).ladders;
        p.ladders.bodies.extend(group.bodies);
        p.ladders.sites.extend(group.sites);
        p.ladders.units.extend(group.units);
        let failed =
            BTreeMap::from([(site(FILE, 42, 43), "diagnostic"), (body.clone(), "binding")]);
        assert!(p.step(&failed, 1, false, &live, Some(Context { table: &table, rule: &rule })));
        assert_eq!(p.ladders.sites[&body].number(), 0);
        let [wrap, second] = p.trials.records.as_slice() else { panic!() };
        assert_eq!(wrap.get("kind").unwrap().as_str(), Some("wrap"));
        assert_eq!(p.trials.pending.contains_key(&MOVING), covered);
        if covered {
            assert_eq!(second.get("kind").unwrap().as_str(), Some("no_subject"));
            assert!(p.evidence.is_empty());
        } else {
            assert_eq!(second.get("kind").unwrap().as_str(), Some("macro_body"));
            assert_eq!(p.evidence[0].get("repair").unwrap().as_str(), Some("macro_body"));
        }
    }
}

#[test]
fn wp466_abandoned_pass_removes_the_live_wrap_from_the_final_ledger() {
    let (p, table) = wrapped();
    let gate = publication::Verdict { verify_round: 2, ..Default::default() };
    let result = p.finish(
        None,
        "verify_rejected",
        Counts::default(),
        Some(2),
        (Some(gate), Vec::new()),
        &table,
        &BTreeSet::from([MOVING, OTHER]),
        BTreeMap::new(),
        0,
        1,
    );
    assert!(result.winner.is_none());
    let rows = |name| result.report.get(name).unwrap().as_array().unwrap();
    assert!(rows("sites").iter().all(|s| s.get("rung") == Some(&json_u64(0))));
    assert_eq!(rows("repairs")[0].get("kind").unwrap().as_str(), Some("wrap"));
    assert_eq!(result.pins, BTreeSet::from([MOVING]));
    let [pin] = rows("pins") else { panic!("{:?}", result.report) };
    assert_eq!(pin.get("key"), Some(&Value::Str(MOVING.to_string())));
    // Abandonment credits the proposed opening that was reset.
    assert_eq!(pin.get("classes"), Some(&Value::Array(vec![Value::Str("proposed".into())])));
    assert_eq!(pin.get("repair").unwrap().as_str(), Some("abandoned"));
    assert_eq!(pin.get("reason").unwrap().as_str(), Some("verify_rejected"));
    assert_eq!(pin.get("verify_round"), Some(&json_u64(2)));
    assert_eq!(
        result.explain,
        format!("adopted\t{MOVING}\tjudge\t2\tverify_rejected\t/src/n.cpp+10..16\tabandoned\n")
    );
}

#[test]
fn wp466_refutation_in_another_file_or_after_the_close_keeps_the_wrap() {
    for at in [site(b"/src/other.cpp", 42, 43), site(FILE, 120, 126)] {
        let (mut p, _) = wrapped();
        let mut failed = BTreeMap::from([(at.clone(), "binding")]);
        assert!(!p.trials.rejected_trials(&mut p.ladders, &mut failed, &mut p.pins), "{at:?}");
        assert_eq!(failed, BTreeMap::from([(at, "binding")]));
        assert!(p.trials.preserves(&site(FILE, 10, 16), &MOVING));
        assert!(p.pins.contains(&MOVING));
        assert!(p.trials.pending.contains_key(&MOVING));
    }
}

#[test]
fn wp466_settled_wrap_pin_credits_the_repair_that_restored_the_opening() {
    let (mut p, table) = wrapped();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
    assert!(p.step(&failed, 2, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 0);
    assert!(p.ladders.sites.iter().all(|(s, l)| !matches!(s, Site::Insert(_)) || l.number() == 0));
    assert_eq!(p.pins, movers);
    assert!(p.trials.pending.is_empty());
    assert_eq!(p.evidence.len(), movers.len());
    assert_eq!(p.explain.lines().count(), movers.len());
    for key in movers {
        let pin =
            p.evidence.iter().find(|r| r.get("key") == Some(&Value::Str(key.to_string()))).unwrap();
        assert_eq!(pin.get("repair").unwrap().as_str(), Some("hard_pin"));
        assert_eq!(pin.get("verify_round"), Some(&json_u64(2)));
        assert_eq!(pin.get("reason").unwrap().as_str(), Some("binding"));
        assert_eq!(pin.get("classes"), Some(&Value::Array(vec![Value::Str("unedited".into())])));
        assert_eq!(pin.get("lo"), Some(&json_u64(60)));
        assert_eq!(pin.get("hi"), Some(&json_u64(61)));
        assert!(p.explain.contains(&format!(
            "adopted\t{key}\tjudge\t2\tbinding\t/src/n.cpp+60..61\thard_pin\n"
        )));
    }
}

/// A refutation outside the opening can still restore it by pinning
/// another member. An unrelated hard pin in the same round gets no credit.
#[test]
fn wp466_co_location_settles_only_its_own_opening() {
    let (mut p, mut table) = wrapped();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER, HELD]);
    let mut proposals = Proposals::default();
    proposals.observe(site(FILE, 140, 141), &[OTHER], Reason::None);
    proposals.observe(site(FILE, 150, 151), &[HELD], Reason::None);
    p.ladders.sites.extend(proposals.reduce(|_, _| Base { rank: 0, start: true }).sites);
    table.lookups.entry(FILE.to_vec()).or_default().insert(
        140,
        vec![HoldRow {
            class: HoldClass::HDep,
            site: 140,
            holder: Some(UnitRef::Keyed(OTHER)),
            routes: vec![HoldRoute { found: UnitRef::Keyed(MOVING), kind: RouteKind::OrdNs }],
        }],
    );
    let mut failed =
        BTreeMap::from([(site(FILE, 140, 141), "binding"), (site(FILE, 150, 151), "diagnostic")]);
    assert!(!p.trials.rejected_trials(&mut p.ladders, &mut failed, &mut p.pins));
    assert!(p.step(&failed, 2, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.pins, movers);
    assert_eq!(p.evidence.len(), movers.len());
    for key in movers {
        let pin =
            p.evidence.iter().find(|r| r.get("key") == Some(&Value::Str(key.to_string()))).unwrap();
        let (repair, lo) = if key == HELD { ("hard_pin", 150) } else { ("co_location", 140) };
        assert_eq!(pin.get("repair").unwrap().as_str(), Some(repair));
        assert_eq!(pin.get("lo"), Some(&json_u64(lo)));
    }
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
        Arc::make_mut(&mut p.ladders.sites.get_mut(&opening).unwrap().subjects).insert(HELD);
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
        p.ladders.sites.get_mut(&at).unwrap().subjects = subjects.into();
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
    use crate::verify_diagnostics::{Diagnostic, Kind, Site as Point, UnitEvidence};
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
        p.attribute(&verdict, &overlay, &BTreeMap::new(), &mut failures);
        assert_eq!(failures.contains_key(&origin), hits);
    }
    // WP-553. A changed skipped-group input is a separate source of
    // points. Its own post position must be within this trial.
    for (lo, hits) in [(9, false), (10, true), (128, true), (129, false)] {
        use crate::migrate_run::issues::{Issue, Source};
        let mut verdict = publication::Verdict::default();
        let source = Source::Pending { file: 0, lo, hi: lo + 1 };
        verdict.issues.push(Issue::new("ownership_pending", source, vec![]));
        let mut failures = BTreeMap::new();
        p.attribute(&verdict, &overlay, &BTreeMap::new(), &mut failures);
        assert_eq!(failures.contains_key(&origin), hits, "{lo}");
    }
    // WP-465 stores diagnostic coordinates separately from the ordinary
    // publication points. Only this rejected reader's current post image counts.
    for (reader, kind, digest, size, hits) in [
        (HELD, Kind::Caret, OTHER, 188, true),
        (HELD, Kind::Caret, MOVING, 188, false),
        (HELD, Kind::Caret, OTHER, 187, false),
        (HELD, Kind::Note, OTHER, 188, false),
        (OTHER, Kind::Caret, OTHER, 188, false),
    ] {
        let mut verdict = publication::Verdict::default();
        verdict.rejected.entry(HELD).or_default();
        let point = Point {
            file: slip_model::FileRef { path: FILE.to_vec(), size, content: digest },
            lo: 124,
            hi: 124,
            kind,
        };
        let evidence = UnitEvidence {
            openings: BTreeMap::new(),
            declared: Vec::new(),
            cut_short: false,
            diagnostics: vec![Diagnostic {
                id: String::new(),
                message: String::new(),
                sites: vec![point],
            }],
        };
        let mut failures = BTreeMap::new();
        p.attribute(&verdict, &overlay, &BTreeMap::from([(reader, evidence)]), &mut failures);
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
        p.attribute(&publication::Verdict::default(), &image, &BTreeMap::new(), &mut failures);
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
    let verdict = publication::Verdict { verify_round: 2, ..Default::default() };
    assert!(p.withdraw(&[], &verdict, &table, &movers, 1, slots));
    assert!(p.trials.pending.is_empty());
    assert!(p.pins.contains(&MOVING));
    assert!(p.ladders.sites.values().all(|l| l.number() == 0));
    let [pin] = p.evidence.as_slice() else { panic!("{:?}", p.evidence) };
    assert_eq!(pin.get("key"), Some(&Value::Str(MOVING.to_string())));
    assert_eq!(pin.get("repair").unwrap().as_str(), Some("withdrawal"));
    assert_eq!(pin.get("verify_round"), Some(&json_u64(2)));
    assert_eq!(
        p.explain,
        format!("adopted\t{MOVING}\tjudge\t2\topening\t/src/n.cpp+10..16\twithdrawal\n")
    );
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

/// A renamed opening covers MOVING only if the two exact insertions from
/// this trial survived reduction and landed in the corresponding image.
#[test]
fn wp489_wrap_census_requires_both_original_cuts_in_the_winning_image() {
    use slip_model::edits::{Piece, Side, TokenRange, tiers};
    use slip_model::editset::InsertEdit;
    use slip_model::overlay::OverlaySpan;

    type Break = fn(&mut EditSet, &mut Overlay);
    let (p, _) = wrapped();
    let mut set = publication::tests::golden_set();
    let mut image = publication::tests::image(&set);
    set.edits.clear();
    set.files = vec![slip_model::FileRef { path: FILE.to_vec(), size: 150, content: MOVING }];
    let insert = |at, side, lo, hi, ns| InsertEdit {
        file: 0,
        at,
        side,
        rank: 1,
        token: TokenRange { lo, hi },
        pieces: vec![Piece::Literal(format!("}} namespace {ns} {{ ").into_bytes())],
        subjects: vec![MOVING],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![],
    };
    set.insertions.edits =
        vec![insert(25, Side::Before, 25, 28, "legacy"), insert(51, Side::After, 50, 51, "acme")];
    let file = &mut image.files[0];
    file.path = FILE.to_vec();
    file.pre = Content { size: 150, content: MOVING };
    file.post = Content { size: 190, content: HELD };
    file.spans = vec![
        OverlaySpan { pre_lo: 25, pre_hi: 25, post_lo: 25, post_hi: 46 },
        OverlaySpan { pre_lo: 51, pre_hi: 51, post_lo: 72, post_hi: 91 },
    ];
    let held = |set: &EditSet, image: &Overlay| p.trials.wrapped_in(set, image);
    assert_eq!(held(&set, &image), BTreeSet::from([MOVING]));

    // A run joined to a neighbouring replacement may enclose the cut.
    let mut joined = image.clone();
    joined.files[0].spans[0].pre_lo -= 1;
    joined.files[0].spans[0].pre_hi += 1;
    assert_eq!(held(&set, &joined), BTreeSet::from([MOVING]));

    let twins: &[(&str, Break)] = &[
        ("one cut", |s, _| {
            s.insertions.edits.pop();
        }),
        ("another source", |s, _| s.files[0].path.push(b'x')),
        ("size", |s, _| s.files[0].size += 1),
        ("digest", |s, _| s.files[0].content = OTHER),
        ("offset", |s, _| s.insertions.edits[1].at += 1),
        ("side", |s, _| s.insertions.edits[1].side = Side::Before),
        ("rank", |s, _| s.insertions.edits[1].rank += 1),
        ("anchor", |s, _| s.insertions.edits[1].token.lo -= 1),
        ("subject", |s, _| s.insertions.edits[1].subjects = vec![OTHER]),
        ("text", |s, _| s.insertions.edits[1].pieces = vec![Piece::Literal(b"other".to_vec())]),
        ("another image", |_, i| i.files[0].path.push(b'x')),
        ("unchanged", |_, i| i.files[0].post = i.files[0].pre),
        ("no landing", |_, i| {
            i.files[0].spans.pop();
        }),
        ("to the right", |_, i| {
            i.files[0].spans[1].pre_lo += 1;
            i.files[0].spans[1].pre_hi += 1;
        }),
        ("to the left", |_, i| {
            i.files[0].spans[1].pre_lo -= 1;
            i.files[0].spans[1].pre_hi -= 1;
        }),
        ("short", |_, i| i.files[0].spans[1].post_hi -= 1),
    ];
    for (why, change) in twins {
        let (mut s, mut i) = (set.clone(), image.clone());
        change(&mut s, &mut i);
        assert!(held(&s, &i).is_empty(), "{why}");
    }
}

/// The pending class and the out-of-line definition share a subject, but
/// the cut in the class file can only cover diagnostics in that file.
#[test]
fn wp489_same_round_wrap_cannot_cover_a_member_in_another_file() {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    for (path, expected) in [(FILE, "no_subject"), (b"/src/m.cpp", "hard_pin")] {
        let (mut p, table) = wrapped();
        // The first diagnostic at 42..43 installed the cut at 28..50.
        // Change only the path of the second diagnostic inside those offsets.
        let result = p.trials.choose(
            Context { table: &table, rule: &rule },
            &mut p.ladders,
            &site(path, 44, 45),
            true,
            BTreeSet::from([MOVING]),
            &movers,
            &p.pins,
            1,
        );
        assert_eq!(result.kind, expected, "{path:?}");
        let row = &p.trials.records[1];
        assert_eq!(row.get("verify_round"), Some(&json_u64(1)));
        let skipped = row.get("skipped").unwrap().as_array().unwrap();
        let reason = skipped[0].get("reason").unwrap().as_str();
        if path == FILE {
            assert!(result.keys.is_empty());
            assert_eq!(reason, Some("covered_by_same_round_wrap"));
        } else {
            assert_eq!(result.keys, BTreeSet::from([MOVING]));
            assert_eq!(reason, Some("no_single_moving_declaration_or_free_cut"));
        }
    }
}

#[test]
fn wp466_only_a_live_unpinned_mover_can_start_a_wrap() {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    for (live, pinned, expected) in
        [(true, false, true), (false, false, false), (true, true, false)]
    {
        let (mut p, table) = shared_opening();
        let set = |yes: bool| yes.then_some(MOVING).into_iter().collect();
        let result = p.trials.choose(
            Context { table: &table, rule: &rule },
            &mut p.ladders,
            &site(FILE, 42, 43),
            true,
            set(true),
            &set(live),
            &set(pinned),
            1,
        );
        assert_eq!(result.kind == "wrap", expected);
    }
}

#[test]
fn wp466_only_the_pending_cut_in_the_same_judgment_covers_a_second_site() {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    for (path, lo, round, pending, second_wrap, key, covered) in [
        (FILE, 30, 1, true, false, MOVING, true),
        (FILE, 60, 1, true, false, MOVING, false),
        (FILE, 30, 2, true, false, MOVING, false),
        (FILE, 30, 1, false, false, MOVING, false),
        (FILE, 30, 1, true, false, OTHER, false),
        // HELD is pending under a second wrap made in the same round, outside
        // this wrap's closed set: must not be covered (kills X6).
        (FILE, 30, 1, true, true, HELD, false),
        // Same offset inside FILE's cut, but in a different file: must not be
        // covered (kills X8).
        (b"/src/other.cpp".as_slice(), 30, 1, true, false, MOVING, false),
    ] {
        let (mut p, mut table) = wrapped();
        if second_wrap {
            table.declarations.entry(FILE.to_vec()).or_default().push(Written {
                lo: 225,
                hi: 251,
                keys: BTreeSet::from([HELD]),
                root_name: Some((210, 216)),
                root_close: Some((290, 291)),
            });
            table.anchors.entry(FILE.to_vec()).or_default().insert((225, 251), Some((228, 250)));
            let mut extra = Proposals::default();
            extra.add(Proposal {
                site: site(FILE, 210, 216),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![HELD, OTHER],
                unit: vec![],
            });
            extra.observe(site(FILE, 242, 243), &[HELD], Reason::TagDeclares);
            p.ladders
                .sites
                .extend(extra.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
            let failed_held = BTreeMap::from([(site(FILE, 242, 243), "diagnostic")]);
            assert!(p.step(
                &failed_held,
                1,
                false,
                &BTreeSet::from([MOVING, OTHER, HELD]),
                Some(Context { table: &table, rule: &rule }),
            ));
            assert!(p.trials.pending.contains_key(&MOVING));
            assert!(p.trials.pending.contains_key(&HELD));
        }
        if !pending {
            p.trials.pending.clear();
        }
        let at = site(path, lo, lo + 1);
        let mut offers = Proposals::default();
        offers.observe(at.clone(), &[key], Reason::None);
        p.ladders.sites.extend(offers.reduce(|_, _| Base { rank: 0, start: true }).sites);
        let result = p.trials.choose(
            Context { table: &table, rule: &rule },
            &mut p.ladders,
            &at,
            true,
            BTreeSet::from([key]),
            &BTreeSet::from([MOVING, OTHER, HELD]),
            &p.pins,
            round,
        );
        assert_eq!(
            result.keys.is_empty(),
            covered,
            "{} {lo} {round} {pending} {second_wrap} {key}",
            String::from_utf8_lossy(path)
        );
    }
}

#[test]
fn wp466_only_settled_pins_seed_later_identity_closure() {
    let (mut p, mut table) = wrapped();
    // A subsequent physical inventory ties another mover to the trial
    // subject. It must not acquire a durable pin from a tentative cut.
    table.tie(MOVING, HELD);
    let live = BTreeSet::from([MOVING, OTHER, HELD]);
    p.hold_ties(&table, &live, 2);
    assert_eq!(p.pins, BTreeSet::from([MOVING]));
    assert!(p.evidence.is_empty());
    p.trials.pending.remove(&MOVING);
    p.hold_ties(&table, &live, 3);
    assert_eq!(p.pins, BTreeSet::from([MOVING, HELD]));
    assert_eq!(p.evidence.len(), 1);
    assert_eq!(p.evidence[0].get("verify_round"), Some(&json_u64(3)));
}

#[test]
fn wp466_a_guarded_member_alone_does_not_reset_a_shared_opening() {
    for root in [MOVING, OTHER] {
        let (mut p, table) = wrapped();
        let opening = site(FILE, 10, 16);
        p.survey.openings.insert(opening.clone());
        let before = p.ladders.sites[&opening].number();
        let live = BTreeSet::from([MOVING, OTHER]);
        p.close_writes(&BTreeMap::new(), &table, &live, BTreeSet::from([root]));
        assert_eq!(p.ladders.sites[&opening].number(), if root == MOVING { before } else { 0 });
    }
}

#[test]
fn wp465_only_shared_holds_retain_pin_evidence_after_a_reset() {
    let [neighbour, withdrawn, live] = [4, 5, 6].map(|n| Digest([n; 32]));
    let movers = BTreeSet::from([MOVING, OTHER, HELD, neighbour, withdrawn, live]);
    let first = site(FILE, 120, 126);
    // This opening sorts before the direct hit and needs another turn of
    // the closure. Its only link to MOVING is the shared subject OTHER.
    let second = site(FILE, 10, 16);
    let untouched = site(FILE, 140, 146);
    let mut offers = Proposals::default();
    for (at, subjects) in
        [(&first, vec![MOVING, OTHER]), (&second, vec![OTHER, neighbour]), (&untouched, vec![live])]
    {
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![
                (0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())])),
                (2, Rung::replace(vec![Piece::Literal(b"acme_v2".to_vec())])),
            ],
            subjects,
            unit: vec![],
        });
    }
    let ordinary = site(FILE, 4, 5);
    offers.observe(ordinary.clone(), &[HELD, withdrawn, live, OTHER], Reason::Pasted);
    let mut p = Projection {
        ladders: offers.reduce(|_, _| Base { rank: 1, start: false }),
        ..Projection::default()
    };
    p.survey.openings.extend([first.clone(), second.clone()]);
    p.withdrawal.entities.insert(withdrawn);
    p.pins.insert(MOVING);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let table = Physical::default();
    p.undo_pinned(
        1,
        &BTreeMap::new(),
        BTreeMap::new(),
        Some(Context { table: &table, rule: &rule }),
        &movers,
    );
    assert_eq!(p.pins, BTreeSet::from([MOVING]));
    assert_eq!(p.ladders.sites[&untouched].number(), 1);
    assert_eq!(p.held.keys().copied().collect::<Vec<_>>(), [OTHER, neighbour]);
    let check = |p: &mut Projection, expected: &[Digest]| {
        let held = p.base_only(&movers, &BTreeMap::new(), &table);
        assert_eq!(held.len(), 1 + expected.len());
        assert_eq!(held[&HELD].site, ordinary);
        assert_eq!(held[&HELD].pin, None);
        assert_eq!(held[&HELD].reason, "pasted");
        assert_eq!(shared_writes(&held).collect::<Vec<_>>(), expected);
        let json = p.report(2, None, &held);
        let rows = json.get("shared_writes").unwrap().as_array().unwrap();
        assert_eq!(rows, expected.iter().map(|k| Value::Str(k.to_string())).collect::<Vec<_>>());
        for &key in expected {
            assert_eq!(held[&key].pin, Some(MOVING));
            assert_eq!(held[&key].reason, "shared_write");
            assert_eq!(&held[&key].site, if key == OTHER { &first } else { &second });
        }
    };
    check(&mut p, &[OTHER, neighbour]);
    // The other opening and the independent observation are still at
    // base. Neither can keep a reselected subject in the final record.
    assert!(p.ladders.advance(&second));
    // When the first site is a recorded declaration left untouched,
    // the second write only releases the neighbour.
    let stayed = BTreeMap::from([(OTHER, first.clone())]);
    let held = p.base_only(&movers, &stayed, &table);
    assert_eq!(shared_writes(&held).collect::<Vec<_>>(), [OTHER]);
    assert_eq!(held[&OTHER].site, first);
    assert_eq!(held[&OTHER].pin, Some(MOVING));
    assert_eq!(p.held[&OTHER].pin, Some(MOVING));
    check(&mut p, &[]);
    assert!(p.held.is_empty());
}

fn wrapped_unit(sibling_key: Digest) -> (Projection, Physical) {
    let (_, table) = shared_opening();
    let mut pass = Sweep::default();
    let sibling = site(FILE, 140, 146);
    for (lo, subjects, unit) in [
        (10, vec![MOVING, OTHER], vec![sibling.clone()]),
        (140, vec![sibling_key], vec![]),
        (120, vec![OTHER], vec![]),
    ] {
        pass.proposals.add(Proposal {
            site: site(FILE, lo, lo + 6),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects,
            unit,
        });
    }
    pass.proposals.observe(site(FILE, 42, 43), &[MOVING], Reason::TagDeclares);
    pass.proposals.observe(site(FILE, 150, 151), &[sibling_key], Reason::None);
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    let opening = site(FILE, 10, 16);
    let unit = p.ladders.sites[&opening].unit.expect("atomic opening");
    assert_eq!(p.ladders.sites[&sibling].unit, Some(unit));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER, sibling_key]);
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.trials.pending[&MOVING].0.get("repair").unwrap().as_str(), Some("wrap"));
    assert_eq!(p.ladders.sites[&opening].number(), 1);
    assert_eq!(p.ladders.sites[&sibling].number(), 1);
    (p, table)
}

/// WP-466, repair order. The only refutation is outside the unit. It
/// pins the sibling's key, absent from the opening itself. Undoing the
/// sibling returns the entire unit to base and settles the pending wrap.
#[test]
fn wp466_outside_pin_restoring_an_atomic_opening_gets_the_credit() {
    let (mut p, table) = wrapped_unit(HELD);
    let opening = site(FILE, 10, 16);
    let sibling = site(FILE, 140, 146);
    let outside = site(FILE, 150, 151);
    assert!(p.ladders.sites[&outside].unit.is_none());
    assert!(!p.ladders.sites[&opening].subjects.contains(&HELD));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER, HELD]);
    let failed = BTreeMap::from([(outside, "binding")]);
    assert!(p.step(&failed, 2, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.ladders.sites[&opening].number(), 0);
    assert_eq!(p.ladders.sites[&sibling].number(), 0);
    assert!(p.trials.pending.is_empty());
    assert_eq!(p.pins, BTreeSet::from([MOVING, HELD]));
    let pin = p
        .evidence
        .iter()
        .find(|r| r.get("key") == Some(&Value::Str(MOVING.to_string())))
        .expect("settled wrap pin");
    assert_eq!(pin.get("repair").unwrap().as_str(), Some("hard_pin"));
    assert_eq!(pin.get("reason").unwrap().as_str(), Some("binding"));
    assert_eq!(pin.get("verify_round"), Some(&json_u64(2)));
    assert_eq!(pin.get("lo"), Some(&json_u64(150)));
    assert_eq!(pin.get("hi"), Some(&json_u64(151)));
}

/// The sibling and the opening are in one atomic unit. Co-location
/// restores the opening before `undo_pinned` can see it as affected.
/// The pending wrap must credit the sibling's repair.
#[test]
fn wp466_unit_repair_that_restores_a_wrapped_opening_gets_the_credit() {
    let (mut p, mut table) = wrapped_unit(OTHER);
    let opening = site(FILE, 10, 16);
    let sibling = site(FILE, 140, 146);
    table.lookups.entry(FILE.to_vec()).or_default().insert(
        140,
        vec![HoldRow {
            class: HoldClass::HDep,
            site: 140,
            holder: Some(UnitRef::Keyed(OTHER)),
            routes: vec![HoldRoute { found: UnitRef::Keyed(MOVING), kind: RouteKind::OrdNs }],
        }],
    );
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([(sibling.clone(), "binding")]);
    assert!(p.step(&failed, 2, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.ladders.sites[&opening].number(), 0);
    assert_eq!(p.ladders.sites[&sibling].number(), 0);
    assert!(p.trials.pending.is_empty());
    let pin = p
        .evidence
        .iter()
        .find(|r| r.get("key") == Some(&Value::Str(MOVING.to_string())))
        .expect("settled wrap pin");
    assert_eq!(pin.get("repair").unwrap().as_str(), Some("co_location"));
    assert_eq!(pin.get("reason").unwrap().as_str(), Some("binding"));
    assert_eq!(pin.get("verify_round"), Some(&json_u64(2)));
    assert_eq!(pin.get("lo"), Some(&json_u64(140)));
    assert_eq!(pin.get("hi"), Some(&json_u64(146)));
}

/// Only the outer row has guards. Processing the shorter row first
/// would look for an insertion point that the wrap never needs.
#[test]
fn wp466_contained_row_with_the_same_start_needs_no_guards() {
    use slip_model::edits::TokenRange;

    let (_, mut table) = shared_opening();
    table.declarations.get_mut(FILE).unwrap().push(Written {
        lo: 25,
        hi: 40,
        keys: BTreeSet::from([MOVING]),
        root_name: Some((10, 16)),
        root_close: Some((90, 91)),
    });
    let row = table.declarations[FILE][0].clone();
    assert!(!table.anchors[FILE].contains_key(&(25, 40)));
    assert_eq!(
        table.wrap_runs(FILE, &row, &row.keys),
        Some(vec![[TokenRange { lo: 25, hi: 28 }, TokenRange { lo: 50, hi: 51 }]])
    );
}
