//! `spec/landed/migrate/WP-945.md`, "An item is a cause", on rows alone.
use super::super::compare::tests::rows_of;
use super::super::tests::{READER, measured, projection};
use super::*;
use crate::migrate_run::issues::tests::fold_with_movers;
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::judge_sites::tests::mismatching_reader;
use crate::migrate_run::second;
use slip_model::Phase;
use slip_model::verdict::{Site as Mark, Where};
use slip_verify::run::migration::Undecided as OpenRows;

fn reader(n: u8) -> Digest {
    Digest([n; 32])
}

fn error(id: u8, number: usize, lo: u64) -> Row {
    let mut row = Row::new(Some(reader(id)), Class::Spelling, "sema_redefinition");
    row.at = Some(At::Offset(b"/src/t.h".to_vec(), lo));
    row.error = Some(number);
    row.evidence = lo.to_le_bytes().to_vec();
    row
}

fn name(id: &Digest) -> String {
    format!("/src/{:03}.cpp", id.0[0])
}

/// The id, the reader count, whether it is a root, and the witness.
fn listed(rows: Vec<Row>) -> Vec<(String, usize, bool, Option<Digest>)> {
    let items = group(rows, &name);
    items.into_iter().map(|i| (i.id, i.readers.len(), i.after.is_none(), i.witness)).collect()
}

/// A reader without an answer has no row and no place, and is in the list all the
/// same.
#[test]
fn wp945_a_reader_without_a_verdict_has_an_item() {
    let mut rows = vec![error(2, 0, 7)];
    let refused = [1, 2, 3, 4].map(reader).into();
    add_silent(&mut rows, &refused, &|id| *id == reader(4));
    let items = group(rows, &name);
    let [lost, other, unread] = &items[..] else { panic!("{items:?}") };
    let unread = (&unread.row.kind[..], &unread.readers);
    assert_eq!(unread, ("definition_recheck", &BTreeSet::from([reader(4)])));
    assert_eq!(lost.readers, BTreeSet::from([reader(1), reader(3)]));
    assert_eq!((lost.row.class.name(), lost.row.class.label()), ("unattributed", "gap"));
    assert!(lost.after.is_none() && !lost.not_parsed);
    assert_eq!((other.readers.len(), other.not_parsed), (1, true));
}

#[test]
fn wp945_two_hundred_readers_of_one_cause_are_one_item() {
    let rows: Vec<_> = (0..200).map(|n| error(n, 0, 7)).collect();
    let items = group(rows, &name);
    let [item] = &items[..] else { panic!("{} items", items.len()) };
    assert_eq!((item.readers.len(), item.evidence.len()), (200, 1));
    assert_eq!(item.witness, Some(reader(0)));
}

/// The witness is the reader with the fewest rows. A cause that is the first
/// error of any reader is a root, and nothing depends on the order of the rows.
#[test]
fn wp945_neither_the_order_of_the_rows_nor_a_reader_decides_an_item() {
    let rows = vec![
        error(1, 0, 7),
        error(1, 1, 9),
        error(1, 2, 11),
        error(2, 0, 9),
        error(3, 0, 7),
        error(3, 1, 11),
    ];
    let list = listed(rows.clone());
    let [seven, nine, end] = &list[..] else { panic!("{list:?}") };
    assert_eq!([seven.1, nine.1, end.1], [2, 2, 2]);
    assert_eq!([seven.2, nine.2, end.2], [true, true, false]);
    assert_eq!([seven.3, nine.3, end.3], [3, 2, 3].map(|n| Some(reader(n))));
    let after = group(rows.clone(), &name).pop().unwrap().after;
    assert_eq!(after.as_ref(), Some(&seven.0));
    for turn in 1..rows.len() {
        let mut turned = rows.clone();
        turned.rotate_left(turn);
        assert_eq!(listed(turned), list, "{turn}");
    }
}

/// The id has the class, the kind, the place and the subjects in it, and neither
/// the reader, the message, the evidence nor the place in the image.
#[test]
fn wp945_an_id_has_only_what_the_cause_is() {
    let row = error(1, 0, 7);
    let same = Row {
        message: "other words".into(),
        image: Some((b"/src/t.h".to_vec(), 70)),
        evidence: vec![1],
        near: BTreeSet::from([reader(8)]),
        error: Some(4),
        ..error(2, 1, 7)
    };
    assert_eq!(row.id(), same.id());
    assert!(row.id().len() == 16 && row.id().bytes().all(|b| b.is_ascii_hexdigit()));
    let others = [
        error(1, 0, 8),
        Row { kind: "err_other".into(), ..row.clone() },
        Row { class: Class::Proof, ..row.clone() },
        Row { subjects: BTreeSet::from([reader(8)]), ..row.clone() },
        Row { at: None, ..row.clone() },
    ];
    let ids: BTreeSet<_> = others.iter().chain([&row]).map(Row::id).collect();
    assert_eq!(ids.len(), 6);
}

/// An item with many entities has at most twelve lines.
#[test]
fn wp945_the_text_of_an_item_has_at_most_twelve_lines() {
    let entity = |n: u64| {
        json_obj(vec![
            ("name", Value::Str(format!("old::f{n}"))),
            ("role", Value::Str("near".into())),
            ("side", Value::Str("moves".into())),
        ])
    };
    for count in [0, 3, 7, 8, 9, 30] {
        let item = json_obj(vec![
            ("id", Value::Str("0123456789abcdef".into())),
            ("after", Value::Str("fedcba9876543210".into())),
            ("message", Value::Str("two\nlines".into())),
            ("entities", Value::Array((0..count).map(entity).collect())),
        ]);
        let text = words(&json_obj(vec![("items", Value::Array(vec![item]))]));
        let (_, item) = text.split_once("\n\n").unwrap();
        assert!(item.lines().count() <= LINES, "{count}: {item}");
        assert!(item.contains("\n  two lines\n"));
        let hidden = item.lines().last().unwrap().trim().strip_prefix("and ");
        let hidden = hidden.map_or(0, |more| more.strip_suffix(" more").unwrap().parse().unwrap());
        assert_eq!(item.matches("near old::f").count() as u64 + hidden, count, "{item}");
    }
}

/// A reader that verify does not accept for one row that is equal in both images, and
/// what is said of it.
struct Refused {
    findings: Vec<Finding>,
    /// The rows that a template finds different, as the shard says.
    found: Option<u64>,
    open: OpenRows,
    by_rows: bool,
    /// Verify counted more findings than it wrote.
    more: u64,
    lost: bool,
    equal_by: Option<&'static str>,
    but_for: Option<BTreeSet<Digest>>,
    stop: protocol::Stop,
}

const JUDGE: &str = "a judge";

fn finding(kind: FindingKind, key: u8, line: u64) -> Finding {
    let pre = Mark { file: b"/src/m.cpp".to_vec(), line, column: 1, ..Mark::default() };
    Finding {
        kind,
        key: Some(Digest([key; 32])),
        file: b"/src/m.cpp".to_vec(),
        pre: Some(Digest([4; 32])),
        post: Some(Digest([4; 32])),
        name: "f".into(),
        location: Some(Where { pre, ..Where::default() }),
    }
}

/// What a `waive` line for each cause of the reader comes to: `Ok` if it is accepted.
fn waived(change: impl FnOnce(&mut Refused)) -> std::result::Result<(), String> {
    let mut of = Refused {
        findings: vec![finding(FindingKind::Indeterminate, 2, 3)],
        found: Some(0),
        open: OpenRows { equal: 1, differing: vec![] },
        by_rows: true,
        more: 0,
        lost: false,
        equal_by: Some(JUDGE),
        but_for: Some(BTreeSet::from([READER])),
        stop: protocol::Stop::Rejected,
    };
    change(&mut of);
    let rows = rows_of(&of.findings);
    let (_, mut shard) = mismatching_reader(READER, of.findings);
    if let Some(value) = of.found {
        shard.counters.push(slip_model::Counter { name: FOUND_DIFFERS_COUNTER.into(), value });
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
    }
    shard.verdict.as_mut().unwrap().total += of.more;
    let p = projection();
    let mut m = Measured { rows, but_for: of.but_for, ..measured(&p, &[], &[]) };
    m.by_rows.extend(of.by_rows.then_some(READER));
    m.verdict.verify_round = 1;
    m.verdict.unaccepted.insert(READER);
    m.verdict.missing.extend(of.lost.then_some(READER));
    m.verdict.undecided.insert(READER, of.open);
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let none = BTreeSet::new();
    with_basis("wp952-waived", |basis| {
        let (plan, bytes) = (&basis.plan_id, shard.to_bytes());
        basis.store.publish_shard(plan, Phase::Verify, 1, &READER, &bytes).unwrap();
        let judged = Judged {
            m: &m,
            refused: BTreeSet::from([READER]),
            image: (&overlay, &none),
            proposed: &none,
            plan: &fold_with_movers(&[]),
            owned: &none,
            decided: Decided::default(),
            equal_by: &|id| of.equal_by.filter(|_| id == READER),
            table: &Physical::default(),
            p: &p,
            basis,
        };
        // The first line about the reader adds its other rows to the list.
        let mut lines = Vec::new();
        for _ in 0..2 {
            let causes = judged.causes(&lines).unwrap();
            let line = |item: &Item| WaiverStep {
                line: 1,
                differs: false,
                id: item.id.clone(),
                evidence: item.evidence(),
                reason: "looked at".into(),
            };
            lines = causes.items.iter().map(line).collect();
        }
        match judged.apply(&lines, of.stop) {
            Ok(Ok(accepted)) => {
                let readers: Vec<_> = accepted.each().iter().map(waive::Waived::reader).collect();
                assert_eq!(readers, [READER]);
                Ok(())
            }
            Ok(Err(_)) => Err("a cause has no line".into()),
            Err(Failure::Input(why)) => Err(why),
            Err(other) => panic!("another failure: {other:?}"),
        }
    })
}

/// WP-952: each thing without which a line accepts nothing, taken away alone.
#[test]
fn wp952_a_line_accepts_a_reader_only_with_all_that_is_asked() {
    const ROW: &str = "a row of the item differs, or is not shown to be equal";
    const IMAGE: &str = "the image is refused for more than its readers";
    assert_eq!(waived(|_| ()), Ok(()));
    let refused = |what: &str, change: &dyn Fn(&mut Refused), part: &str| {
        let why = waived(|of| change(of)).expect_err(what);
        assert!(why.contains(part), "{what}: {why}");
    };
    refused("no judge found it equal", &|of| of.equal_by = None, "not compared: ");
    refused("a template found another thing", &|of| of.found = Some(1), ROW);
    refused("verify does not say what was found", &|of| of.found = None, ROW);
    refused("one equal row of two", &|of| of.open.equal = 2, ROW);
    let known = |of: &mut Refused| {
        let row = second::tests::differing_row(Digest([2; 32]));
        of.open = OpenRows { equal: 0, differing: vec![row] };
    };
    refused("a row that verify says differs", &known, ROW);
    let changed = |of: &mut Refused| of.findings.insert(0, finding(FindingKind::Changed, 9, 5));
    refused("a changed row beside it", &changed, ROW);
    refused("verify has more against it", &|of| of.by_rows = false, "more against it than rows");
    refused("a finding that is not written", &|of| of.more = 1, "not every row of it");
    refused("no verdict", &|of| of.lost = true, "not waivable");
    refused("something wrong with the image", &|of| of.but_for = None, IMAGE);
    for stop in [protocol::Stop::ReaderRetryDisagreed, protocol::Stop::RegressionWithoutDifference]
    {
        refused("two answers that disagree", &|of| of.stop = stop, IMAGE);
    }
}
