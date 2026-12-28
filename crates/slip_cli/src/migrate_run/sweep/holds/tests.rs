//! WP-820. The state rule of the run's ledger (`spec/landed/migrate/WP-820.md`).
use slip_model::FileRef;
use slip_model::overlay::{OverlayFile, OverlaySpan};
use slip_model::verdict::{FindingKind, Site as Mark, SourcePoint, Where};

use super::*;
use crate::migrate_run::sweep::Pins;
use crate::verify_diagnostics::Site as At;

const READER: Digest = Digest([1; 32]);
const UNIT: Digest = Digest([2; 32]);
const OTHER: Digest = Digest([4; 32]);

fn text(byte: u8) -> Content {
    Content { size: 100, content: Digest([byte; 32]) }
}

fn image(files: Vec<OverlayFile>) -> Overlay {
    let edits = Digest([0; 32]);
    let (spellings, heads, spelling_roles, residue) = (vec![], vec![], vec![], vec![]);
    Overlay { edits, files, spellings, heads, spelling_roles, residue }
}

/// An error in `file`, whose text is that of the source.
fn error(message: &str, sites: &[(Kind, u32)]) -> Diagnostic {
    let Content { size, content } = text(7);
    let file = FileRef { path: b"/a.h".to_vec(), size, content };
    let at = |&(kind, lo): &(Kind, u32)| At { file: file.clone(), lo, hi: lo + 1, kind };
    Diagnostic { message: message.into(), sites: sites.iter().map(at).collect() }
}

fn row(message: &str, lo: u32) -> RowId {
    RowId::error(READER, &error(message, &[(Kind::Subject, lo)]), &image(vec![]))
}

fn hold(rows: impl IntoIterator<Item = RowId>) -> StayHold {
    let keys = [(&UNIT, "diagnostic".to_owned())];
    StayHold::new(2, keys, &Follows::new(), &Physical::default()).rows(rows)
}

fn ledger(rows: impl IntoIterator<Item = RowId>) -> RunLedger {
    let mut ledger = RunLedger::default();
    ledger.push(hold(rows), &[]).unwrap();
    ledger
}

/// The state after each of these plans, and how often the hold came back.
fn after(ledger: &mut RunLedger, plans: &[&[RowId]]) -> (Vec<State>, u64) {
    let states = (2..).zip(plans).map(|(plan, rows)| {
        ledger.read(plan, rows.iter().cloned(), &BTreeSet::new(), false);
        ledger.holds[0].state
    });
    let states = states.collect();
    (states, ledger.holds[0].returned)
}

#[test]
fn wp820_a_row_is_the_same_one_with_another_message() {
    let mut run = ledger([row("no member named 'f' in namespace 'acme'", 5)]);
    assert_eq!(run.holds[0].state, State::Proposed);
    let other = row("no member named 'g' in namespace 'acme'", 5);
    assert_eq!(after(&mut run, &[&[other]]), (vec![State::NotCleared], 0));
}

#[test]
fn wp820_a_row_of_the_same_kind_at_another_place_is_another_one() {
    let mut run = ledger([row("unknown", 5)]);
    assert_eq!(after(&mut run, &[&[row("unknown", 6)]]), (vec![State::Cleared], 0));
    // And so is the one of another reader at this place.
    let other = RowId { reader: Digest([3; 32]), ..row("unknown", 5) };
    assert_eq!(after(&mut run, &[&[other]]), (vec![State::Cleared], 0));
}

#[test]
fn wp820_a_row_that_comes_back_is_counted() {
    let mut run = ledger([row("unknown", 5), row("unknown", 9)]);
    let plans: [&[_]; 3] = [&[row("unknown", 5)], &[], &[row("unknown", 9)]];
    let states = vec![State::NotCleared, State::Cleared, State::NotCleared];
    assert_eq!(after(&mut run, &plans), (states.clone(), 1));
    assert_eq!(run.holds[0].states, (2..).zip(states).collect::<Vec<_>>());
    // A published image has no rows.
    run.read(5, [], &BTreeSet::from([UNIT]), true);
    assert_eq!((run.holds[0].state, run.holds[0].returned), (State::Cleared, 1));
}

#[test]
fn wp820_a_row_without_a_place_is_counted() {
    let bare = row("unknown", 5);
    let bare = RowId { place: None, ..bare };
    assert_eq!(RowId::error(READER, &error("unknown", &[]), &image(vec![])), bare);
    let mut run = ledger([bare.clone()]);
    let plans: [&[_]; 2] = [&[bare.clone(), row("unknown", 5)], &[row("unknown", 5)]];
    assert_eq!(after(&mut run, &plans), (vec![State::NotCleared, State::Cleared], 0));
    assert_eq!(run.without_place, 1);
}

/// The subject comes before a caret that is written first, and an offset after
/// the edits is one before them.
#[test]
fn wp820_the_place_is_that_of_the_subject_in_the_file_before_the_edits() {
    let d = error("unknown", &[(Kind::Note, 1), (Kind::Caret, 40), (Kind::Subject, 58)]);
    let file = |pre, post| OverlayFile {
        path: b"/a.h".to_vec(),
        pre,
        post,
        spans: vec![OverlaySpan { pre_lo: 10, pre_hi: 16, post_lo: 10, post_hi: 14 }],
    };
    let at = |lo| Some(Place::At(b"/a.h".to_vec(), lo));
    let edited = |pre, post| image(vec![file(pre, post)]);
    assert_eq!(Place::of_error(&d, &edited(text(8), text(7))), at(60));
    assert_eq!(Place::of_error(&d, &edited(text(7), text(8))), at(58));
    // Nobody knows where this text comes from.
    assert_eq!(Place::of_error(&d, &edited(text(8), text(9))), None);
    let caret = error("unknown", &[(Kind::Note, 1), (Kind::Caret, 40)]);
    assert_eq!(Place::of_error(&caret, &edited(text(8), text(7))), at(42));
}

#[test]
fn wp820_a_finding_has_the_place_before_the_edits_or_its_key() {
    let mark = |lo| Mark {
        file: b"/a.h".to_vec(),
        source: Some(SourcePoint { directive: None, offset: lo, spelled: None, buffer: text(7) }),
        ..Mark::default()
    };
    let finding = |pre, post| Finding {
        kind: FindingKind::Changed,
        key: Some(UNIT),
        file: vec![],
        pre: None,
        post: None,
        name: String::new(),
        location: Some(Where { pre, post }),
    };
    let place = |f: &Finding| Place::of_finding(f, &image(vec![]));
    let at = |lo| Some(Place::At(b"/a.h".to_vec(), lo));
    assert_eq!(place(&finding(mark(3), mark(4))), at(3));
    assert_eq!(place(&finding(Mark::default(), mark(4))), at(4));
    // As read back from a shard.
    let line = Mark { source: None, line: 1, ..mark(3) };
    let read = finding(line.clone(), line);
    assert_eq!(place(&read), Some(Place::Key(UNIT)));
    assert_eq!(place(&Finding { key: None, ..read.clone() }), None);
    // Neither is a place in a file.
    let mut run = RunLedger::default();
    let row = |f: &Finding| RowId::finding(READER, "unverified", f, &image(vec![]));
    run.read(1, [row(&read), row(&finding(mark(3), mark(4)))], &BTreeSet::new(), false);
    assert_eq!(run.without_place, 1);
}

/// An opening that is not written is answered once none of its units moves.
#[test]
fn wp820_an_opening_is_cleared_once_its_units_stay() {
    let other = Digest([4; 32]);
    let openings = || BTreeMap::from([((b"/a.h".to_vec(), 5), BTreeSet::from([UNIT, other]))]);
    let mut run = RunLedger::default();
    run.push(hold([]).openings("opening", openings()), &[]).unwrap();
    run.read(2, [], &BTreeSet::from([other]), false);
    assert_eq!(run.holds[0].state, State::NotCleared);
    run.read(3, [], &BTreeSet::new(), false);
    assert_eq!(run.holds[0].state, State::Cleared);
}

/// The text of the error for a step that a hold is for already.
fn refused(run: &mut RunLedger, hold: StayHold) -> String {
    let holds = run.holds.len();
    let Err(Failure::Input(why)) = run.push(hold, &[]) else { panic!("it is added") };
    assert_eq!(run.holds.len(), holds, "a refused step leaves the ledger as it was");
    why
}

/// Rule 6. The error names the hold, its origin and its plan. A hold for other
/// entities or for another origin is none, and nor is one that was released.
#[test]
fn wp820_the_same_step_for_the_same_origin_is_an_internal_error() {
    let mut run = ledger([row("unknown", 5)]);
    run.push(hold([row("unknown", 6)]), &[]).unwrap();
    let more = [&UNIT, &OTHER].map(|key| (key, "file".to_owned()));
    let more = StayHold::new(4, more, &Follows::new(), &Physical::default());
    run.push(more.rows([row("unknown", 5)]), &[]).unwrap();
    let again = || StayHold { plan: 9, ..hold([row("another message", 5)]) };
    assert_eq!(
        refused(&mut run, again()),
        format!(
            "migrate run: internal error: a step for plan 9 repeats the hold of plan 2 on \
             {UNIT} (diagnostic), whose origin is diagnostic at /a.h:5 for reader {READER}"
        )
    );
    run.holds[0].state = State::Released;
    run.push(again(), &[]).unwrap();
    let repeated: Vec<_> = run.holds.iter().map(|hold| hold.repeated).collect();
    assert_eq!(repeated, [false, false, false, true]);
}

/// Rule 5. What stays is the base set and the keys of each hold that is not
/// released. A tie is the fold's to add.
#[test]
fn wp820_what_stays_is_the_base_set_and_the_keys_of_the_holds() {
    let [base, tied, asked] = [6, 7, 8].map(|n| Digest([n; 32]));
    let mut run = RunLedger { base: Some(BTreeSet::from([base])), ..RunLedger::default() };
    let on = |keys: &[Digest], lo| {
        let keys = keys.iter().map(|key| (key, "file".to_owned()));
        let follows = Follows::from([(tied, (String::new(), Some(UNIT)))]);
        StayHold::new(2, keys, &follows, &Physical::default()).rows([row("unknown", lo)])
    };
    run.push(on(&[UNIT, OTHER, base], 5), &[]).unwrap();
    run.push(on(&[UNIT], 6), &[]).unwrap();
    let all = BTreeSet::from([base, UNIT, OTHER]);
    assert_eq!(run.pins(), all);
    // A step that is only tried is not in the ledger.
    assert_eq!(run.pins_with([asked]), &all | &BTreeSet::from([asked]));
    assert_eq!(run.pins(), all);
    // The second hold still has `UNIT`, and none has `OTHER`. The base set stays.
    run.holds[0].state = State::Released;
    assert_eq!(run.pins(), BTreeSet::from([base, UNIT]));
    // No image that is judged later takes a hold back into the plan.
    run.read(3, [row("unknown", 5)], &BTreeSet::new(), false);
    assert_eq!((run.holds[0].state, &run.holds[0].states), (State::Released, &vec![]));
    run.holds[1].state = State::Released;
    assert_eq!(run.pins(), BTreeSet::from([base]));
}

/// The set of the ledger replaces the one of the plan before, also in the fold
/// that is tried. The loop of the site ladders only adds.
#[test]
fn wp820_the_set_of_the_ledger_replaces_what_stayed_before() {
    let sets = [[UNIT, OTHER].into(), [UNIT].into(), [OTHER].into()];
    let [both, unit, other]: [BTreeSet<Digest>; 3] = sets;
    assert_eq!(Pins::Exactly(unit.clone()).over(&both), unit);
    assert_eq!(Pins::Add(unit.clone()).over(&other), both);
}

/// What a released hold kept loses its cause, and so does what was tied to it. A
/// cause that no hold gave is left alone.
#[test]
fn wp820_what_is_no_longer_kept_has_no_cause_left() {
    let [base, tied] = [6, 7].map(|n| Digest([n; 32]));
    let on = |key: Digest, also: &[Digest], lo| {
        let follows = also.iter().map(|&key| (key, (String::new(), Some(UNIT)))).collect();
        StayHold::new(2, [(&key, "file".to_owned())], &follows, &Physical::default())
            .rows([row("unknown", lo)])
    };
    let mut trace = Trace::default();
    trace.begin(&BTreeSet::from([base]));
    trace.run.push(on(UNIT, &[tied], 5), &[]).unwrap();
    trace.run.push(on(OTHER, &[], 6), &[]).unwrap();
    let mut pins = crate::migrate_run::RunPins::default();
    pins.adopted.insert(base);
    let word = |why: &str| BTreeSet::from([why.to_owned()]);
    let mut causes = BTreeMap::from([(base, word("unwritten_name"))]);
    let mut follows = BTreeMap::new();
    pins.replace(trace.run.pins(), trace.causes(), &mut causes, &mut follows);
    assert_eq!(pins.adopted, BTreeSet::from([base, UNIT, OTHER]));
    assert_eq!(causes[&tied], word("hold:tie:fold"));
    assert_eq!(follows, BTreeMap::from([(tied, Some(UNIT))]));
    trace.run.holds[0].state = State::Released;
    pins.replace(trace.run.pins(), trace.causes(), &mut causes, &mut follows);
    assert_eq!(pins.adopted, BTreeSet::from([base, OTHER]));
    let left = [(base, word("unwritten_name")), (OTHER, word("hold:file"))];
    assert_eq!((causes, follows), (left.into(), BTreeMap::new()));
}

/// The base set is stored at the first search, without what a hold has already,
/// and what is kept back later does not change it.
#[test]
fn wp820_the_base_set_is_what_stays_at_the_first_search() {
    let [base, later] = [6, 7].map(|n| Digest([n; 32]));
    let mut trace = Trace { run: ledger([]), ..Trace::default() };
    assert!(!trace.began());
    trace.begin(&BTreeSet::from([base, UNIT]));
    trace.begin(&BTreeSet::from([base, UNIT, later]));
    assert!(trace.began());
    assert_eq!(trace.run.base, Some(BTreeSet::from([base])));
    assert_eq!(trace.run.pins(), BTreeSet::from([base, UNIT]));
}

/// Rule 7. The first hold that has an entity gives it its cause, and a tie gives
/// one only to what no hold asked for. The base set gets none here.
#[test]
fn wp820_the_census_has_the_word_of_the_first_hold() {
    let [base, tied, free] = [6, 7, 8].map(|n| Digest([n; 32]));
    let mut table = Physical::default();
    table.tie(UNIT, tied);
    let on = |keys: &[(Digest, &str)], also: &[Digest], lo| {
        let keys = keys.iter().map(|(key, why)| (key, (*why).to_owned()));
        let follows = also.iter().map(|&key| (key, (String::new(), None))).collect();
        StayHold::new(2, keys, &follows, &table).rows([row("unknown", lo)])
    };
    let mut run = RunLedger { base: Some(BTreeSet::from([base])), ..RunLedger::default() };
    run.push(on(&[(UNIT, "file"), (base, "file")], &[tied, OTHER, free], 5), &[]).unwrap();
    run.push(on(&[(UNIT, "inputs"), (OTHER, "inputs")], &[], 6), &[]).unwrap();
    let words = |run: &RunLedger| {
        let kept = run.causes();
        assert!(kept.follows.keys().all(|key| kept.causes[key].starts_with("hold:tie:")));
        (kept.causes, kept.follows)
    };
    let causes = |rows: &[(Digest, &str)]| -> BTreeMap<_, _> {
        rows.iter().map(|&(key, why)| (key, why.to_owned())).collect()
    };
    let (tie, fold) = ("hold:tie:other", "hold:tie:fold");
    let first = [(UNIT, "hold:file"), (OTHER, "hold:inputs"), (tied, tie), (free, fold)];
    assert_eq!(words(&run), (causes(&first), [(tied, Some(UNIT)), (free, None)].into()));
    run.holds[0].state = State::Released;
    let second = [(UNIT, "hold:inputs"), (OTHER, "hold:inputs")];
    assert_eq!(words(&run), (causes(&second), BTreeMap::new()));
}

/// A name that no edit writes after the first search is a hold like any other. Its
/// place is the origin, and it is answered once the entity stays.
#[test]
fn wp820_a_name_that_no_edit_writes_is_a_hold_after_the_first_search() {
    let mut trace = Trace::default();
    trace.begin(&BTreeSet::new());
    let names = BTreeMap::from([(UNIT, (b"/a.h".to_vec(), 5, 9))]);
    let kept = trace.hold_names(3, &names, &Physical::default()).unwrap();
    assert_eq!(kept, BTreeSet::from([UNIT]));
    let cause = "hold:unwritten_name".to_owned();
    assert_eq!(trace.causes().causes, BTreeMap::from([(UNIT, cause)]));
    let run = &mut trace.run;
    assert_eq!((run.holds[0].plan, run.holds[0].state), (4, State::Proposed));
    run.read(4, [], &BTreeSet::new(), false);
    assert_eq!(run.holds[0].state, State::Cleared);
    let [(_, Value::Array(holds)), _] = run.report() else { panic!("no hold") };
    let [origin] = holds[0].get("origin").and_then(Value::as_array).unwrap() else { panic!() };
    assert_eq!(origin.get("kind").and_then(Value::as_str), Some("name"));
    assert_eq!(origin.get("offset").and_then(Value::as_u64), Some(5));
}

#[test]
fn wp820_a_run_that_judged_nothing_has_no_ledger() {
    let null = |run: &RunLedger| run.report().map(|(_, value)| value == Value::Null);
    let mut run = RunLedger::default();
    assert_eq!(null(&run), [true; 2]);
    assert_eq!(null(&ledger([])), [false; 2]);
    run.read(1, [], &BTreeSet::new(), true);
    assert_eq!(null(&run), [false; 2]);
}

/// Two findings of one unit at one place are two rows if their kinds differ.
#[test]
fn wp820_findings_of_two_kinds_at_one_place_are_two_rows() {
    let finding = |kind| Finding {
        kind,
        key: Some(UNIT),
        file: vec![],
        pre: None,
        post: None,
        name: String::new(),
        location: None,
    };
    let row = |kind| RowId::finding(READER, "finding", &finding(kind), &image(vec![]));
    let (changed, removed) = (row(FindingKind::Changed), row(FindingKind::Removed));
    assert_eq!(changed.place, removed.place);
    assert_eq!(changed.kind, ("finding", Some("Changed".into())));
    let mut run = ledger([changed.clone()]);
    let plans: [&[_]; 2] = [&[removed], &[changed]];
    assert_eq!(after(&mut run, &plans), (vec![State::Cleared, State::NotCleared], 1));
}

/// One row can be there twice, and each of them is counted.
#[test]
fn wp820_each_row_without_a_place_is_counted() {
    let bare = RowId::bare(READER, "map_failed");
    let mut run = ledger([]);
    run.read(2, [bare.clone(), bare, row("unknown", 5)], &BTreeSet::new(), false);
    assert_eq!(run.without_place, 2);
}

/// Without a rejected reader there is only the opening to tell two steps apart.
#[test]
fn wp820_the_same_step_for_another_opening_is_not_repeated() {
    let mut run = RunLedger::default();
    let on = |lo| {
        let openings = BTreeMap::from([((b"/a.h".to_vec(), lo), BTreeSet::from([UNIT]))]);
        hold([]).openings("opening", openings)
    };
    run.push(on(5), &[]).unwrap();
    run.push(on(6), &[]).unwrap();
    let why = refused(&mut run, on(5));
    assert!(why.ends_with("whose origin is opening at /a.h:5"), "{why}");
}

/// The table has no tie of the first of these, and the fold says what it is
/// tied to. Of the second it does not.
#[test]
fn wp820_a_stay_that_no_tie_explains_has_what_the_fold_says() {
    let [told, alone] = [3, 4].map(|n| Digest([n; 32]));
    let keys = [(&UNIT, "diagnostic".to_owned())];
    let follows = Follows::from([
        (told, ("legacy::told".into(), Some(UNIT))),
        (alone, ("legacy::alone".into(), None)),
    ]);
    let hold = StayHold::new(2, keys, &follows, &Physical::default());
    let tie = |key| {
        let Tie { name, from, edge } = &hold.tied[&key];
        (name.as_deref(), *from, *edge)
    };
    assert_eq!(tie(told), (Some("legacy::told"), Some(UNIT), "fold"));
    assert_eq!(tie(alone), (Some("legacy::alone"), None, "fold"));
}

/// The key of an entity of one file has the directory in it. So the place of
/// two entities with one name chooses between them, whichever key is the lower.
#[test]
fn wp820_of_two_ties_the_place_chooses_and_not_the_key() {
    let [other, follower] = [3, 5].map(|n| Digest([n; 32]));
    let mut table = Physical::default();
    table.tie(UNIT, follower);
    table.tie(other, follower);
    let written = |lo, key| {
        let keys = BTreeSet::from([key]);
        slip_reduce::fold::Written { lo, hi: lo + 1, keys, root_name: None, root_close: None }
    };
    for (first, second) in [(UNIT, other), (other, UNIT)] {
        let rows = vec![written(1, first), written(2, second)];
        table.declarations = BTreeMap::from([(b"/a.h".to_vec(), rows)]);
        let keys = [&UNIT, &other].map(|key| (key, "diagnostic".to_owned()));
        let follows = Follows::from([(follower, (String::new(), None))]);
        let hold = StayHold::new(2, keys, &follows, &table);
        assert_eq!(hold.tied[&follower].from, Some(first));
    }
}

/// The report has the entities of one name in the order of the other words.
#[test]
fn wp820_no_key_decides_the_order_of_the_report() {
    let other = Digest([3; 32]);
    let keys = [(&UNIT, "finding".to_owned()), (&other, "diagnostic".to_owned())];
    let hold = StayHold::new(2, keys, &Follows::new(), &Physical::default());
    let report = hold.json(&BTreeMap::new());
    let rows = report.get("keys").and_then(Value::as_array).unwrap();
    let why: Vec<_> = rows.iter().map(|row| row.get("why").unwrap().as_str().unwrap()).collect();
    assert_eq!(why, ["diagnostic", "finding"]);
}

/// WP-889 (`spec/landed/migrate/WP-863.md` §6). `UNIT` stays instead of `unit`.
fn trial(unit: Digest, lo: u32) -> StayHold {
    hold([row("unknown", lo)]).trial(unit, BTreeSet::from([OTHER]))
}

/// The unit is asked for, so what stayed in its place moves again. Neither the
/// unit nor a name that made something else fail is tried a second time.
#[test]
fn wp889_a_trial_that_is_given_back_keeps_nothing_and_is_not_tried_again() {
    let [first, second, third] = [6, 7, 8].map(|n| Digest([n; 32]));
    let mut run = RunLedger::default();
    assert!(run.may_try(&first, [&UNIT]));
    run.push(trial(first, 5), &[]).unwrap();
    assert!(!run.may_try(&first, [&UNIT]) && run.may_try(&second, [&UNIT]));
    run.read(2, [row("unknown", 5)], &BTreeSet::new(), false);
    assert_eq!(run.give_back(2, [&second]), BTreeSet::new());
    assert_eq!(run.pins(), BTreeSet::from([UNIT]));
    assert_eq!(run.give_back(2, [&first, &second]), BTreeSet::from([UNIT]));
    assert_eq!(run.pins(), BTreeSet::new());
    let states = vec![(2, State::NotCleared), (2, State::Released)];
    assert_eq!((run.holds[0].state, &run.holds[0].states), (State::Released, &states));
    assert_eq!(run.give_back(3, [&first]), BTreeSet::new(), "it is given back once");
    // Its unit had its trial, and another unit may still have one.
    assert!(!run.may_try(&first, [&OTHER]) && run.may_try(&second, [&UNIT]));
    run.spoil(&BTreeSet::from([UNIT]));
    assert!(!run.may_try(&second, [&OTHER, &UNIT]) && run.may_try(&third, [&OTHER]));
}

/// Two units have a finding on one name. The name stays for the one while the
/// other gives it back.
#[test]
fn wp889_two_trials_of_one_name_for_the_same_rows_are_two_holds() {
    let [first, second] = [6, 7].map(|n| Digest([n; 32]));
    let mut run = RunLedger::default();
    run.push(trial(first, 5), &[]).unwrap();
    run.push(trial(second, 5), &[]).unwrap();
    assert!(run.holds.iter().all(|hold| !hold.repeated));
    refused(&mut run, trial(second, 5));
    assert_eq!(run.give_back(2, [&first]), BTreeSet::from([UNIT]));
    assert_eq!(run.pins(), BTreeSet::from([UNIT]));
}

/// The first judgment after a trial decides it, and no later one.
#[test]
fn wp889_a_trial_is_judged_once_by_the_rows_that_are_new() {
    let [first, second] = [6, 7].map(|n| Digest([n; 32]));
    let mut run = RunLedger::default();
    run.read(1, [row("unknown", 5)], &BTreeSet::new(), false);
    run.push(trial(first, 5), &[]).unwrap();
    let judged = |run: &mut RunLedger| {
        let (open, alone) = run.judge_trials();
        (open.into_iter().map(|t| (t.unit, t.names, t.users)).collect::<Vec<_>>(), alone)
    };
    run.read(2, [row("another message", 5), row("unknown", 9)], &BTreeSet::new(), false);
    assert_eq!(*run.new_rows(), BTreeSet::from([row("unknown", 9)]));
    let tried = |unit| (unit, BTreeSet::from([UNIT]), BTreeSet::from([OTHER]));
    assert_eq!(judged(&mut run), (vec![tried(first)], true));
    assert_eq!(judged(&mut run).0, []);
    // Another hold of the same plan can be the cause of a row, one of an earlier
    // plan cannot.
    run.push(StayHold { plan: 3, ..hold([row("unknown", 9)]) }, &[]).unwrap();
    run.push(StayHold { plan: 4, ..trial(second, 9) }, &[]).unwrap();
    assert_eq!(judged(&mut run), (vec![tried(second)], true));
    run.push(StayHold { plan: 5, ..trial(first, 9) }, &[]).unwrap();
    run.push(StayHold { plan: 5, ..hold([row("unknown", 7)]) }, &[]).unwrap();
    assert_eq!(judged(&mut run), (vec![tried(first)], false));
}
