//! `spec/landed/migrate/WP-945.md`, "An item is a cause", on rows alone.
use super::*;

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
