//! `spec/landed/migrate/WP-945.md`, "An item is a cause", on rows alone.
use super::*;
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::sweep::control::tests::measured;
use slip_model::designator::{Designator, DesignatorHow};
use slip_model::keys::Name;
use slip_model::verdict::{Site as Mark, Where};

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

/// An item with many entities has at most twelve lines, and says how many of them it
/// does not show.
#[test]
fn wp945_the_text_of_an_item_has_at_most_twelve_lines() {
    let text = |text: &str| Value::Str(text.into());
    let entity = |n: u64| {
        json_obj(vec![
            ("name", text(&format!("old::f{n}"))),
            ("role", text("near")),
            ("side", text("moves")),
        ])
    };
    let said =
        |n: u64| json_obj(vec![("reader", text(&format!("{n}.cpp"))), ("first_error", text("no"))]);
    let bucket = ("named", Value::Array((0..6).map(said).collect()));
    let place =
        json_obj(vec![("file", text("t.h")), ("line", json_u64(1)), ("column", json_u64(2))]);
    for (count, omitted) in [(0, 0), (0, 4), (3, 0), (3, 1), (7, 0), (8, 0), (9, 0), (12, 30)] {
        let entities = ("entities", Value::Array((0..count).map(entity).collect()));
        let common = [
            ("id", text("0123456789abcdef")),
            ("after", text("fedcba9876543210")),
            ("entities_omitted", json_u64(omitted)),
            entities,
        ];
        let whole = [
            ("message", text("two\nlines")),
            ("place", place.clone()),
            ("declaration", place.clone()),
            ("uses", json_u64(9)),
            ("used_at", Value::Array(vec![place.clone(); 5])),
            ("symbol", text("_Z1fv")),
        ];
        let apart = [("causes", text(NOT_APART)), ("readers", json_obj(vec![bucket.clone()]))];
        for (more, line) in
            [(whole.to_vec(), "\n  two lines\n"), (apart.to_vec(), "\n  causes not told apart\n")]
        {
            let item = json_obj([common.to_vec(), more].concat());
            let text = words(&json_obj(vec![("items", Value::Array(vec![item]))]));
            let (_, item) = text.rsplit_once("\n\n").unwrap();
            let item = format!("{}\n", item.trim_end());
            assert!(item.lines().count() <= LINES, "{count}: {item}");
            assert!(item.contains(line), "{item}");
            let hidden = item.lines().last().unwrap().trim().strip_prefix("and ");
            let hidden =
                hidden.map_or(0, |more| more.strip_suffix(" more").unwrap().parse().unwrap());
            let shown = item.matches("near old::f").count() as u64;
            assert_eq!(shown + hidden, count + omitted, "{item}");
        }
    }
}

const MOVER: Digest = Digest([0x10; 32]);
const OTHER: Digest = Digest([0x11; 32]);
const FOUND: Digest = Digest([0x12; 32]);

fn no_edits() -> Overlay {
    Overlay {
        edits: Digest([0; 32]),
        files: vec![],
        spellings: vec![],
        heads: vec![],
        residue: vec![],
        spelling_roles: vec![],
    }
}

/// What `test` says of an image that moves [`MOVER`] and [`OTHER`] and that the
/// reader 1 did not accept.
fn of<R>(m: &Measured, table: &Physical, test: impl FnOnce(&Judged<'_>) -> R) -> R {
    with(m, table, &Projection::default(), test)
}

fn with<R>(
    m: &Measured,
    table: &Physical,
    p: &Projection,
    test: impl FnOnce(&Judged<'_>) -> R,
) -> R {
    let (image, movers) = (no_edits(), BTreeSet::from([MOVER, OTHER]));
    with_basis("wp945-judged", |basis| {
        test(&Judged {
            m,
            refused: BTreeSet::from([reader(1)]),
            image: (&image, &movers),
            proposed: &movers,
            plan: basis.fold,
            owned: &movers,
            decided: Decided::default(),
            table,
            p,
            basis,
            root: Root::default(),
        })
    })
}

fn rows_of(m: &Measured, table: &Physical) -> Vec<Row> {
    of(m, table, |judged| {
        let index = Index::new(judged.m, &judged.p.ladders, &[]);
        judged.rows(reader(1), &index)
    })
}

fn first_item(m: &Measured) -> Value {
    of(m, &Physical::default(), |judged| {
        let list = judged.list();
        list.get("items").and_then(Value::as_array).unwrap()[0].clone()
    })
}

fn nothing() -> Measured {
    measured(&Projection::default(), &[], &[])
}

fn found(after: Digest) -> Found {
    let name = "neu::f".to_owned();
    Found { reader: reader(1), path: b"/s/a".to_vec(), at: 7, image: 7, before: MOVER, after, name }
}

/// A row of the reader 1 at the place 7, with what it says of itself.
fn row_at(m: &mut Measured, n: u8, reason: &'static str, about: Option<About>) {
    let place = Some(Place::At(b"/s/a".to_vec(), 7));
    m.rows.add(reader(1), reader(n), reason, Value::Null);
    m.rows.place(reader(n), RowId { reader: reader(1), kind: (reason, None), place });
    if let Some(about) = about {
        m.rows.describe(reader(1), reader(n), about);
    }
}

fn finding(post: Digest, file: &[u8]) -> Finding {
    let mark = Mark { file: file.to_vec(), line: 1, column: 1, ..Mark::default() };
    Finding {
        kind: FindingKind::Changed,
        key: Some(FOUND),
        file: file.to_vec(),
        pre: Some(Digest([1; 32])),
        post: Some(post),
        name: "f()".into(),
        location: Some(Where { pre: mark.clone(), post: mark }),
    }
}

/// An alias and its type have two names. That is no name which finds another
/// entity, and neither is one that goes from a mover to a mover.
#[test]
fn wp945_two_names_are_no_collision() {
    let named = |name: &str| {
        let name = name.as_bytes().to_vec();
        let how = DesignatorHow::Declared;
        let of = Name::Identifier(name.clone());
        (vec![], Designator { scope: vec![], name: of, spelling: name, how })
    };
    for (names, after, class) in [
        ([Some("f"), Some("f")], FOUND, Class::Binding),
        ([Some("f"), None], FOUND, Class::Binding),
        ([Some("f"), Some("g")], FOUND, Class::Proof),
        ([Some("f"), Some("f")], OTHER, Class::Proof),
        ([None, None], MOVER, Class::Proof),
    ] {
        let mut table = Physical::default();
        for (key, name) in [MOVER, after].into_iter().zip(names) {
            table.names.extend(name.map(|name| (key, named(name))));
        }
        let m = Measured { found: vec![found(after)], ..nothing() };
        let rows = rows_of(&m, &table);
        let [row] = &rows[..] else { panic!("{rows:?}") };
        assert_eq!(row.class, class, "{names:?} {after:?}");
        assert_eq!(row.subjects, BTreeSet::from([MOVER, after]));
    }
}

/// The records have two units for the key that a name finds. That one of them does not
/// move is not shown then, and what verify calls it says nothing of its side.
#[test]
fn wp945_a_key_of_several_units_is_no_evidence_of_a_conflict() {
    let m = Measured { found: vec![found(FOUND)], ..nothing() };
    let [one, two] = [0x20, 0x21].map(reader);
    let listed = |units: &[(Digest, Digest)]| {
        let survey = blame::Survey::with_units(units);
        let p = Projection { survey, ..Projection::default() };
        with(&m, &Physical::default(), &p, |judged| {
            let list = judged.list();
            let item = &list.get("items").and_then(Value::as_array).unwrap()[0];
            let entities = item.get("entities").and_then(Value::as_array).unwrap();
            let mut named =
                entities.iter().filter(|e| e.get("name").and_then(Value::as_str) == Some("neu::f"));
            let found = named.next();
            (get(item, "label"), found.map(|e| get(e, "side")))
        })
    };
    let side = |side: &str| Some(side.to_owned());
    assert_eq!(listed(&[]), ("conflict".into(), side("read_only")));
    assert_eq!(listed(&[(FOUND, one), (FOUND, two)]), ("gap".into(), side("unknown")));
    assert_eq!(listed(&[(FOUND, OTHER)]), ("gap".into(), side("moves")));
}

/// No message and no line of the text has a key in it, where no record has a name too.
#[test]
fn wp945_an_entity_without_a_name_is_not_called_by_its_key() {
    let nameless = Found { name: String::new(), ..found(FOUND) };
    let m = Measured { found: vec![nameless], ..nothing() };
    let (list, text) = of(&m, &Physical::default(), |judged| {
        let list = judged.list();
        let text = words(&list);
        (list, text)
    });
    let item = &list.get("items").and_then(Value::as_array).unwrap()[0];
    assert_eq!(get(item, "label"), "gap", "no record names it");
    let message = "the name of an entity without a name is bound to an entity without a name";
    assert_eq!(get(item, "message"), message);
    assert!(text.contains(message) && text.contains("subject an entity without a name: "));
    assert!([MOVER, FOUND].iter().all(|key| !text.contains(&key.to_string())), "{text}");
    let words = [(true, None), (true, Some("f")), (false, Some("f"))];
    let words = words.map(|(local, name)| in_words(local, name));
    assert_eq!(words, ["a file-local entity", "a file-local entity f", "f"]);
}

/// The row of the site of a name says nothing more than what the name finds.
#[test]
fn wp945_a_row_at_the_place_of_a_found_name_is_its_evidence() {
    let about = About { evidence: vec![(vec![], vec![5])], ..About::default() };
    let mut m = Measured { found: vec![found(FOUND)], ..nothing() };
    row_at(&mut m, 9, "binding", Some(about));
    let rows = rows_of(&m, &Physical::default());
    let [row] = &rows[..] else { panic!("{rows:?}") };
    assert_eq!((&row.kind[..], row.evidence.is_empty()), ("denotes_other", false));
    // Beside an error the name says nothing.
    row_at(&mut m, 10, "diagnostic", None);
    let rows = rows_of(&m, &Physical::default());
    assert!(rows.iter().all(|row| row.class != Class::Binding), "{rows:?}");
}

/// What the plan does not list is read-only in a file that the run does not own.
#[test]
fn wp945_an_entity_of_a_read_only_file_is_not_said_to_be_owned() {
    for (file, side) in [(&b"/dep/x.h"[..], "read_only"), (b"/s/a", "unknown")] {
        let mut m = nothing();
        let about = About::finding(0, &finding(Digest([2; 32]), file), &no_edits());
        row_at(&mut m, 9, "finding", Some(about));
        m.rows.place(
            reader(9),
            RowId { reader: reader(1), kind: ("finding", None), place: Some(Place::Key(FOUND)) },
        );
        let item = first_item(&m);
        let entity = &item.get("entities").and_then(Value::as_array).unwrap()[0];
        assert_eq!(entity.get("name").and_then(Value::as_str), Some("f()"));
        assert_eq!(entity.get("side").and_then(Value::as_str), Some(side));
        assert_eq!(entity.get("owned"), Some(&Value::Null));
    }
}

/// No list has a key and no reason tells of it: nothing is said of its side.
#[test]
fn wp945_a_key_that_nothing_tells_of_has_no_side() {
    of(&nothing(), &Physical::default(), |judged| {
        let side = |key: &Digest| judged.side(key, None);
        assert_eq!((side(&FOUND), side(&MOVER)), (("unknown", false), ("moves", true)));
    });
}

/// The evidence of an item changes with what its rows record.
#[test]
fn wp945_two_rows_that_differ_are_two_evidences() {
    let evidence = |post: u8, file: &[u8]| {
        let mut m = nothing();
        let about = About::finding(0, &finding(Digest([post; 32]), file), &no_edits());
        row_at(&mut m, 9, "finding", Some(about));
        let item = first_item(&m);
        ["id", "evidence"].map(|key| item.get(key).and_then(Value::as_str).unwrap().to_owned())
    };
    let [one, again, two] = [2, 2, 3].map(|post| evidence(post, b"/s/a"));
    assert_eq!(one, again);
    assert_eq!(one[0], two[0], "one cause");
    assert_ne!(one[1], two[1]);
}

/// A reason against the image that no reader has.
#[test]
fn wp945_a_reason_without_a_reader_is_an_item() {
    let mut m = nothing();
    m.verdict.issues.push(Issue {
        cause: "ownership",
        source: Source::Missing,
        evidence: Value::Null,
        entity: Some(MOVER),
    });
    of(&m, &Physical::default(), |judged| {
        let rows = judged.others(&[], false);
        let [item] = &group(rows, &name)[..] else { panic!("one item") };
        assert_eq!((&item.row.kind[..], item.readers.len()), ("ownership", 0));
        assert_eq!(item.subjects, BTreeSet::from([MOVER]));
        // What an item of a reader names already is not said again.
        assert!(judged.others(std::slice::from_ref(item), false).is_empty());
    });
}

/// A split is about the unit that it splits.
#[test]
fn wp945_a_split_unit_is_the_subject() {
    let mut m = nothing();
    row_at(&mut m, 9, issues::SPLIT, None);
    let place = Some(Place::Key(MOVER));
    m.rows.place(reader(9), RowId { reader: reader(1), kind: (issues::SPLIT, None), place });
    let rows = rows_of(&m, &Physical::default());
    let [row] = &rows[..] else { panic!("{rows:?}") };
    assert_eq!(row.subjects, BTreeSet::from([MOVER]));
    assert!(row.enclosing.is_empty());
}

/// The records have what is around the errors of a reader, and not of each error.
#[test]
fn wp945_only_the_first_error_has_what_is_near() {
    let mut m = nothing();
    m.rows.near.insert(OTHER, BTreeSet::from([reader(1)]));
    for number in [0, 1] {
        let about = About { number, ..About::default() };
        row_at(&mut m, 9 + u8::try_from(number).unwrap(), "diagnostic", Some(about));
    }
    let rows = rows_of(&m, &Physical::default());
    let near: Vec<_> = rows.iter().map(|row| (row.error, row.near.contains(&OTHER))).collect();
    assert_eq!(near, [(Some(0), true), (Some(1), false)]);
}

fn refusal(why: &str, rejected: Option<&str>) -> Refusal {
    let mut refusal = Refusal::default();
    refusal.why = why.into();
    refusal.rejected = rejected.map(Into::into);
    refusal
}

/// Readers that a compiler rejects are in one bucket. Its evidence is of them alone:
/// neither the line of the compiler nor the directory of the tree is in it.
#[test]
fn wp945_the_evidence_of_a_bucket_is_of_its_readers() {
    let row = |n: u8, root: &str, main: &str, said: &str| {
        let refusal = refusal("", Some(said));
        let mut row = Row::new(Some(reader(n)), Class::Proof, "unverified");
        // What a reason had before says nothing of a rejection.
        row.subjects.insert(MOVER);
        of(&nothing(), &Physical::default(), |judged| {
            let main = format!("{root}/{main}");
            let root = Root(Some(root.as_bytes().to_vec()));
            let judged = Judged { root, refused: BTreeSet::new(), ..*judged };
            judged.compiled(&mut row, &refusal, Some(main.as_bytes()));
        });
        row
    };
    let evidence = |rows: Vec<Row>| {
        let items = group(rows, &name);
        let [item] = &items[..] else { panic!("{} items", items.len()) };
        assert_eq!(item.row.kind, "compiled/image_rejected");
        assert!(item.subjects.is_empty());
        let list = of(&nothing(), &Physical::default(), |judged| {
            let mut texts =
                Texts { basis: judged.basis, image: judged.image.0, read: BTreeMap::new() };
            judged.item(item, &name, &BTreeMap::new(), &mut texts)
        });
        get(&list, "evidence")
    };
    let line = "t.h:3: error: one";
    let [a, b] = [(1, "a.cpp"), (2, "b.cpp")].map(|(n, main)| row(n, "/r", main, line));
    assert_eq!(a.said.as_deref(), Some(line));
    let both = evidence(vec![a.clone(), b.clone()]);
    assert_ne!(both, evidence(vec![a.clone()]), "one line, another reader");
    assert_eq!(both, evidence(vec![b.clone(), a.clone()]), "the order of the rows");
    let other = row(1, "/r", "a.cpp", "t.h:3: error: two");
    assert_eq!(both, evidence(vec![other, b.clone()]), "another line of the same reader");
    let [c, d] = [(1, "a.cpp"), (2, "b.cpp")].map(|(n, main)| row(n, "/s", main, line));
    assert_eq!(both, evidence(vec![c, d]), "another directory");
    // Two commands of one main file.
    let twin = row(3, "/r", "a.cpp", line);
    assert_ne!(evidence(vec![a.clone(), twin]), evidence(vec![a]));
    // A refusal without a symbol and without such a line is another bucket.
    let mut row = Row::new(Some(reader(1)), Class::Proof, "unverified");
    let refusal = refusal("library mismatch", None);
    of(&nothing(), &Physical::default(), |judged| judged.compiled(&mut row, &refusal, None));
    assert_eq!(&row.kind[..], "compiled/not_compared");
    assert_eq!(row.said.as_deref(), Some("library mismatch"));
}

fn get(item: &Value, key: &str) -> String {
    item.get(key).and_then(Value::as_str).unwrap_or_else(|| panic!("{key}: {item:?}")).to_owned()
}

/// The witness of a bucket has its line, also where it is not one of the first five.
#[test]
fn wp945_a_bucket_names_its_witness() {
    let rejected = |n: u8| {
        let mut row = Row::new(Some(reader(n)), Class::Proof, "compiled/image_rejected");
        row.said = Some(format!("line {n}"));
        row
    };
    // The reader with the fewest rows is the witness: all the others have one more.
    let mut rows: Vec<_> = (1..=7).map(rejected).collect();
    rows.extend((1..=6).map(|n| Row::new(Some(reader(n)), Class::Proof, "other")));
    let items = group(rows, &name);
    let item = items.iter().find(|item| !item.said.is_empty()).unwrap();
    let list = of(&nothing(), &Physical::default(), |judged| {
        let mut texts = Texts { basis: judged.basis, image: judged.image.0, read: BTreeMap::new() };
        judged.item(item, &name, &BTreeMap::new(), &mut texts)
    });
    let readers = list.get("readers").unwrap();
    let named = readers.get("named").and_then(Value::as_array).unwrap();
    assert_eq!(named.len(), 6);
    assert_eq!(named[5].get("reader"), readers.get("witness"));
    assert_eq!(named[5].get("first_error").and_then(Value::as_str), Some("line 7"));
}

/// Where the tree is says nothing.
#[test]
fn wp945_a_path_in_the_root_is_kept_without_it() {
    let root = Root(Some(b"/r/src".to_vec()));
    assert_eq!(root.shown(b"/r/src/a/t.h"), b"a/t.h");
    assert_eq!(root.whole(b"a/t.h"), b"/r/src/a/t.h");
    for outside in [&b"/r/srcs/t.h"[..], b"/usr/x.h"] {
        assert_eq!(root.shown(outside), outside);
        assert_eq!(root.whole(outside), outside);
    }
}
