//! WP-820. The state rule of the run's ledger (`spec/landed/migrate/WP-820.md`).
use slip_model::FileRef;
use slip_model::overlay::{OverlayFile, OverlaySpan};
use slip_model::verdict::{FindingKind, Site as Mark, SourcePoint, Where};

use super::*;
use crate::verify_diagnostics::Site as At;

const READER: Digest = Digest([1; 32]);
const UNIT: Digest = Digest([2; 32]);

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
    ledger.push(hold(rows), &[]);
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
    run.push(hold([]).openings(openings()), &[]);
    run.read(2, [], &BTreeSet::from([other]), false);
    assert_eq!(run.holds[0].state, State::NotCleared);
    run.read(3, [], &BTreeSet::new(), false);
    assert_eq!(run.holds[0].state, State::Cleared);
}

#[test]
fn wp820_the_same_step_for_the_same_origin_is_repeated() {
    let mut run = ledger([row("unknown", 5)]);
    run.push(hold([row("unknown", 6)]), &[]);
    run.push(hold([row("another message", 5)]), &[]);
    let repeated: Vec<_> = run.holds.iter().map(|hold| hold.repeated).collect();
    assert_eq!(repeated, [false, false, true]);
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
    for lo in [5, 6, 5] {
        let openings = BTreeMap::from([((b"/a.h".to_vec(), lo), BTreeSet::from([UNIT]))]);
        run.push(hold([]).openings(openings), &[]);
    }
    let repeated: Vec<_> = run.holds.iter().map(|hold| hold.repeated).collect();
    assert_eq!(repeated, [false, false, true]);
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
