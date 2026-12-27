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
