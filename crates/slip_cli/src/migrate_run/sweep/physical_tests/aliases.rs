use super::*;
use slip_model::designator::{DesignatorHow, ScopeSeg};
use slip_reduce::fold::DeclarationRoot;

const HEADER: &[u8] = b"/src/decl.h";

// A prior declaration in a header supplies a free anchor. The diagnostic
// is in the definition in FILE, where a wrap can also be offered.
fn fixture() -> (Projection, Physical) {
    let mut p = plan(Reason::None);
    let opening = p.ladders.sites[&site(FILE, 10, 16)].clone();
    p.ladders.sites.insert(site(HEADER, 10, 16), opening);
    let mut table = repairs_at_origin();
    table.lookups.clear();
    table.roots.insert(
        HEADER.to_vec(),
        vec![DeclarationRoot {
            open: 0,
            end: 34,
            sites: BTreeSet::from([(10, 16)]),
            units: BTreeSet::from([MOVING]),
        }],
    );
    table.root_closes.insert(HEADER.to_vec(), BTreeMap::from([(0, (33, 34))]));
    table
        .old_names
        .entry(FILE.to_vec())
        .or_default()
        .insert((42, 43), BTreeSet::from([(MOVING, MOVING)]));
    (p, table)
}

fn trial(p: &mut Projection, table: &Physical, reason: &'static str) -> String {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let failures = BTreeMap::from([(site(FILE, 42, 43), reason)]);
    p.step(&failures, 1, false, &BTreeSet::from([MOVING]), Some(Context { table, rule: &rule }));
    p.trials.records[0].get("kind").unwrap().as_str().unwrap().to_owned()
}

fn alias_skip(p: &Projection) -> &str {
    let skipped = p.trials.records[0].get("skipped").unwrap().as_array().unwrap();
    let alias = &skipped[2];
    assert_eq!(alias.get("kind").unwrap().as_str(), Some("old_spelling_alias"));
    alias.get("reason").unwrap().as_str().unwrap()
}

#[test]
fn wp511_alias_follows_wrap_and_precedes_co_location_and_pin() {
    let (mut p, table) = fixture();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "wrap");
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "old_spelling_alias");
    assert!(p.pins.is_empty());
    assert_eq!(p.trials.alias_slots().len(), 1);
    let (mut p, _) = fixture();
    // A same-name stayer now precludes the alias and supplies a co-location option.
    table.names.insert(HELD, table.names[&MOVING].clone());
    assert_eq!(trial(&mut p, &table, "diagnostic"), "co_location");
    assert_eq!(alias_skip(&p), "same_name_stays");
    let (mut p, _) = fixture();
    table.old_names.clear();
    table.names.remove(&HELD);
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert_eq!(alias_skip(&p), "no_old_name_evidence");
}

#[test]
fn wp511_alias_excludes_anonymous_unnamed_and_non_declared_designators() {
    for how in [
        DesignatorHow::BlockFirst,
        DesignatorHow::FriendFirst,
        DesignatorHow::UsingDecl,
        DesignatorHow::Declared,
    ] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        let name = &mut table.names.get_mut(&MOVING).unwrap().1;
        name.how = how;
        if how == DesignatorHow::Declared {
            name.scope.push(ScopeSeg::unnamed(false));
        }
        assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin", "{how:?}");
        assert_eq!(alias_skip(&p), "not_nameable");
    }
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    table.names.get_mut(&MOVING).unwrap().1.spelling.clear();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert_eq!(alias_skip(&p), "not_nameable");
}

#[test]
fn wp511_alias_requires_a_direct_landing_and_a_live_moving_subject() {
    for (case, expected) in [
        ("undone", "no_free_anchor"),
        ("no_close", "no_free_anchor"),
        ("no_opening", "no_free_anchor"),
        ("pinned", "not_moving_subject"),
        ("other_subject", "not_moving_subject"),
        ("indirect", "not_direct_base"),
    ] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        match case {
            "undone" => {
                p.ladders.undo(&site(HEADER, 10, 16));
            }
            "no_close" => {
                table.root_closes.get_mut(HEADER).unwrap().clear();
            }
            "no_opening" => {
                p.ladders.sites.remove(&site(HEADER, 10, 16));
            }
            "pinned" => {
                p.pins.insert(MOVING);
            }
            "other_subject" => {
                // The target is still moving, but not for this claim.
                p.ladders.sites.get_mut(&site(FILE, 42, 43)).unwrap().subjects.clear();
            }
            _ => {}
        }
        let reason = if case == "indirect" { "repair" } else { "diagnostic" };
        assert_ne!(trial(&mut p, &table, reason), "old_spelling_alias", "{case}");
        assert_eq!(alias_skip(&p), expected, "{case}");
        assert!(p.trials.alias_slots().is_empty());
    }
}

#[test]
fn wp514_unit_without_a_site_accounts_for_all_skipped_repairs() {
    let (mut p, table) = fixture();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    assert!(p.repair_units(
        &BTreeMap::from([(MOVING, "finding")]),
        1,
        cx,
        &BTreeSet::from([MOVING])
    ));
    let skipped = p.trials.records[0].get("skipped").unwrap().as_array().unwrap();
    assert_eq!(skipped.len(), 4);
    assert_eq!(skipped[2].get("kind").unwrap().as_str(), Some("old_spelling_alias"));
    assert_eq!(skipped[2].get("reason").unwrap().as_str(), Some("unit_without_site"));
}

#[test]
fn wp517_split_regenerates_writes_but_needs_fresh_evidence_to_pin() {
    let at = site(FILE, 42, 43);
    let live = BTreeSet::from([MOVING, OTHER]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    for kind in ["wrap", "forwarder", "old_spelling_alias", "co_location"] {
        let (mut old, mut table) = fixture();
        if kind != "wrap" {
            table.anchors.clear();
        }
        match kind {
            "forwarder" => table.lookups = repairs_at_origin().lookups,
            "co_location" => {
                table.names.insert(HELD, table.names[&MOVING].clone());
            }
            _ => {}
        }
        let cx = Context { table: &table, rule: &rule };
        let mut blame = blame::Round::default();
        blame.binding(at.clone(), true);
        old.observe_judgment(
            1,
            &table,
            &[],
            &live,
            &publication_tests::checked(),
            &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
            &BTreeSet::new(),
            &mut blame,
            Digest([7; 32]),
        );
        old.step_before_replan(&mut blame, 1, cx, &live);
        if kind == "co_location" {
            assert!(old.pins.is_empty() && old.trials.records.is_empty());
        }
        old.remember_writes();
        old.trace.ledger.audit.remove_unjudged();
        let (mut next, _) = fixture();
        next.resume(old.trace);
        next.read_ledger(&table, &live, None, None, 2).unwrap();
        next.replay_writes(cx, &live);
        if kind == "co_location" {
            assert!(next.pins.is_empty() && next.trials.records.is_empty());
            assert_eq!(trial(&mut next, &table, "diagnostic"), kind);
            assert!(next.pins.contains(&MOVING));
        } else {
            assert_eq!(next.trials.active_writes().next(), Some((&at, kind)));
        }
    }
}

// The hidden claim has its own namespace route and mover. Only that
// mover lacks a guarded close. Borrowing the first name's anchor would
// produce a second import and turn a prediction into a false proof.
#[test]
fn wp521_missing_anchor_is_counted_without_spending_the_hidden_site() {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let live = BTreeSet::from([MOVING, OTHER]);
    let reader = Digest([7; 32]);
    let seed = site(FILE, 42, 43);
    let hidden = site(FILE, 52, 53);
    let mut names = Proposals::default();
    names.observe(hidden.clone(), &[OTHER], Reason::None);
    p.ladders.sites.extend(names.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
    let name = table.names.remove(&HELD).unwrap();
    table.names.insert(OTHER, name);
    table.old_names.get_mut(FILE).unwrap().insert((52, 53), BTreeSet::from([(OTHER, OTHER)]));
    table.old_readers.insert(
        FILE.to_vec(),
        BTreeMap::from([
            ((42, 43), BTreeSet::from([reader])),
            ((52, 53), BTreeSet::from([reader])),
        ]),
    );
    let mut blame = blame::Round::default();
    blame.binding(seed.clone(), false);
    blame.sites.get_mut(&seed).unwrap().readers.insert(reader);
    p.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([8; 32]),
    );
    p.blame.push(json_obj(vec![("verify_round", json_u64(1))]));
    assert!(p.step(&blame.failures, 1, false, &live, Some(Context { table: &table, rule: &rule })));
    let report = p.report(1, None);
    let pass = &report.get("blame").unwrap().as_array().unwrap()[0];
    assert_eq!(pass.get("aliases_no_anchor"), Some(&json_u64(1)));
    assert_eq!(pass.get("aliases_diagnosed"), Some(&json_u64(1)));
    assert_eq!(pass.get("aliases_widened"), Some(&json_u64(0)));
    assert_eq!(p.trials.records.len(), 1);
    assert!(p.pins.is_empty() && !p.history.contains_key(&hidden));
    // A later real refutation still gets the full repair order.
    table.roots.get_mut(HEADER).unwrap()[0].units.insert(OTHER);
    assert!(p.step(
        &BTreeMap::from([(hidden, "diagnostic")]),
        2,
        false,
        &live,
        Some(Context { table: &table, rule: &rule })
    ));
    assert_eq!(p.trials.records[1].get("kind").unwrap().as_str(), Some("old_spelling_alias"));
}

#[test]
fn wp521_replan_regenerates_proven_requests_once_and_only_in_the_named_file() {
    let (mut first, mut table) = fixture();
    table.anchors.clear();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let live = BTreeSet::from([MOVING]);
    let reader = Digest([17; 32]);
    let seed = site(FILE, 42, 43);
    let other = b"/src/other.h".as_slice();
    let hidden = site(FILE, 52, 53);
    for (path, lo) in [(FILE, 42), (FILE, 52), (FILE, 62), (other, 52)] {
        table
            .old_names
            .entry(path.to_vec())
            .or_default()
            .insert((lo, lo + 1), BTreeSet::from([(MOVING, MOVING)]));
        table
            .old_readers
            .entry(path.to_vec())
            .or_default()
            .insert((lo, lo + 1), BTreeSet::from([reader]));
    }
    // One of the other physical sites has conflicting route evidence.
    table
        .alias_skips
        .entry(FILE.to_vec())
        .or_default()
        .insert((62, 63), BTreeSet::from(["route_unknown".into()]));
    let add_sites = |p: &mut Projection| {
        let mut names = Proposals::default();
        for at in [hidden.clone(), site(FILE, 62, 63), site(other, 52, 53)] {
            names.observe(at, &[MOVING], Reason::None);
        }
        p.ladders.sites.extend(names.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
    };
    add_sites(&mut first);
    let cx = Context { table: &table, rule: &rule };
    let mut blame = blame::Round::default();
    blame.binding(seed.clone(), false);
    blame.sites.get_mut(&seed).unwrap().readers.insert(reader);
    first.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([18; 32]),
    );
    first.step_before_replan(&mut blame, 1, cx, &live);
    assert_eq!(first.trials.records.len(), 2);
    first.remember_writes();
    first.trace.ledger.audit.remove_unjudged();
    first.trace.repairs = first.trials.records;
    let (mut next, _) = fixture();
    add_sites(&mut next);
    next.resume(first.trace);
    next.read_ledger(&table, &live, None, None, 2).unwrap();
    next.replay_writes(cx, &live);
    next.blame.push(json_obj(vec![("verify_round", json_u64(1))]));
    let report = next.report(1, None);
    let pass = &report.get("blame").unwrap().as_array().unwrap()[0];
    assert_eq!(pass.get("aliases_diagnosed"), Some(&json_u64(1)));
    assert_eq!(pass.get("aliases_widened"), Some(&json_u64(1)));
    assert_eq!(next.trials.active_writes().map(|(s, _)| s).collect::<Vec<_>>(), [&seed, &hidden]);
    assert_eq!(next.trials.alias_slots().len(), 1);
    assert_eq!(next.trials.records.len(), 4);
    assert_eq!(
        next.trials.records[1].get("widened_from"),
        next.trials.records[3].get("widened_from")
    );
    assert!(next.pins.is_empty());
}

#[test]
fn wp523_third_reader_without_route_refutes_alias_and_restores_publishable_control() {
    for harm in [false, true] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        assert_eq!(trial(&mut p, &table, "diagnostic"), "old_spelling_alias");
        evidence::isolation::tests::twin(p, table, "old_spelling_alias", 1, harm);
    }
}

#[test]
fn wp514_alias_requires_the_targets_live_opening_before_the_use() {
    for (unit, close, expected) in [
        (MOVING, (33, 34), "old_spelling_alias"),
        (OTHER, (33, 34), "hard_pin"),
        (MOVING, (90, 91), "hard_pin"),
    ] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        let mut roots = table.roots.remove(HEADER).unwrap();
        roots[0].units = BTreeSet::from([unit]);
        roots[0].end = close.1;
        table.roots.insert(FILE.to_vec(), roots);
        table.root_closes.insert(FILE.to_vec(), BTreeMap::from([(0, close)]));
        assert_eq!(trial(&mut p, &table, "diagnostic"), expected);
        if expected == "hard_pin" {
            assert_eq!(alias_skip(&p), "no_free_anchor");
        }
    }
}

#[test]
fn wp523_forwarder_twins_replay_the_same_import() {
    for harm in [false, true] {
        let mut p = plan(Reason::None);
        let mut table = repairs_at_origin();
        table.anchors.clear();
        assert_eq!(trial(&mut p, &table, "diagnostic"), "forwarder");
        evidence::isolation::tests::twin(p, table, "forwarder", 1, harm);
    }
}

pub(in crate::migrate_run::sweep) fn queued_alias() -> (Projection, Physical, Digest) {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "old_spelling_alias");
    (p, table, MOVING)
}

#[test]
fn wp511_same_file_import_must_precede_the_reference() {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    // The reference at 42 is inside the moving opening. An import
    // following its closing brace at 90 cannot help this lookup.
    let mut roots = table.roots.remove(HEADER).unwrap();
    roots[0].end = 91;
    table.roots.insert(FILE.to_vec(), roots);
    table.root_closes.insert(FILE.to_vec(), BTreeMap::from([(0, (90, 91))]));
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert!(p.trials.alias_slots().is_empty());
}

#[test]
fn wp511_direct_diagnostic_on_an_atomic_write_is_not_at_base() {
    let (_, mut table) = fixture();
    table.anchors.clear();
    let at = site(FILE, 42, 43);
    let opening = site(HEADER, 10, 16);
    let mut pass = Sweep::default();
    for (site, peer) in [(&at, &opening), (&opening, &at)] {
        pass.proposals.add(Proposal {
            site: site.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![MOVING],
            unit: vec![peer.clone()],
        });
    }
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    assert!(p.ladders.sites[&at].unit.is_some());
    assert_eq!(p.ladders.sites[&at].number(), 1);
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert!(p.trials.alias_slots().is_empty());
}

#[test]
fn wp511_moving_name_must_be_a_subject_of_the_refuted_site() {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    let at = site(FILE, 42, 43);
    // Keep the old-name record and its live opening. Only OTHER is
    // refuted here, and both declarations are moving.
    p.ladders.sites.get_mut(&at).unwrap().subjects = BTreeSet::from([OTHER]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    p.step(
        &BTreeMap::from([(at, "diagnostic")]),
        1,
        false,
        &BTreeSet::from([MOVING, OTHER]),
        Some(Context { table: &table, rule: &rule }),
    );
    assert!(p.trials.alias_slots().is_empty());
    assert_eq!(p.pins, BTreeSet::from([OTHER]));
}

#[test]
fn wp514_an_alias_needs_its_own_designator_and_a_named_namespace() {
    for missing in ["owner", "enumerator", "namespace"] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        match missing {
            "owner" => {
                table.names.remove(&MOVING);
            }
            "enumerator" => {
                table
                    .old_names
                    .get_mut(FILE)
                    .unwrap()
                    .insert((42, 43), BTreeSet::from([(OTHER, MOVING)]));
            }
            _ => table.names.get_mut(&MOVING).unwrap().0.push(vec![]),
        }
        assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
        assert_eq!(alias_skip(&p), "not_nameable", "{missing}");
    }
}

#[test]
fn wp514_a_same_name_stayer_must_match_the_path_and_scope() {
    for different in ["namespace", "scope", "name"] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        let (mut path, mut name) = table.names[&MOVING].clone();
        match different {
            "namespace" => path.push(b"nested".to_vec()),
            "scope" => name.scope.push(ScopeSeg::named(b"nested".to_vec(), false)),
            _ => name.name = table.names[&HELD].1.name.clone(),
        }
        table.names.insert(HELD, (path, name));
        assert_eq!(trial(&mut p, &table, "diagnostic"), "old_spelling_alias", "{different}");
    }
}

#[test]
fn wp514_the_shared_import_builder_checks_both_namespace_paths() {
    // Aliases use the same namespace for each side, and have already
    // checked the name. Exercise the shared builder with a cross-side
    // route so one bad path cannot mask the other check.
    for case in ["valid", "from", "into", "empty", "anonymous", "spelling", "how"] {
        let mut p = plan(Reason::None);
        let mut table = repairs_at_origin();
        table.anchors.clear();
        let (_, name) = table.names.get_mut(&HELD).unwrap();
        match case {
            "from" => table.names.get_mut(&HELD).unwrap().0[0] = b"foreign".to_vec(),
            "into" => table.names.get_mut(&MOVING).unwrap().0[0] = b"foreign".to_vec(),
            "empty" => table.names.get_mut(&MOVING).unwrap().0.push(vec![]),
            "anonymous" => name.scope.push(ScopeSeg::unnamed(false)),
            "spelling" => name.spelling.clear(),
            "how" => name.how = DesignatorHow::UsingDecl,
            _ => {}
        }
        assert_eq!(trial(&mut p, &table, "diagnostic") == "forwarder", case == "valid", "{case}");
    }
}

#[test]
fn wp514_a_matching_slot_alone_cannot_authorize_an_alias() {
    use slip_model::edits::{Side, TokenRange};
    use slip_reduce::ladder::Insertion;
    for (text, expected) in [
        (" namespace legacy { using ::acme::call; } ", "hard_pin"),
        (" namespace legacy { using ::acme::other; } ", "old_spelling_alias"),
    ] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        let slot = Insertion { path: HEADER.to_vec(), at: 34, side: Side::After, rank: 2 };
        // No record in Trials authorizes the keys for this other edit.
        assert!(
            p.ladders.insert_repair(
                &[(slot.clone(), TokenRange { lo: 33, hi: 34 }, text.into())],
                OTHER
            )
        );
        assert_eq!(trial(&mut p, &table, "diagnostic"), expected);
        let slots = p.trials.alias_slots();
        assert!(!slots.contains(&Site::Insert(slot)));
        assert_eq!(slots.len(), usize::from(expected == "old_spelling_alias"));
    }
}

#[test]
fn wp514_a_refuted_atomic_write_is_not_a_refuted_base() {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    // Atomic members go to repair even while their write is selected.
    // The old-name record still describes the original spelling.
    let mut proposals = Proposals::default();
    let pair = [site(FILE, 42, 43), site(FILE, 45, 46)];
    for at in &pair {
        proposals.add(Proposal {
            site: at.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"f".to_vec())]))],
            subjects: vec![MOVING],
            unit: pair.to_vec(),
        });
    }
    let group = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
    p.ladders.units.extend(group.units);
    p.ladders.sites.extend(group.sites);
    assert_ne!(p.ladders.sites[&pair[0]].number(), 0);
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert_eq!(alias_skip(&p), "not_direct_base");
}

#[test]
fn wp535_a_declarative_use_cannot_share_an_otherwise_available_import() {
    for cause in ["declarator_id", "elaborated_type", "friend_declaration", "specialization_target"]
    {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        table
            .alias_skips
            .entry(FILE.to_vec())
            .or_default()
            .insert((42, 43), BTreeSet::from([cause.into()]));
        assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
        assert_eq!(alias_skip(&p), "no_uneditable_old_name");
        let skipped = p.trials.records[0].get("skipped").unwrap().as_array().unwrap();
        assert_eq!(skipped[2].get("cause").unwrap().as_str(), Some(cause));
        assert!(p.trials.alias_slots().is_empty());
    }
}

#[test]
fn wp549_every_member_must_be_a_moving_subject_of_the_same_name() {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    for (case, reason) in [
        ("matching", None),
        ("name", Some("multiple_targets")),
        ("namespace", Some("multiple_targets")),
        ("scope", Some("multiple_targets")),
        ("absent", Some("not_moving_subject")),
        ("stays", Some("not_moving_subject")),
        ("unnamed", Some("not_nameable")),
    ] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        let at = site(FILE, 42, 43);
        table.old_names.get_mut(FILE).unwrap().get_mut(&(42, 43)).unwrap().insert((OTHER, OTHER));
        table.roots.get_mut(HEADER).unwrap()[0].units.insert(OTHER);
        let (mut path, mut name) = table.names[&MOVING].clone();
        match case {
            "name" => name.name = table.names[&HELD].1.name.clone(),
            "namespace" => path.push(b"nested".to_vec()),
            "scope" => name.scope.push(ScopeSeg::named(b"nested".to_vec(), false)),
            "unnamed" => name.spelling.clear(),
            _ => {}
        }
        table.names.insert(OTHER, (path, name));
        if case != "absent" {
            p.ladders.sites.get_mut(&at).unwrap().subjects.insert(OTHER);
        }
        let mut live = BTreeSet::from([MOVING, OTHER]);
        if case == "stays" {
            live.remove(&OTHER);
        }
        p.step(
            &BTreeMap::from([(at, "diagnostic")]),
            1,
            false,
            &live,
            Some(Context { table: &table, rule: &rule }),
        );
        let slots = p.trials.alias_slots();
        if let Some(expected) = reason {
            assert!(slots.is_empty(), "{case}");
            assert_eq!(alias_skip(&p), expected, "{case}");
        } else {
            assert_eq!(slots.len(), 1);
            assert_eq!(p.ladders.sites[slots.first().unwrap()].subjects, live);
        }
    }
}

#[test]
fn wp549_a_forwarder_cannot_select_just_one_of_two_broken_names() {
    for different in [false, true] {
        let mut p = plan(Reason::None);
        let mut table = repairs_at_origin();
        table.anchors.clear();
        let mut second = table.names[&HELD].clone();
        if different {
            second.1.name = table.names[&MOVING].1.name.clone();
            second.1.spelling.clone_from(&table.names[&MOVING].1.spelling);
        }
        table.names.insert(OTHER, second);
        let mut row = table.lookups[FILE][&42][0].clone();
        row.routes[0].found = UnitRef::Keyed(OTHER);
        table.lookups.get_mut(FILE).unwrap().get_mut(&42).unwrap().push(row);
        table.declarations.get_mut(FILE).unwrap()[0].keys.insert(OTHER);
        assert_eq!(trial(&mut p, &table, "diagnostic") == "forwarder", !different);
    }
}

#[test]
fn wp549_multiple_targets_survives_a_deferred_pin_without_spending_the_request() {
    let (mut p, mut table) = fixture();
    let at = site(FILE, 42, 43);
    let live = BTreeSet::from([MOVING, HELD]);
    p.ladders.sites.get_mut(&at).unwrap().subjects.clone_from(&live);
    table.anchors.clear();
    table.old_names.get_mut(FILE).unwrap().get_mut(&(42, 43)).unwrap().insert((HELD, HELD));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut blame = blame::Round::default();
    blame.binding(at.clone(), false);
    // Before a replan the driver can offer imports, but only a vote on
    // the rebuilt map can add a pin. Keep both rejected names visible.
    p.step_before_replan(&mut blame, 1, cx, &live);
    assert_eq!(p.ladders.sites[&at].number(), 0);
    assert!(p.pins.is_empty() && p.trials.records.is_empty());
    let report = p.report(1, None);
    assert!(report.get("elements").unwrap().as_array().unwrap().is_empty());
    assert_eq!(report.get("unserved_site_count").and_then(Value::as_u64), Some(1));
    let [row] = report.get("unserved_sites").unwrap().as_array().unwrap() else {
        panic!("expected one exhausted site")
    };
    assert_eq!(row.get("site"), Some(&blame::location(&at)));
    assert_eq!(row.get("verify_round").and_then(Value::as_u64), Some(1));
    assert_eq!(row.get("reason").and_then(Value::as_str), Some("pin_not_eligible"));
    let alias = &row.get("skipped").unwrap().as_array().unwrap()[2];
    assert_eq!(alias.get("kind").and_then(Value::as_str), Some("old_spelling_alias"));
    assert_eq!(alias.get("reason").and_then(Value::as_str), Some("multiple_targets"));
    // Reporting the provisional request did not spend it.
    assert!(p.step(&blame.failures, 2, false, &live, Some(cx)));
    assert_eq!(p.pins, live);
    assert!(p.trace.unserved.is_empty());
}
