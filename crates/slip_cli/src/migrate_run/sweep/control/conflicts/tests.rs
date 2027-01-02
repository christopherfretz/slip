//! `spec/landed/migrate/WP-945.md`, "An item is a cause", on rows alone.
use super::super::compare::tests::rows_of as judged_rows;
use super::super::tests::{
    READER, at, measured, one_directive, projection, second_name, with_table,
};
use super::*;
use crate::migrate_run::issues::tests::{fold_with_movers, track};
use crate::migrate_run::judge::tests::with_basis;
use crate::migrate_run::judge_sites::tests::mismatching_reader;
use crate::migrate_run::second;
use crate::migrate_run::second::Over;
use slip_model::Phase;
use slip_model::designator::{Designator, DesignatorHow};
use slip_model::keys::Name;
use slip_model::outcome_digest::{
    Components, OutcomeDigest, OutcomeRow, RowKind, RowVerdict, UnitVerdict,
};
use slip_model::verdict::{Site as Mark, Where};
use slip_reduce::fold::PinNames;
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

/// A clash is before every error of its reader, whatever the order of the rows, and no
/// error of its own: a reader that parses stays one that parses (WP-1055).
#[test]
fn wp1055_a_clash_is_the_root_of_what_its_reader_says() {
    let clash = |id| {
        let mut row = Row::new(Some(reader(id)), Class::Spelling, READ_TWO_WAYS);
        row.at = Some(At::Offset(b"/src/m.h".to_vec(), 3));
        row.clash = Some(Site::Range(Range { path: b"/src/m.h".to_vec(), lo: 3, hi: 11 }));
        row
    };
    let changed = Row { class: Class::Proof, error: None, ..error(2, 0, 9) };
    let rows = vec![error(1, 0, 7), clash(1), changed, clash(2), error(3, 0, 7)];
    for turn in 0..rows.len() {
        let mut turned = rows.clone();
        turned.rotate_left(turn);
        let items = group(turned, &name);
        let [first, second, last] = &items[..] else { panic!("{items:?}") };
        assert_eq!((first.row.kind.as_str(), first.readers.len()), (READ_TWO_WAYS, 2));
        assert!(first.after.is_none() && first.not_parsed);
        // The error is the first one of another reader, which has no clash.
        assert_eq!((second.after.as_ref(), second.readers.len()), (None, 2));
        assert_eq!((last.after.as_ref(), last.not_parsed), (Some(&first.id), false));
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
    with_judge(false, m, table, p, test)
}

/// [`with`], where the digest is the judge if `digest_judges`.
fn with_judge<R>(
    digest_judges: bool,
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
            accepted: false,
            for_texts: &[],
            digest_judges,
            line: None,
            spaces: OnceCell::new(),
            equal_by: &|_| None,
            tried: &Tried::new(),
            untried: &late::Untried::default(),
            front_end: None,
        })
    })
}

fn rows_of(m: &Measured, table: &Physical) -> Vec<Row> {
    of(m, table, |judged| {
        let index = Index::new(judged.m, &judged.p.ladders, &[]);
        judged.rows(reader(1), &index, None).unwrap()
    })
}

fn first_item(m: &Measured) -> Value {
    of(m, &Physical::default(), |judged| {
        let (list, ..) =
            judged.list(&judged.causes(&[], Spoken::default()).unwrap(), &BTreeSet::new()).unwrap();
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
            let (list, ..) = judged
                .list(&judged.causes(&[], Spoken::default()).unwrap(), &BTreeSet::new())
                .unwrap();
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

/// No message and no line of the text has a key in it, where no record has a name too. Only
/// the step has one (WP-951): it is a line of the policy, and `@` is how that says a key.
#[test]
fn wp945_an_entity_without_a_name_is_not_called_by_its_key() {
    let nameless = Found { name: String::new(), ..found(FOUND) };
    let m = Measured { found: vec![nameless], ..nothing() };
    let (list, text) = of(&m, &Physical::default(), |judged| {
        let (list, ..) =
            judged.list(&judged.causes(&[], Spoken::default()).unwrap(), &BTreeSet::new()).unwrap();
        let text = words(&list);
        (list, text)
    });
    let item = &list.get("items").and_then(Value::as_array).unwrap()[0];
    assert_eq!(get(item, "label"), "gap", "no record names it");
    let message = "the name of an entity without a name is bound to an entity without a name";
    assert_eq!(get(item, "message"), message);
    assert!(text.contains(message) && text.contains("subject an entity without a name: "));
    let (steps, said): (Vec<_>, Vec<_>) =
        text.lines().partition(|line| line.trim_start().starts_with("> "));
    let keys = [MOVER, FOUND].map(|key| key.to_string());
    assert!(said.iter().all(|line| keys.iter().all(|key| !line.contains(key))), "{text}");
    assert_eq!(steps, [format!("  > stay @{MOVER} (workaround)")], "{text}");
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

/// WP-1122. An item names what is left at its own place. It offers another run only if the
/// search ended for its limit: one that made readers worse ends so with a larger limit too.
#[test]
fn wp1122_another_run_is_offered_only_where_the_limit_ended_the_search() {
    let mut m = nothing();
    row_at(&mut m, 9, "diagnostic", None);
    for (lo, goes_on, text, first) in [
        (7, true, "not tried: `::f`", Some("rerun")),
        (7, false, "not tried: `::f`", None),
        (8, true, "tried: no spelling at this place", None),
    ] {
        let at = BTreeMap::from([(site(b"/s/a", lo, lo + 1), vec![b"::f".to_vec()])]);
        let untried = late::Untried { at, judges: 1, goes_on };
        let item = of(&m, &Physical::default(), |judged| {
            let (refused, root) = (judged.refused.clone(), Root::default());
            let judged =
                Judged { untried: &untried, refused, root, spaces: OnceCell::new(), ..*judged };
            let causes = judged.causes(&[], Spoken::default()).unwrap();
            let (list, ..) = judged.list(&causes, &BTreeSet::new()).unwrap();
            list.get("items").and_then(Value::as_array).unwrap()[0].clone()
        });
        let steps = item.get("resolutions").and_then(Value::as_array).unwrap();
        let step = |step: &Value| step.get("step").and_then(Value::as_str).map(str::to_owned);
        assert_eq!(steps.first().and_then(step).as_deref(), first, "{item:?}");
        let report = item.get("report").and_then(Value::as_str).unwrap();
        assert_eq!(report.lines().last(), Some(text), "{report}");
        assert_eq!(left(&item).is_empty(), lo == 8, "{item:?}");
    }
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
        let side = |key: &Digest| judged.side(key, None, None);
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
        let rows = judged.others(&[], false, false);
        let [item] = &group(rows, &name)[..] else { panic!("one item") };
        assert_eq!((&item.row.kind[..], item.readers.len()), ("ownership", 0));
        assert_eq!(item.subjects, BTreeSet::from([MOVER]));
        // What an item of a reader names already is not said again.
        assert!(judged.others(&[item], false, false).is_empty());
    });
}

/// A place that waits for a reader without a verdict is no item of its own, also where that
/// reader's item is one that hides nothing, as that of a plan gap.
#[test]
fn wp1083_a_place_that_waits_for_a_lost_reader_is_no_item() {
    let mut p = projection();
    p.checked_slots.insert(at(10), SiteAnswer::Unobserved);
    let kinds = |m: &Measured| {
        with(m, &Physical::default(), &p, |judged| {
            let rows = judged.others(&[], false, false);
            rows.into_iter().map(|row| row.kind).collect::<Vec<_>>()
        })
    };
    let heard = measured(&p, &[], &[]);
    assert_eq!(kinds(&heard), ["slot"]);
    let lost = Measured { unheard: [at(10)].into(), ..measured(&p, &[], &[]) };
    assert_eq!(kinds(&lost), ["not_publishable"]);
}

/// `spec/landed/migrate/WP-1133.md` §1, §2, by the answer: which places are rows, and how
/// many places each row has, whatever else is listed.
#[test]
fn wp1133_open_places_are_a_row_for_each_file_and_answer() {
    use SiteAnswer::{Blinded, Confirmed, Refuted, Unobserved};
    let place = |path: &str, lo: u64| site(path.as_bytes(), lo, lo + 4);
    let mut p = Projection::default();
    p.checked_slots.extend([
        (place("/a.h", 1), Unobserved),
        (place("/a.h", 10), Unobserved),
        (place("/a.h", 20), Refuted),
        (place("/a.h", 30), Confirmed),
        (place("/a.h", 40), Blinded),
        (place("/b.h", 1), Unobserved),
        (place("/b.h", 10), Unobserved),
        (place("/c.h", 1), Unobserved),
        (place("/c.h", 10), Blinded),
    ]);
    // A reader without a verdict is asked for the first, and the second is the name of a
    // directive.
    let mut m = Measured { unheard: [place("/b.h", 1)].into(), ..measured(&p, &[], &[]) };
    for (at, parsed) in [(place("/a.h", 40), false), (place("/c.h", 10), true)] {
        m.open
            .insert(at, gate::Open { asked: [reader(1)].into(), others: vec![reader(2)], parsed });
    }
    let mut table = Physical::default();
    let target = BTreeSet::from([(10, 14, MOVER, false)]);
    table.directives.insert(b"/b.h".to_vec(), BTreeMap::from([((8, 15), target)]));
    let listed = |items: &[&Item], unparsed| {
        with(&m, &table, &p, |judged| {
            let rows = judged.others(items, unparsed, false);
            let of = |row: &Row| {
                let Some(At::Offset(path, lo)) = &row.at else { panic!("{row:?}") };
                let open = row.open.as_ref().unwrap();
                let (answer, places) = open.told();
                (format!("{}:{lo} {answer}", String::from_utf8_lossy(path)), places)
            };
            rows.iter().map(of).collect::<Vec<_>>()
        })
    };
    let says = |rows: &[(&str, usize)]| {
        rows.iter().map(|(at, n)| ((*at).to_owned(), *n)).collect::<Vec<_>>()
    };
    let (two, one) = (("/a.h:1 Unobserved", 2), ("/c.h:1 Unobserved", 1));
    let (blinded, refuted) = (("/a.h:40 Blinded", 1), ("/a.h:20 Refuted", 1));
    let partly = ("/c.h:10 Blinded", 1);
    assert_eq!(listed(&[], false), says(&[blinded, refuted, two, partly, one]));
    // The error of a reader that does not parse is its item. A place that another one reads
    // too is open all the same.
    assert_eq!(listed(&[], true), says(&[refuted, two, partly, one]));
    // So is what a reader says against a place, and what the name finds there.
    let mut said = Row::new(Some(reader(1)), Class::Binding, DENOTES_OTHER);
    said.at = Some(At::Offset(b"/a.h".to_vec(), 20));
    let mut other = said.clone();
    other.at = Some(At::Offset(b"/a.h".to_vec(), 1));
    let items = group(vec![said, other], &name);
    let items: Vec<_> = items.iter().collect();
    assert_eq!(listed(&items, false), says(&[blinded, ("/a.h:10 Unobserved", 1), partly, one]));
    // A row of a record says nothing of a place that nobody answers for.
    let mut changed = Row::new(Some(reader(1)), Class::Declaration, "Changed");
    changed.at = Some(At::Offset(b"/a.h".to_vec(), 1));
    let items = group(vec![changed], &name);
    let items: Vec<_> = items.iter().collect();
    assert_eq!(listed(&items, false), says(&[blinded, refuted, two, partly, one]));
}

/// `spec/landed/migrate/WP-1133.md` §1: a blinded place that an item is at is in no second
/// item, and an item at another place does not hide it.
#[test]
fn wp1133_a_blinded_place_with_an_item_at_it_is_listed_once() {
    let mut p = projection();
    p.checked_slots.insert(at(10), SiteAnswer::Blinded);
    let mut m = measured(&p, &[], &[]);
    let open = gate::Open { asked: [reader(1)].into(), others: vec![reader(2)], parsed: true };
    m.open.insert(at(10), open);
    let blinded = at(10);
    let (path, lo, ..) = coordinates(&blinded);
    for (said_at, slots) in [(lo, 0), (lo + 100, 1)] {
        let mut error = Row::new(Some(reader(1)), Class::Spelling, "sema_ambiguous_reference");
        error.at = Some(At::Offset(path.to_vec(), said_at));
        let items = group(vec![error], &name);
        for unparsed in [false, true] {
            let rows = with(&m, &Physical::default(), &p, |judged| {
                judged.open_places(&items.iter().collect::<Vec<_>>(), unparsed)
            });
            assert_eq!(rows.len(), slots, "an item at {said_at}, unparsed: {unparsed}");
        }
    }
}

/// `spec/landed/migrate/WP-1133.md` §2: the id is of the file and the answer, the evidence of
/// the places, and the item comes after the other roots.
#[test]
fn wp1133_an_item_of_open_places_is_the_last_root_and_keeps_its_id() {
    let of = |places: &[u64]| {
        let mut p = Projection::default();
        p.checked_slots.extend(places.iter().map(|lo| (at(*lo), SiteAnswer::Unobserved)));
        let mut rows =
            with(&nothing(), &Physical::default(), &p, |judged| judged.others(&[], false, false));
        rows.push(Row::new(None, Class::Unattributed, "ownership"));
        let items = group(rows, &name);
        let [first, item] = &items[..] else { panic!("two items") };
        assert_eq!((&*first.row.kind, &*item.row.kind), ("ownership", slots::SLOT));
        (item.id.clone(), item.evidence())
    };
    let [one, again, two] = [&[10][..], &[10], &[30, 50]].map(of);
    assert_eq!(one, again);
    assert_eq!(one.0, two.0);
    assert_ne!(one.1, two.1);
}

/// An item of no reader has no step only if every reader of its place is without a
/// verdict, for either reason. What a reader says itself keeps its steps
/// (`spec/landed/migrate/WP-1083.md` §1).
#[test]
fn wp1085_only_a_place_that_no_heard_reader_reads_has_no_step() {
    const PLACE: &str = "/src/n.h";
    let (missing, no_pre_image, heard) = (reader(1), reader(2), reader(3));
    let mut m = nothing();
    m.verdict.missing.insert(missing);
    m.verdict.no_pre_image.insert(no_pre_image);
    let unheard = |read_by: &[Digest], said_by: Option<Digest>| {
        let mut row = Row::new(said_by, Class::Proof, "slot");
        row.at = Some(At::Offset(PLACE.into(), 7));
        let items = group(vec![row], &name);
        let mut tracks: Vec<_> = read_by.iter().map(|id| track(*id, &[PLACE])).collect();
        // It has its verdict and does not read the place.
        tracks.push(track(reader(4), &["/src/other.cpp"]));
        of(&m, &Physical::default(), |judged| {
            let basis = &Basis { tracks: &tracks, ..*judged.basis };
            let (root, refused, spaces) = (Root::default(), BTreeSet::new(), OnceCell::new());
            Judged { refused, basis, root, spaces, ..*judged }.unheard(&items[0])
        })
    };
    assert!(unheard(&[missing], None));
    assert!(unheard(&[no_pre_image], None), "it has no image from before to compare with");
    assert!(unheard(&[missing, no_pre_image], None));
    assert!(!unheard(&[missing, heard], None), "one of the two saw the place");
    assert!(!unheard(&[missing], Some(missing)), "a reader says this itself");
    assert!(!unheard(&[], None), "the place is of no reader");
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
            let judged =
                Judged { root, refused: BTreeSet::new(), spaces: OnceCell::new(), ..*judged };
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
            let names = Names::default();
            let rules = Rules {
                args: judged.basis.args,
                kept: BTreeMap::new(),
                names: &names,
                root: "old",
                cxx20: false,
                names_waived: false,
            };
            judged
                .item(
                    (item, false, &LeftOut::default(), false),
                    &name,
                    &BTreeMap::new(),
                    &mut texts,
                    &rules,
                )
                .0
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

/// The fields of the one item of `rows` in the list.
fn fields(judged: &Judged<'_>, rows: Vec<Row>) -> Value {
    let told = all_told(&rows);
    let items = group(rows, &name);
    let [item] = &items[..] else { panic!("{items:?}") };
    let mut texts = Texts { basis: judged.basis, image: judged.image.0, read: BTreeMap::new() };
    let names = Names::default();
    let rules = Rules {
        args: judged.basis.args,
        kept: BTreeMap::new(),
        names: &names,
        root: "old",
        cxx20: false,
        names_waived: false,
    };
    let of = (item, false, &LeftOut::default(), false);
    judged.item(of, &name, &told, &mut texts, &rules).0
}

/// The item of a reader that the comparison refuses for these symbols, and its fields.
fn of_symbols(symbols: SymbolList, digest: Option<Digested>) -> (Item, Value) {
    let mut refusal = refusal("the compiler emits something else: `a` became `b`", None);
    refusal.first = Some("_Z1fv".into());
    // Units that are held back are no symbols, and `near` has them.
    refusal.movers = [MOVER, OTHER].into();
    refusal.symbols = symbols;
    refusal.digest = digest;
    let mut m = nothing();
    m.rows.add(
        reader(1),
        rows::named("compiled", Digest([0; 32])),
        "unverified",
        Value::Str(refusal.text()),
    );
    m.verdict.emitted.insert(reader(1), refusal);
    let mut items = group(rows_of(&m, &Physical::default()), &name);
    assert_eq!(items.len(), 1, "{items:?}");
    let item = items.remove(0);
    let fields = of(&nothing(), &Physical::default(), |judged| {
        let mut texts = Texts { basis: judged.basis, image: judged.image.0, read: BTreeMap::new() };
        let names = Names::default();
        let rules = Rules {
            args: judged.basis.args,
            kept: BTreeMap::new(),
            names: &names,
            root: "old",
            cxx20: false,
            names_waived: false,
        };
        judged
            .item(
                (&item, false, &LeftOut::default(), false),
                &name,
                &BTreeMap::new(),
                &mut texts,
                &rules,
            )
            .0
    });
    (item, fields)
}

const EMITTED: &str = "the compiler emits something else: `a` became `b`, first at `_Z1fv`";

/// `_Z1fv` and other symbols, `n` in all.
fn symbols(n: usize, differ: bool) -> SymbolList {
    let first = (1..n).map(|n| format!("_Z2s{n}v")).take(2);
    let first = ["_Z1fv".to_owned()].into_iter().chain(first).take(n).collect();
    SymbolList { differ, count: n as u64, first }
}

/// The comparison refuses a reader once, however many of its symbols differ. The one item
/// has the first three of them and how many there are (`spec/landed/migrate/WP-968.md`).
#[test]
fn wp961_a_refused_reader_is_one_item_with_its_symbols() {
    for (n, list) in [
        // Only what has no symbol differs.
        (0, ""),
        (1, ""),
        (2, "; 2 symbols differ: `_Z1fv`, `_Z2s1v`"),
        (3, "; 3 symbols differ: `_Z1fv`, `_Z2s1v`, `_Z2s2v`"),
        (4, "; 4 symbols differ: `_Z1fv`, `_Z2s1v`, `_Z2s2v`, ..."),
        (9, "; 9 symbols differ: `_Z1fv`, `_Z2s1v`, `_Z2s2v`, ..."),
    ] {
        let (item, fields) = of_symbols(symbols(n, true), None);
        assert_eq!((item.row.class.name(), &item.row.kind[..]), ("proof", "compiled"));
        assert_eq!(get(&fields, "message"), format!("{EMITTED}{list}"));
        assert_eq!(fields.get("symbols_differing").and_then(Value::as_u64), Some(n as u64));
        assert!(item.near.is_superset(&[MOVER, OTHER].into()), "{item:?}");
    }
}

/// Of a symbol for which the comparison has no answer nobody knows whether it differs, and
/// an item of another kind has no such number.
#[test]
fn wp968_only_what_is_known_to_differ_is_counted() {
    let (item, fields) = of_symbols(symbols(4, false), None);
    assert_eq!(&item.row.kind[..], "compiled");
    let list = "; 4 symbols named: `_Z1fv`, `_Z2s1v`, `_Z2s2v`, ...";
    assert_eq!(get(&fields, "message"), format!("{EMITTED}{list}"));
    assert_eq!(fields.get("symbols_differing"), None);
    let (item, fields) = of_symbols(symbols(4, true), Digested::unknown("").beside());
    assert_eq!(&item.row.kind[..], "digest_unknown");
    assert!(!get(&fields, "message").contains("symbols differ"), "{fields:?}");
    assert_eq!(fields.get("symbols_differing"), None);
}

/// A declaration of `/src/t.h` that a refused move names.
fn named(name: &str, offset: u64) -> OutcomeRow {
    OutcomeRow {
        kind: RowKind::Declared,
        verdict: RowVerdict::Unknown,
        components: Components::default(),
        reason: String::new(),
        name: name.into(),
        file: b"/src/t.h".to_vec(),
        offset,
        key: None,
    }
}

/// What a digest says of a move that the front end refuses for `error`, which names `rows`.
fn said(error: &str, rows: Vec<OutcomeRow>) -> Digested {
    let why = format!("source: the front end refuses the move of the plan: {error}");
    Digested::of(&OutcomeDigest::refused(&why, rows), false).beside().unwrap()
}

/// A refused move that names no two declarations which collide is a gap. The item is of
/// what it names, and the plan here has no key of it.
#[test]
fn wp1047_a_refused_move_that_is_no_collision_is_a_gap() {
    let two = vec![named("old::v1", 7), named("new::v1", 9)];
    let rows = of(&nothing(), &Physical::default(), |judged| {
        let row = |said: &Digested| {
            let mut row = Row::new(Some(reader(1)), Class::Proof, "compiled");
            judged.by_digest(&mut row, said);
            row
        };
        [
            row(&said("DestinationAmbiguous: `old::v1` and `new::v1`", two.clone())),
            // Nothing moves here, so the incoming one does not.
            row(&said("DestinationCollision Clash: `old::v1` and `new::v1`", two)),
            row(&said("Unkeyable: `old::v1`", vec![named("old::v1", 7)])),
            row(&said("InvalidNamespacePath", vec![])),
        ]
    });
    let place = |lo| Some(At::Offset(b"/src/t.h".to_vec(), lo));
    for (row, named) in rows.iter().zip([2, 2, 1, 0]) {
        assert_eq!((row.class.label(), &*row.kind), ("gap", "digest_unknown"), "{row:?}");
        assert_eq!((row.subjects.len(), row.digest.len()), (named.min(1), named));
        assert_eq!(row.at, place(7).filter(|_| named > 0));
        assert_eq!(row.declared, place(9).filter(|_| named > 1));
        assert!(row.rivals.is_empty(), "{row:?}");
        let told = row.told.iter().map(|(_, told)| (&*told.name, told.keyless));
        let met = row.met.values().map(|met| (&*met.name, met.keyless));
        let known: Vec<_> = told.chain(met).collect();
        assert_eq!(known, [("old::v1", true), ("new::v1", true)][..named]);
    }
    // Another declaration is another item, and so is another refusal of the same one.
    let ids: BTreeSet<_> = rows.iter().map(Row::id).collect();
    assert_eq!(ids.len(), 4);
}

/// `spec/landed/migrate/WP-1047.md` §2: the key of a declaration that moves is found by its
/// place. Two overloads of one name move here, and a name that two have leads to no key.
#[test]
fn wp1057_a_refused_overload_that_moves_has_its_own_key() {
    let table = Physical::default();
    assert_eq!(table.named("old::f", b"/src/t.h"), None);
    let units = [(&b"/src/t.h"[..], MOVER), (b"/src/u.h", OTHER)];
    let survey = blame::Survey::with_members(&units);
    let p = Projection { survey, ..Projection::default() };
    for (file, key) in units {
        let item = with(&nothing(), &table, &p, |judged| {
            let mut row = Row::new(Some(reader(1)), Class::Proof, "compiled");
            let of = OutcomeRow { file: file.to_vec(), ..named("old::f", 0) };
            judged.by_digest(&mut row, &said("Unkeyable: `old::f`", vec![of]));
            fields(judged, vec![row])
        });
        let entities = item.get("entities").and_then(Value::as_array).unwrap();
        let [entity] = entities else { panic!("{item:?}") };
        assert_eq!(get(entity, "name"), "old::f");
        assert_eq!(get(entity, "key"), key.to_string());
    }
}

/// §2: a refusal that names no declaration gives the item no place. What the comparison of
/// the compiled code named first is not its cause.
#[test]
fn wp1057_a_refusal_that_names_nothing_leaves_no_place() {
    let digest = said("InvalidNamespacePath", vec![]);
    let (item, _) = of_symbols(symbols(1, true), None);
    assert_eq!(item.row.at, Some(At::Symbol("_Z1fv".into())));
    let (item, _) = of_symbols(symbols(1, true), Some(digest));
    assert_eq!((item.row.class.label(), &*item.row.kind), ("gap", "digest_unknown"));
    assert_eq!(item.row.at, None, "{item:?}");
}

/// The `also differs:` lines of the one item of readers whose digests have these rows that
/// differ, each a name and a file, and then one row that is not known.
fn also_differs(readers: &[Vec<(String, String)>]) -> Vec<String> {
    let row = |name: &str, file: &str, verdict| OutcomeRow {
        file: file.into(),
        verdict,
        kind: RowKind::Function,
        ..named(name, 7)
    };
    let mut m = nothing();
    for (n, differ) in (1..).zip(readers) {
        let differ = differ.iter().map(|(name, file)| row(name, file, RowVerdict::Different));
        let rows = differ.chain([row("old::open", "/src/t.h", RowVerdict::Unknown)]).collect();
        let said =
            OutcomeDigest { unit: UnitVerdict::Different, rows, ..OutcomeDigest::unknown("") };
        let mut refusal = Refusal::default();
        refusal.digest = Digested::of(&said, false).beside();
        m.verdict.emitted.insert(reader(n), refusal);
    }
    let refused = m.verdict.emitted.keys().copied().collect();
    let item = with_judge(true, &m, &Physical::default(), &Projection::default(), |judged| {
        let mut rows = Vec::new();
        judged.under_digest(&refused, &mut rows).unwrap();
        fields(judged, rows)
    });
    let lines = digest::lines(&item);
    let also = lines.iter().filter_map(|line| line.strip_prefix("also differs: "));
    also.map(|of| of.strip_prefix("function old::").unwrap_or(of).to_owned()).collect()
}

/// `spec/landed/migrate/WP-1092.md` §3: an item names ten of the entities that differ in
/// its readers beside the first, and counts all. An entity of two readers is one, two of one
/// name in two files are two, and a row that is not known does not differ.
#[test]
fn wp1092_an_item_names_ten_of_what_also_differs() {
    let readers: Vec<_> = (1..=6)
        .map(|n| {
            let (own, more) = (format!("/src/{n}.cpp"), format!("old::more_{n}"));
            let all = [
                ("old::shared", "/src/t.h"),
                ("old::twin", &own),
                (&more, &own),
                ("old::beside", "/src/t.h"),
            ];
            all.map(|(name, file)| (name.to_owned(), file.to_owned())).to_vec()
        })
        .collect();
    let also = also_differs(&readers);
    // `beside`, and two of each reader.
    let first =
        ["twin", "more_1", "beside", "twin", "more_2", "twin", "more_3", "twin", "more_4", "twin"];
    assert_eq!(also, [&first[..], &["13 in all"]].concat());
}

/// §3, known limit. A digest keeps the first five rows, and what is in a later one is neither
/// named nor counted.
#[test]
fn limit_wp1092_what_differs_in_the_sixth_row_is_not_named() {
    let rows = (0..7).map(|n| (format!("old::f{n}"), "/src/t.h".to_owned())).collect();
    assert_eq!(also_differs(&[rows]), ["f1", "f2", "f3", "f4", "4 in all"]);
}

/// The symbols are in neither the id nor the evidence of an item.
#[test]
fn wp968_the_symbols_change_no_id() {
    let of = |n| {
        let (_, fields) = of_symbols(symbols(n, true), None);
        [get(&fields, "id"), get(&fields, "evidence")]
    };
    assert_eq!(of(1), of(6));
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
        let names = Names::default();
        let rules = Rules {
            args: judged.basis.args,
            kept: BTreeMap::new(),
            names: &names,
            root: "old",
            cxx20: false,
            names_waived: false,
        };
        judged
            .item(
                (item, false, &LeftOut::default(), false),
                &name,
                &BTreeMap::new(),
                &mut texts,
                &rules,
            )
            .0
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
    assert_eq!(root.without("/r/src/t.h:3: error: /usr/x.h"), "t.h:3: error: /usr/x.h");
}

/// The steps of an item come before what is only near, and within its lines.
#[test]
fn wp951_the_text_has_the_steps_before_what_is_near() {
    let entity = |role: &str, n: u64| {
        json_obj(vec![
            ("name", Value::Str(format!("old::f{n}"))),
            ("role", Value::Str(role.into())),
            ("side", Value::Str("moves".into())),
        ])
    };
    let step = |n: u64| {
        let line = Value::Str(format!("stay old::f{n}"));
        json_obj(vec![("line", line), ("workaround", Value::Bool(true))])
    };
    for (subjects, near, steps) in
        [(1, 0, 1), (0, 9, 2), (2, 9, 3), (0, 0, 3), (2, 0, 3), (9, 9, 9), (3, 1, 0), (1, 2, 30)]
    {
        let entities = (0..subjects).map(|n| entity("subject", n));
        let entities = entities.chain((0..near).map(|n| entity("near", n)));
        let item = json_obj(vec![
            ("after", Value::Str("fedcba9876543210".into())),
            ("entities", Value::Array(entities.collect())),
            ("resolutions", Value::Array((0..steps).map(step).collect())),
        ]);
        let text = words(&json_obj(vec![("items", Value::Array(vec![item]))]));
        let (_, item) = text.split_once("\n\n").unwrap();
        // Without counts the header has an empty line more.
        let lines: Vec<_> = item.trim_start().lines().map(str::trim).collect();
        assert!(lines.len() <= LINES, "{item}");
        let at = |what: &str| lines.iter().position(|line| line.starts_with(what));
        let last = |what: &str| lines.iter().rposition(|line| line.starts_with(what));
        assert_eq!(at("> stay old::f0 (workaround)").is_some(), steps > 0, "{item}");
        assert!(at("near").is_none() || last(">") < at("near"), "{item}");
        assert!(at(">").is_none() || last("subject") < at(">"), "{item}");
        let left = |head: &str| {
            let line = lines.iter().find_map(|line| line.strip_prefix(head)?.strip_suffix(" more"));
            line.map_or(0, |n| n.parse::<u64>().unwrap())
        };
        let count = |head: &str| lines.iter().filter(|line| line.starts_with(head)).count() as u64;
        assert_eq!(count("> stay") + left("> and "), steps, "{item}");
        assert_eq!(count("near") + count("subject") + left("and "), subjects + near, "{item}");
    }
}

/// An item is equal only if each of its rows is.
#[test]
fn wp951_one_row_that_differs_makes_an_item_differ() {
    let row = |id: u8, equal| Row {
        error: None,
        equal,
        ..Row { class: Class::Proof, ..error(id, 0, 7) }
    };
    for (rows, equal) in [
        (vec![row(1, true), row(2, true)], true),
        (vec![row(1, true), row(2, false)], false),
        (vec![row(1, false), row(2, true)], false),
    ] {
        let items = group(rows, &name);
        let [item] = &items[..] else { panic!("{items:?}") };
        assert_eq!(item.equal, equal);
    }
}

/// WP-974: a closed world leaves out the items whose rows are only not certified, but
/// none of a reader that is in no other item. Such an item stays for all its readers.
#[test]
fn wp974_a_reader_with_no_other_item_keeps_its_equal_rows() {
    let row = |id: u8, equal, lo| Row {
        error: None,
        equal,
        ..Row { class: Class::Proof, ..error(id, 0, lo) }
    };
    let left_out = |rows: Vec<Row>| {
        let items = group(rows, &name);
        let out = LeftOut::of(&items);
        let listed: Vec<_> = items.iter().filter(|i| !out.items.contains(&i.id)).collect();
        let readers: BTreeSet<_> = listed.iter().flat_map(|i| &i.readers).copied().collect();
        let all: BTreeSet<_> = items.iter().flat_map(|i| &i.readers).copied().collect();
        assert_eq!(readers, all, "each reader is in the list");
        (listed.len(), out.rows.into_iter().map(|(id, n)| (id.0[0], n)).collect::<Vec<_>>())
    };
    // Nothing but such rows: they stay.
    assert_eq!(left_out(vec![row(1, true, 7), row(1, true, 8)]), (2, vec![]));
    // Beside a row that differs, and beside an error.
    let differs = vec![row(1, true, 7), row(1, true, 8), row(1, false, 9)];
    assert_eq!(left_out(differs.clone()), (1, vec![(1, 2)]));
    assert_eq!(left_out(vec![row(1, true, 7), error(1, 0, 9)]), (1, vec![(1, 1)]));
    // The second reader has no other cause, so the item that both are in stays whole.
    let mut shared = differs;
    shared.push(row(2, true, 7));
    assert_eq!(left_out(shared.clone()), (2, vec![(1, 1)]));
    shared.push(row(2, false, 9));
    assert_eq!(left_out(shared), (1, vec![(1, 2), (2, 1)]));
    // A cause is equal only if it is in each of its readers.
    assert_eq!(left_out(vec![row(1, true, 7), row(2, false, 7)]), (1, vec![]));
    // `waive` is offered for the class `proof` alone.
    let nowhere = Row { class: Class::Unattributed, ..row(1, true, 7) };
    assert_eq!(left_out(vec![nowhere, row(1, false, 9)]), (2, vec![]));
}

/// WP-974: the number of rows in an item is that of its witness, not of another reader.
#[test]
fn wp974_an_item_has_the_equal_rows_of_its_witness() {
    let row = |id: u8, equal, lo| Row {
        error: None,
        equal,
        ..Row { class: Class::Proof, ..error(id, 0, lo) }
    };
    let number = |rows: Vec<Row>, witness: u8| {
        let items = group(rows, &name);
        let left_out = LeftOut::of(&items);
        let listed: Vec<_> = items.iter().filter(|item| left_out.lists(item)).collect();
        let [item] = listed[..] else { panic!("{listed:?}") };
        assert_eq!((item.readers.len(), item.witness), (2, Some(reader(witness))));
        let value = of(&nothing(), &Physical::default(), |judged| {
            let mut texts = judged.texts();
            let names = Names::default();
            let rules = Rules {
                args: judged.basis.args,
                kept: BTreeMap::new(),
                names: &names,
                root: "old",
                cxx20: false,
                names_waived: false,
            };
            judged
                .item((item, false, &left_out, false), &name, &BTreeMap::new(), &mut texts, &rules)
                .0
        });
        value.get("equal_uncertified_rows").and_then(Value::as_u64)
    };
    // The witness is the reader with the fewest rows. Here it has no equal row.
    let mut rows = vec![row(1, false, 9), row(1, true, 7), row(2, false, 9)];
    assert_eq!(number(rows.clone(), 2), None);
    // Here it has one, and the other reader two.
    rows.extend([row(2, true, 7), row(2, true, 8)]);
    assert_eq!(number(rows, 1), Some(1));
}

/// WP-974 §1: an item that is left out names an entity. A reason against the image that
/// is about this entity and has no reader is in the list then, for nothing else says it.
#[test]
fn wp974_an_item_that_is_left_out_hides_no_reason_against_the_image() {
    const K: u8 = 2;
    // The kinds in the list, and whether the waivers are decided on the reason too.
    let run = |with_equal: bool, source: &dyn Fn(Digest) -> Source, key: u8| {
        let mut one_image = open_finding(FindingKind::Indeterminate, 9, 5);
        one_image.post = Some(Digest([5; 32]));
        let mut findings = vec![one_image];
        if with_equal {
            // What is open has the same name in both images.
            let mut equal = open_finding(FindingKind::Indeterminate, K, 3);
            let at = equal.location.as_mut().unwrap();
            (at.pre.what, at.post.what) = ("w".into(), "w".into());
            findings.insert(0, equal);
        }
        let rows = judged_rows(&findings);
        let (_, shard) = mismatching_reader(READER, findings);
        let p = projection();
        let mut m = Measured { rows, ..measured(&p, &[], &[]) };
        m.verdict.verify_round = 1;
        m.verdict.unaccepted.insert(READER);
        let key = Digest([key; 32]);
        m.verdict.issues.push(Issue {
            cause: "ownership",
            source: source(key),
            evidence: Value::Null,
            entity: Some(key),
        });
        let (overlay, none) = (no_edits(), BTreeSet::new());
        with_basis("wp974-image-reason", |basis| {
            let bytes = shard.to_bytes();
            basis.store.publish_shard(&basis.plan_id, Phase::Verify, 1, &READER, &bytes).unwrap();
            let judged = Judged {
                m: &m,
                refused: BTreeSet::from([READER]),
                image: (&overlay, &none),
                proposed: &none,
                plan: &fold_with_movers(&[]),
                owned: &none,
                decided: Decided::default(),
                equal_by: &|_| None,
                table: &Physical::default(),
                p: &p,
                basis,
                root: Root::default(),
                tried: &Tried::new(),
                untried: &late::Untried::default(),
                front_end: None,
                accepted: false,
                for_texts: &[],
                digest_judges: false,
                line: None,
                spaces: OnceCell::new(),
            };
            let causes = judged.causes(&[], Spoken::default()).unwrap();
            let for_waivers = judged.for_waivers(&causes);
            let (list, ..) = judged.list(&causes, &BTreeSet::new()).unwrap();
            let items = list.get("items").and_then(Value::as_array).unwrap();
            let kinds: Vec<_> = items.iter().map(|item| get(item, "kind")).collect();
            (kinds.join(" "), for_waivers.iter().any(|cause| cause.readers.is_empty()))
        })
    };
    let missing = |_: Digest| Source::Missing;
    let made = |key: Digest| Source::Made { file: b"/src/t.h".to_vec(), key };
    let sources: [&dyn Fn(Digest) -> Source; 3] = [&missing, &Source::Unit, &made];
    for source in sources {
        let run = |with_equal, key| run(with_equal, source, key);
        let says = |kinds: &str, decided| (kinds.to_owned(), decided);
        // Nothing else names the entity.
        assert_eq!(run(false, K), says("Indeterminate ownership", true));
        assert_eq!(run(true, 77), says("Indeterminate ownership", true));
        // An item that is listed names it.
        assert_eq!(run(true, 9), says("Indeterminate", false));
        // Only the item that is left out names it.
        assert_eq!(run(true, K), says("Indeterminate ownership", false));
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
    /// What its outcome digest says.
    over: Option<Over>,
    /// What else is measured.
    more_of: fn(&mut Measured),
    table: Physical,
    movers: BTreeSet<Digest>,
    /// `--outcome-digest only` (WP-1084).
    only: bool,
}

const JUDGE: &str = "a judge";
const IMAGE: &str = "the image is refused for more than its readers";

fn open_finding(kind: FindingKind, key: u8, line: u64) -> Finding {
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

/// What `test` says of the image with that reader, and of how its search ended.
fn with_refused<R>(
    change: impl FnOnce(&mut Refused),
    test: impl FnOnce(&Judged<'_>, protocol::Stop) -> R,
) -> R {
    let mut of = Refused {
        findings: vec![open_finding(FindingKind::Indeterminate, 2, 3)],
        found: Some(0),
        open: OpenRows { equal: 1, differing: vec![] },
        by_rows: true,
        more: 0,
        lost: false,
        equal_by: Some(JUDGE),
        but_for: Some(BTreeSet::from([READER])),
        stop: protocol::Stop::Rejected,
        over: None,
        more_of: |_| (),
        table: Physical::default(),
        movers: BTreeSet::new(),
        only: false,
    };
    change(&mut of);
    let rows = judged_rows(&of.findings);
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
    m.verdict.over.extend(of.over.map(|over| (READER, over)));
    (of.more_of)(&mut m);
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
            image: (&overlay, &of.movers),
            proposed: &none,
            plan: &fold_with_movers(&[]),
            owned: &none,
            // Nobody accepts the one reader.
            decided: second::Images::default().decided(None, 1),
            equal_by: &|id| of.equal_by.filter(|_| id == READER),
            table: &of.table,
            p: &p,
            basis,
            root: Root::default(),
            tried: &Tried::new(),
            untried: &late::Untried::default(),
            front_end: None,
            accepted: false,
            for_texts: &[],
            digest_judges: of.only,
            line: None,
            spaces: OnceCell::new(),
        };
        test(&judged, of.stop)
    })
}

/// What a `waive` line for each cause of the reader comes to: `Ok` if it is accepted.
fn waived(change: impl FnOnce(&mut Refused)) -> std::result::Result<(), String> {
    with_refused(change, |judged, stop| {
        // The first line about the reader adds its other rows to the list.
        let mut lines = Vec::new();
        for _ in 0..2 {
            let causes = judged.causes(&lines, Spoken::default()).unwrap();
            let line = |item: &Item| WaiverStep {
                line: 1,
                differs: false,
                id: item.id.clone(),
                evidence: item.evidence(),
                reason: "looked at".into(),
            };
            lines = causes.items.iter().map(line).collect();
        }
        match judged.apply(&lines, stop) {
            Ok(Applied::Accepted(accepted, over)) => {
                let readers: Vec<_> = accepted.each().map(waive::Waived::reader).collect();
                assert_eq!(readers, [READER]);
                assert!(over.accepted.is_empty());
                Ok(())
            }
            Ok(Applied::Refused(..)) => Err("a cause has no line".into()),
            Ok(Applied::Wrong(_, why, _)) => Err(why),
            Err(other) => panic!("another failure: {other:?}"),
        }
    })
}

/// WP-952: each thing without which a line accepts nothing, taken away alone.
#[test]
fn wp952_a_line_accepts_a_reader_only_with_all_that_is_asked() {
    const ROW: &str = "a row of the item differs, or is not shown to be equal";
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
    let changed =
        |of: &mut Refused| of.findings.insert(0, open_finding(FindingKind::Changed, 9, 5));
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

/// WP-980 §1. An opening for which nothing stays that a line can name is an item without
/// a subject, and its message says so. With one name the item is about that mover alone.
#[test]
fn wp980_an_opening_without_a_line_says_so() {
    let mut p = Projection::default();
    let gap = p.trace.gaps.entry((b"/src/t.h".to_vec(), 7)).or_default();
    gap.movers.extend([MOVER, OTHER]);
    let none = "; no `stay` line can name what stays for it";
    let by_id = |key| (key, PinNames { by_name: None, by_id: true });
    for (names, subjects) in [
        (BTreeMap::new(), BTreeSet::new()),
        (BTreeMap::from([(MOVER, PinNames::default())]), BTreeSet::new()),
        (BTreeMap::from([by_id(MOVER)]), BTreeSet::from([MOVER])),
        (BTreeMap::from([by_id(MOVER), by_id(OTHER)]), BTreeSet::from([MOVER, OTHER])),
    ] {
        let mut plan = fold_with_movers(&[]);
        plan.pin_names = names;
        let rows = with(&nothing(), &Physical::default(), &p, |judged| {
            let root = Root(judged.root.0.clone());
            Judged {
                plan: &plan,
                refused: BTreeSet::new(),
                root,
                spaces: OnceCell::new(),
                ..*judged
            }
            .openings()
        });
        let [row] = &rows[..] else { panic!("{rows:?}") };
        assert_eq!((&*row.kind, &row.subjects), (NOT_WRITTEN, &subjects));
        assert_eq!(row.message.ends_with(none), subjects.is_empty(), "{}", row.message);
    }
}

/// What is refused of the reader although its digest is equal, or its rows if that
/// accepts it. No line of the steps file is given.
fn overruled(change: impl FnOnce(&mut Refused)) -> std::result::Result<Vec<String>, String> {
    let change = |of: &mut Refused| {
        of.findings = vec![
            open_finding(FindingKind::Changed, 2, 3),
            Finding { name: "g".into(), ..open_finding(FindingKind::Changed, 5, 5) },
            open_finding(FindingKind::Indeterminate, 6, 3),
        ];
        of.over = second::tests::over(READER, UnitVerdict::Equal, None);
        change(of);
    };
    with_refused(change, |judged, stop| {
        let (published, over) = match judged.apply(&[], stop).unwrap() {
            Applied::Accepted(waived, over) => {
                assert_eq!(waived.each().count(), 0);
                (true, over)
            }
            Applied::Refused(_, over, _) => (false, over),
            Applied::Wrong(_, why, _) => panic!("{why}"),
        };
        assert_eq!((published, over.accepted.len()), (over.is(READER), usize::from(published)));
        let rows = |rows: &BTreeSet<second::Refusing>| {
            rows.iter().map(|row| format!("{} {}", row.kind, row.entity)).collect()
        };
        match over.refused.get(&READER) {
            Some((_, why, _)) => Err(why.clone()),
            None => Ok(over.accepted.get(&READER).map(|(_, all)| rows(all)).unwrap_or_default()),
        }
    })
}

/// WP-979: an equal digest accepts a reader over rows of the class `proof`, and names
/// those that refuse it. Anything else that speaks against the reader or the image keeps
/// the refusal, and is said.
#[test]
fn wp979_an_equal_digest_speaks_against_proof_rows_alone() {
    assert_eq!(overruled(|_| ()), Ok(vec!["Changed f".to_owned(), "Changed g".to_owned()]));
    let refused = |what: &str, change: &dyn Fn(&mut Refused), part: &str| {
        let why = overruled(|of| change(of)).expect_err(what);
        assert!(why.contains(part), "{what}: {why}");
    };
    let spelling: fn(&mut Measured) = |m| {
        let place = Some(Place::At(b"/src/t.h".to_vec(), 7));
        let kind = ("diagnostic", None);
        m.rows.add(READER, OTHER, "diagnostic", Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind, place });
    };
    refused("an item of another class", &|of| of.more_of = spelling, "an item of class spelling");
    // It has a place, so its row is of the class `proof`.
    let split: fn(&mut Measured) = |m| {
        let (kind, place) = ((issues::SPLIT, None), Some(Place::Key(MOVER)));
        m.rows.add(READER, OTHER, issues::SPLIT, Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind, place });
    };
    refused("a split unit", &|of| of.more_of = split, "more against it than rows");
    refused("more than rows", &|of| of.by_rows = false, "more against it than rows");
    refused("a row that is not written", &|of| of.more = 1, "not every row of it is recorded");
    refused("no verdict", &|of| of.lost = true, "it has no verdict");
    let unread: fn(&mut Measured) = |m| m.unread.extend([(READER, RecheckFailure::Unavailable)]);
    refused("a place that nothing decided", &|of| of.more_of = unread, "it has no verdict");
    refused("an image that is wrong", &|of| of.but_for = None, IMAGE);
    for stop in [protocol::Stop::ReaderRetryDisagreed, protocol::Stop::RegressionWithoutDifference]
    {
        refused("two answers that disagree", &|of| of.stop = stop, IMAGE);
    }
    let check = |of: &mut Refused| {
        let answer = second::tests::said("other code");
        of.over = second::tests::over(READER, UnitVerdict::Equal, Some(answer));
    };
    refused("a compiler that disagrees", &check, "compiled code differs: other code");
    // Where the digest is not equal, nothing is said that it has not said elsewhere.
    for unit in [UnitVerdict::EqualInCore, UnitVerdict::Different, UnitVerdict::Unknown] {
        let said = overruled(|of| of.over = second::tests::over(READER, unit, None));
        assert_eq!(said, Ok(vec![]), "{unit:?}");
    }
}

/// `spec/landed/migrate/WP-1127.md` §1, §2, by the class or the image that bars a reader whose
/// digest is equal: which kinds the list has, and how many rows it leaves out.
#[test]
fn wp1127_the_rows_of_an_equal_digest_go_only_where_something_else_is_listed() {
    fn of_merge(m: &mut Measured) {
        m.verdict.issues.push(Issue {
            cause: "ownership",
            entity: Some(OTHER),
            source: Source::Unit(OTHER),
            evidence: json_obj(vec![("why", Value::Str("missing".into()))]),
        });
    }
    let listed = |digest_judges, change: Change<'_>| {
        let made = |of: &mut Refused| {
            of.findings = vec![open_finding(FindingKind::Changed, 2, 3)];
            of.over = second::tests::over(READER, UnitVerdict::Equal, None);
            change(of);
        };
        with_refused(made, |judged, stop| {
            let (refused, root) = (judged.refused.clone(), Root::default());
            let judged =
                Judged { refused, root, digest_judges, spaces: OnceCell::new(), ..*judged };
            let Applied::Refused((list, ..), ..) = judged.apply(&[], stop).unwrap() else {
                panic!("it is accepted")
            };
            let items = list.get("items").and_then(Value::as_array).unwrap();
            let kinds: Vec<_> = items.iter().map(|item| get(item, "kind")).collect();
            let rows = list.get(UNDER_EQUAL).map(|of| of.get("rows").and_then(Value::as_u64));
            (kinds.join(" "), rows.flatten())
        })
    };
    let says = |kinds: &str, rows| (kinds.to_owned(), rows);
    let image: Change<'_> = &|of| (of.but_for, of.more_of) = (None, of_merge);
    assert_eq!(listed(true, image), says("ownership", Some(1)));
    // The list has the finding of the reader where the digest is no judge.
    assert_eq!(listed(false, image), says("Changed ownership", None));
    // A name that finds another entity can hold the image, also as a row of the class `proof`.
    let finds: Change<'_> = &|of| {
        of.but_for = None;
        of.more_of = |m| {
            of_merge(m);
            m.found.push(Found { reader: READER, ..found(FOUND) });
        };
    };
    let (kinds, rows) = listed(true, finds);
    assert_eq!((kinds.contains("denotes_other"), rows), (true, Some(1)), "{kinds}");
    // Nothing else says why the image is refused.
    assert_eq!(listed(true, &|of| of.but_for = None), says("Changed", Some(0)));
    let (kinds, rows) = listed(true, &|of| of.more_of = of_spelling);
    assert_eq!((kinds.contains("Changed"), rows), (false, Some(1)), "{kinds}");
    // The digest does not speak for a reader against which verify has more.
    let more: Change<'_> = &|of| (of.by_rows, of.more_of) = (false, of_merge);
    assert_eq!(listed(true, more), says("Changed ownership", Some(0)));
    let unlisted: Change<'_> = &|of| (of.more, of.more_of) = (1, of_merge);
    assert_eq!(listed(true, unlisted), says("Changed ownership", Some(0)));
}

type Change<'a> = &'a dyn Fn(&mut Refused);

/// An error in the image of the reader, which is a row that no digest overrules.
fn of_spelling(m: &mut Measured) {
    let place = Some(Place::At(b"/src/t.h".to_vec(), 7));
    m.rows.add(READER, OTHER, "diagnostic", Value::Null);
    m.rows.place(OTHER, RowId { reader: READER, kind: ("diagnostic", None), place });
}

/// `spec/landed/migrate/WP-1127.md` §1, §3. Two readers have one row, and the digest of both
/// is equal. It speaks for the first, which an error bars, so the row of that one is not
/// listed. It does not speak for the second, against which verify has more, so the row is an
/// item all the same, and a line for it is not stale. Without the second reader it is.
#[test]
fn wp1127_a_line_for_a_row_that_another_reader_still_has_is_not_stale() {
    const SECOND: Digest = Digest([0x21; 32]);
    fn with_second(m: &mut Measured) {
        of_spelling(m);
        let (finding, image) = (open_finding(FindingKind::Changed, 2, 3), no_edits());
        let row = rows::finding(&finding, &image);
        m.rows.add(SECOND, row, "unverified", Value::Null);
        m.rows.place(row, RowId::finding(SECOND, "unverified", &finding, &image));
        m.rows.describe(SECOND, row, About::finding(0, &finding, &image));
        m.verdict.unaccepted.insert(SECOND);
        m.verdict.over.extend(
            second::tests::over(SECOND, UnitVerdict::Equal, None).map(|over| (SECOND, over)),
        );
    }
    let judged = |more_of: fn(&mut Measured), readers: &[Digest], line: Option<&WaiverStep>| {
        let made = |of: &mut Refused| {
            of.findings = vec![open_finding(FindingKind::Changed, 2, 3)];
            of.over = second::tests::over(READER, UnitVerdict::Equal, None);
            of.more_of = more_of;
        };
        with_refused(made, |judged, stop| {
            let (refused, root) = (readers.iter().copied().collect(), Root::default());
            let judged =
                Judged { refused, root, digest_judges: true, spaces: OnceCell::new(), ..*judged };
            let causes = judged.causes(&[], judged.overruled(true).unwrap()).unwrap();
            let under = causes.under_equal.json();
            assert_eq!(under.get("readers").and_then(Value::as_u64), Some(1));
            let said = match judged.apply(line.map_or(&[], std::slice::from_ref), stop) {
                Ok(Applied::Wrong(_, why, _)) => why,
                Ok(Applied::Refused(..)) => String::new(),
                other => panic!("another end: {:?}", other.map(|_| ())),
            };
            (causes.under_equal.ids, causes.items, said)
        })
    };
    let (ids, items, _) = judged(with_second, &[READER, SECOND], None);
    let item = items.iter().find(|item| item.row.kind == "Changed").expect("the row is an item");
    assert_eq!(item.readers, BTreeSet::from([SECOND]));
    // One row of both: the id is the same.
    assert_eq!(ids, BTreeSet::from([item.id.clone()]));
    let line = WaiverStep {
        line: 1,
        differs: false,
        id: item.id.clone(),
        evidence: item.evidence(),
        reason: "looked at".into(),
    };
    let (.., said) = judged(with_second, &[READER, SECOND], Some(&line));
    assert!(said.contains("not waivable: a row of the item differs"), "{said}");
    let (ids, items, said) = judged(of_spelling, &[READER], Some(&line));
    assert!(ids.contains(&line.id) && items.iter().all(|item| item.id != line.id));
    assert!(said.contains("stale: the outcome digest of each reader of the row"), "{said}");
}

fn text_row(components: Components) -> Arc<OutcomeRow> {
    Arc::new(OutcomeRow {
        kind: RowKind::Function,
        verdict: RowVerdict::EqualInCore,
        components,
        reason: String::new(),
        name: "old::f()".into(),
        file: b"/s/a.h".to_vec(),
        offset: 10,
        key: Some(1),
    })
}

/// `spec/landed/migrate/WP-982.md` §1: a reader that verify refuses for rows of the class
/// `proof`, and in which only spelled texts differ, is accepted without a line. Anything
/// else that speaks against the reader keeps it refused, and it is not named as accepted
/// then. What is wrong with the image alone is no word against the reader: it is accepted,
/// nothing is published, and the list has what holds the image
/// (`spec/landed/migrate/WP-1146.md` §1).
#[test]
fn wp982_the_rule_asks_that_nothing_else_speaks_against_the_reader() {
    let image_alone = std::cell::Cell::new(false);
    let get_count = |item: &Value| {
        item.get("readers").and_then(|of| of.get("count")).and_then(Value::as_u64).unwrap()
    };
    let accepted = |components, change: Change<'_>| {
        let change = |of: &mut Refused| {
            of.findings = vec![open_finding(FindingKind::Changed, 2, 3)];
            let over = second::tests::over(READER, UnitVerdict::EqualInCore, None).unwrap();
            of.over = Some(Over { texts: [text_row(components)].into(), ..over });
            change(of);
        };
        with_refused(change, |judged, stop| match judged.apply(&[], stop).unwrap() {
            Applied::Accepted(waived, over) => {
                assert!(judged.end_accepts().unwrap());
                // And its row is told (WP-990).
                let told: Vec<_> = over.accepted.iter().map(|(id, of)| (*id, of.1.len())).collect();
                assert_eq!((told, waived.by_item()), (vec![(READER, 1)], 0));
                assert_eq!(waived.readers(), BTreeSet::from([READER]));
                true
            }
            Applied::Refused((list, ..), over, by_texts) => {
                let told: Vec<_> = over.accepted.keys().copied().collect();
                assert_eq!(told, by_texts.by_texts().collect::<Vec<_>>());
                // That list is of the digests that are equal.
                assert!(over.refused.is_empty(), "{:?}", over.refused);
                image_alone.set(!by_texts.is_empty());
                // The search goes on from such an image (WP-1128).
                let agree = stop != protocol::Stop::ReaderRetryDisagreed
                    && stop != protocol::Stop::RegressionWithoutDifference;
                assert!(!agree || !judged.end_accepts().unwrap());
                let items = list.get("items").and_then(Value::as_array).unwrap();
                assert!(!items.is_empty());
                assert_eq!(items.iter().all(|item| get_count(item) == 0), image_alone.get());
                false
            }
            Applied::Wrong(_, why, _) => panic!("{why}"),
        })
    };
    let spelled = Components::SPELLED_TEXT;
    assert!(accepted(spelled, &|_| ()));
    assert!(!accepted(Components::NAME_TEXT, &|_| ()), "a name's text");
    assert!(!accepted(Components { name_text: true, ..spelled }, &|_| ()), "beside a name's");
    let spelling: fn(&mut Measured) = |m| {
        let place = Some(Place::At(b"/src/t.h".to_vec(), 7));
        m.rows.add(READER, OTHER, "diagnostic", Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind: ("diagnostic", None), place });
    };
    let split: fn(&mut Measured) = |m| {
        let (kind, place) = ((issues::SPLIT, None), Some(Place::Key(MOVER)));
        m.rows.add(READER, OTHER, issues::SPLIT, Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind, place });
    };
    let unread: fn(&mut Measured) = |m| m.unread.extend([(READER, RecheckFailure::Unavailable)]);
    let refused: [(&str, Change<'_>); 6] = [
        ("an item of another class", &|of| of.more_of = spelling),
        ("a split unit", &|of| of.more_of = split),
        ("more than rows", &|of| of.by_rows = false),
        ("no verdict", &|of| of.lost = true),
        ("a place that nothing decided", &|of| of.more_of = unread),
        // The compiled comparison and `--hold-unseen-rows` leave no rows.
        ("no rows", &|of| of.over.as_mut().unwrap().texts = Arc::default()),
    ];
    let of_image: [(&str, Change<'_>); 3] = [
        ("an image that is wrong", &|of| of.but_for = None),
        ("another answer", &|of| of.stop = protocol::Stop::ReaderRetryDisagreed),
        ("a regression", &|of| of.stop = protocol::Stop::RegressionWithoutDifference),
    ];
    let all = refused.map(|of| (of, false)).into_iter().chain(of_image.map(|of| (of, true)));
    for ((what, change), image) in all {
        assert!(!accepted(spelled, change), "{what}");
        assert_eq!(image_alone.get(), image, "{what}");
    }
}

/// The compiled comparison refuses the reader, in which one spelled text differs.
fn emitted(m: &mut Measured) {
    let over = second::tests::over(READER, UnitVerdict::EqualInCore, None).unwrap();
    let texts = [text_row(Components::SPELLED_TEXT)].into();
    let mut refusal = Refusal::default();
    (refusal.texts, refusal.digest) = (texts, Some(over.digest));
    m.verdict.emitted.insert(READER, refusal);
}

/// §1, of a reader that the compiled comparison refuses and that verify does not refuse:
/// a row that is more than undecided, and a name that finds another entity, keep it refused.
/// Also where the digest judges: it is not equal here (WP-1128).
#[test]
fn wp982_the_rule_asks_the_same_of_a_reader_that_verify_does_not_refuse() {
    let accepted_by = |only, more_of: fn(&mut Measured)| {
        let change = |of: &mut Refused| (of.only, of.more_of) = (only, more_of);
        with_refused(change, |judged, stop| match judged.apply(&[], stop).unwrap() {
            Applied::Accepted(waived, _) => waived.readers() == BTreeSet::from([READER]),
            Applied::Refused(_, _, by_rule) => !by_rule.is_empty(),
            Applied::Wrong(_, why, _) => panic!("{why}"),
        })
    };
    let accepted = |more_of| {
        let [first, only] = [false, true].map(|only| accepted_by(only, more_of));
        assert_eq!(first, only);
        first
    };
    assert!(accepted(emitted));
    assert!(!accepted(|m| {
        emitted(m);
        let place = Some(Place::At(b"/src/t.h".to_vec(), 7));
        m.rows.add(READER, OTHER, "diagnostic", Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind: ("diagnostic", None), place });
    }));
    // A reader with an error has no verdict either, and one of a split unit has.
    assert!(!accepted(|m| {
        emitted(m);
        let (kind, place) = ((issues::SPLIT, None), Some(Place::Key(MOVER)));
        m.rows.add(READER, OTHER, issues::SPLIT, Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind, place });
    }));
    assert!(!accepted(|m| {
        emitted(m);
        m.found.push(Found { reader: READER, ..found(FOUND) });
    }));
}

/// `spec/landed/migrate/WP-984.md` §1, the accepted classes in each row of the table: a
/// reader that the records accept, one that they cannot decide, one that rows of the class
/// `proof` alone refuse, and one with more against it. It is counted for its class where
/// it is accepted, and also where something else is wrong with the image.
#[test]
fn wp984_an_accepted_class_in_each_row_of_the_table() {
    fn row<const NAME: bool>() -> Arc<OutcomeRow> {
        text_row(if NAME { Components::NAME_TEXT } else { Components::SPELLED_TEXT })
    }
    // The digest alone refuses it.
    fn told<const NAME: bool>(m: &mut Measured) {
        let over = second::tests::over(READER, UnitVerdict::EqualInCore, None).unwrap();
        let mut refusal = Refusal::default();
        (refusal.texts, refusal.digest) = ([row::<NAME>()].into(), Some(over.digest));
        m.verdict.emitted.insert(READER, refusal);
    }
    // Verify leaves no row open.
    fn accept<const NAME: bool>(m: &mut Measured) {
        m.verdict.undecided.clear();
        told::<NAME>(m);
    }
    fn more<const NAME: bool>(m: &mut Measured) {
        let place = Some(Place::At(b"/src/t.h".to_vec(), 7));
        m.rows.add(READER, OTHER, "diagnostic", Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind: ("diagnostic", None), place });
        told::<NAME>(m);
    }
    // Verify refuses it, and the digest is asked over that.
    fn proof<const NAME: bool>(of: &mut Refused) {
        of.findings = vec![open_finding(FindingKind::Changed, 2, 3)];
        let over = second::tests::over(READER, UnitVerdict::EqualInCore, None).unwrap();
        of.over = Some(Over { texts: [row::<NAME>()].into(), ..over });
    }
    fn check<const NAME: bool>(class: TextClass) {
        let line = ClassWaiver { line: 1, reason: "names in the log".into() };
        let rows: [(&str, Change<'_>, bool); 4] = [
            ("accept", &|of| of.more_of = accept::<NAME>, true),
            ("cannot decide", &|of| of.more_of = told::<NAME>, true),
            ("proof rows", &proof::<NAME>, true),
            ("more", &|of| of.more_of = more::<NAME>, false),
        ];
        for (row, change, accepted) in rows {
            for image in [true, false] {
                let made = |of: &mut Refused| {
                    change(of);
                    of.but_for = of.but_for.take().filter(|_| image);
                };
                with_refused(made, |judged, stop| {
                    let at = format!("{row}, {class:?}, the image is not wrong: {image}");
                    let wanted = Vec::from_iter(accepted.then_some((READER, class)));
                    let with = |line, for_texts| Judged {
                        refused: judged.refused.clone(),
                        root: Root::default(),
                        line,
                        for_texts,
                        spaces: OnceCell::new(),
                        ..*judged
                    };
                    let for_texts = with(Some(&line), &[]).in_core().unwrap();
                    let by_line = for_texts.iter();
                    let by_line: Vec<_> = by_line.map(|(id, class, _)| (*id, *class)).collect();
                    assert_eq!(by_line, wanted, "{at}");
                    // Told with its rows, whatever holds the image back (WP-990).
                    let refusing = for_texts.iter().any(|(.., rows)| !rows.is_empty());
                    assert_eq!(refusing, row == "proof rows", "{at}");
                    let by_rule = usize::from(accepted && !NAME);
                    let without = with(None, &[]);
                    assert_eq!(without.in_core().unwrap().len(), by_rule, "{at}");
                    let published = |applied| match applied {
                        Applied::Accepted(..) => true,
                        Applied::Refused(_, over, by_texts) => {
                            let told = BTreeSet::from_iter(refusing.then_some(READER));
                            assert_eq!(over.for_texts, told, "{at}");
                            // Accepted whatever is wrong with the image (WP-1146 §1).
                            let readers = BTreeSet::from_iter(accepted.then_some(READER));
                            assert_eq!(by_texts.readers(), readers, "{at}");
                            false
                        }
                        Applied::Wrong(_, why, _) => panic!("{at}: {why}"),
                    };
                    let applied = with(Some(&line), &for_texts).apply(&[], stop).unwrap();
                    assert_eq!(published(applied), accepted && image, "{at}");
                    if !NAME {
                        let applied = with(None, &for_texts).apply(&[], stop).unwrap();
                        assert_eq!(published(applied), accepted && image, "{at}");
                    }
                });
            }
        }
    }
    check::<false>(TextClass::Spelled);
    check::<true>(TextClass::Name);
}

/// `spec/landed/migrate/WP-990.md` §1, §2: a reader that verify cannot decide is accepted for
/// its texts beside a row that is a finding, and each such row is told. So is one of whose
/// rows verify did not write each, but not where verify refuses it.
#[test]
fn wp990_a_finding_beside_the_texts_is_overruled_and_told() {
    let told = |findings: Vec<Finding>, more: u64, more_of: fn(&mut Measured)| {
        let change = |of: &mut Refused| {
            (of.findings, of.more, of.more_of) = (findings, more, more_of);
        };
        with_refused(change, |judged, stop| match judged.apply(&[], stop).unwrap() {
            Applied::Accepted(waived, over) => {
                assert_eq!(waived.readers(), BTreeSet::from([READER]));
                let texts: Vec<_> = over.accepted.keys().copied().collect();
                assert_eq!(over.for_texts, texts.into_iter().collect());
                let rows = over.accepted.into_values().flat_map(|(_, rows)| rows);
                Some(rows.map(|row| row.kind).collect::<Vec<_>>())
            }
            Applied::Refused(_, over, by_rule) => {
                assert!(over.accepted.is_empty() && over.for_texts.is_empty());
                assert!(by_rule.is_empty());
                None
            }
            Applied::Wrong(_, why, _) => panic!("{why}"),
        })
    };
    let finding = |m: &mut Measured| {
        emitted(m);
        let place = Some(Place::At(b"/src/t.h".to_vec(), 7));
        m.rows.add(READER, OTHER, "finding", Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind: ("finding", None), place });
    };
    let open = || open_finding(FindingKind::Indeterminate, 3, 4);
    let changed = || open_finding(FindingKind::Changed, 2, 3);
    let kinds = |kinds: &[&str]| Some(kinds.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>());
    assert_eq!(told(vec![open()], 0, emitted), kinds(&[]), "nothing refuses it");
    assert_eq!(told(vec![changed(), open()], 0, finding), kinds(&["Changed"]));
    assert_eq!(told(vec![changed()], 5, finding), kinds(&["Changed", "More"]));
    // What is left undecided comes last, so no other row is missing here.
    assert_eq!(told(vec![changed(), open()], 5, finding), kinds(&["Changed"]));
    let binding = |m: &mut Measured| {
        emitted(m);
        m.rows.add(READER, OTHER, "binding", Value::Null);
    };
    assert_eq!(told(vec![changed()], 0, binding), None, "a name that the image binds anew");
    let refused = |m: &mut Measured| {
        let over = second::tests::over(READER, UnitVerdict::EqualInCore, None).unwrap();
        let texts = [text_row(Components::SPELLED_TEXT)].into();
        m.verdict.over.insert(READER, Over { texts, ..over });
    };
    assert_eq!(told(vec![changed()], 0, refused), kinds(&["Changed"]));
    assert_eq!(told(vec![changed()], 5, refused), None, "a row that nobody wrote");
}

/// WP-979: a reader in which a name finds another entity is not offered to the line
/// `waive-class name-text`, though only a name's text differs in its digest. Also where the
/// digest judges: it is not equal here (WP-1128).
#[test]
fn wp979_a_collision_is_not_offered_as_a_name_in_a_string() {
    let named = |name: &str| {
        let name = name.as_bytes().to_vec();
        let of = Name::Identifier(name.clone());
        (
            vec![],
            Designator { scope: vec![], name: of, spelling: name, how: DesignatorHow::Declared },
        )
    };
    let row = text_row(Components::NAME_TEXT);
    let offered = |only, more_of: fn(&mut Measured)| {
        let change = |of: &mut Refused| {
            of.only = only;
            of.findings = vec![open_finding(FindingKind::Changed, 2, 3)];
            of.table.names.extend([(MOVER, named("f")), (FOUND, named("f"))]);
            of.movers.insert(MOVER);
            of.more_of = more_of;
            let over = second::tests::over(READER, UnitVerdict::EqualInCore, None).unwrap();
            of.over = Some(Over { texts: [row.clone()].into(), ..over });
        };
        with_refused(change, |judged, _| {
            let index = Index::new(judged.m, &judged.p.ladders, &[]);
            let rows = judged.own_rows(READER, &index, None);
            let collides = rows.iter().any(|row| row.class == Class::Binding);
            (collides, judged.changed_texts(READER, &index).unwrap().is_some())
        })
    };
    for only in [false, true] {
        assert_eq!(offered(only, |_| ()), (false, true));
        assert_eq!(offered(only, |m| m.found.push(found(FOUND))), (true, false));
    }
}

/// `spec/landed/migrate/WP-1128.md` §1: where the digest judges, an equal one accepts a
/// reader in which a name finds another entity of the same name, and says what it finds.
/// Nothing else that speaks against the reader is settled by that.
#[test]
fn wp1128_an_equal_digest_settles_a_name_that_finds_another_entity() {
    let named = |name: &str| {
        let name = name.as_bytes().to_vec();
        let of = Name::Identifier(name.clone());
        (
            vec![],
            Designator { scope: vec![], name: of, spelling: name, how: DesignatorHow::Declared },
        )
    };
    let finds = |only, change: Change<'_>| {
        overruled(|of| {
            of.only = only;
            of.table.names.extend([(MOVER, named("f")), (FOUND, named("f"))]);
            of.movers.insert(MOVER);
            of.more_of = |m| m.found.push(Found { name: "neu::f".into(), ..found(FOUND) });
            change(of);
        })
    };
    let all = ["Changed f", "Changed g", "denotes_other neu::f"].map(str::to_owned);
    assert_eq!(finds(true, &|_| ()), Ok(all.to_vec()));
    let refused = |what: &str, only, change: Change<'_>, part: &str| {
        let why = finds(only, change).expect_err(what);
        assert!(why.contains(part), "{what}: {why}");
    };
    refused("another judge", false, &|_| (), "an item of class collision/binding");
    refused("a row that is not written", true, &|of| of.more = 1, "not every row of it is");
    refused("no verdict", true, &|of| of.lost = true, "it has no verdict");
    refused("more than rows", true, &|of| of.by_rows = false, "more against it than rows");
    refused("an image that is wrong", true, &|of| of.but_for = None, IMAGE);
    let split: fn(&mut Measured) = |m| {
        m.found.push(found(FOUND));
        let (kind, place) = ((issues::SPLIT, None), Some(Place::Key(MOVER)));
        m.rows.add(READER, OTHER, issues::SPLIT, Value::Null);
        m.rows.place(OTHER, RowId { reader: READER, kind, place });
    };
    refused("a split unit", true, &|of| of.more_of = split, "more against it than rows");
    // Two declarations of one name, and a spelling, are no such name.
    let bars = |class| {
        let change = |of: &mut Refused| {
            of.only = true;
            of.findings = vec![open_finding(FindingKind::Changed, 2, 3)];
            of.over = second::tests::over(READER, UnitVerdict::Equal, None);
        };
        let row = Row::new(None, class, "a cause");
        with_refused(change, |judged, _| judged.by_proof(READER, &[row]).unwrap().is_err())
    };
    assert!(!bars(Class::Binding));
    for class in [Class::Declaration, Class::Spelling, Class::Unattributed] {
        assert!(bars(class), "{}", class.name());
    }
    // Without a finding the name alone is what refuses the reader, and it is told.
    let alone = finds(true, &|of| of.findings.retain(|f| f.kind == FindingKind::Indeterminate));
    assert_eq!(alone, Ok(vec!["denotes_other neu::f".to_owned()]));
    // A reader that verify accepts is no reader of its rows, and no row of it has to be
    // written. The name is told of it too, and a split unit speaks against it as well.
    let accept = |of: &mut Refused| {
        (of.by_rows, of.more) = (false, 1);
        of.over.as_mut().unwrap().by_records = false;
    };
    assert_eq!(finds(true, &accept), Ok(all.to_vec()));
    let both = |of: &mut Refused| (accept(of), of.more_of = split).0;
    refused("a split unit of an accepted reader", true, &both, "more against it than rows");
    refused("another judge of an accepted reader", false, &accept, "of class collision/binding");
    // But that it is refused for a name has to be recorded.
    let unnamed = |of: &mut Refused| {
        accept(of);
        of.findings.retain(|f| f.kind == FindingKind::Indeterminate);
        of.more_of = |_| ();
    };
    refused("no name of an accepted reader", true, &unnamed, "not every row of it is recorded");
    for unit in [UnitVerdict::EqualInCore, UnitVerdict::Different, UnitVerdict::Unknown] {
        let said = finds(true, &|of| of.over = second::tests::over(READER, unit, None));
        assert_eq!(said, Ok(vec![]), "{unit:?}");
    }
}

const THERE: Digest = Digest([0x13; 32]);

/// A declaration at `at` of the image. `source` is its unit before the edits, and the key
/// that the rule gives it.
fn declared(kind: KeyKind, name: &str, at: u64, key: Digest, source: [Digest; 2]) -> Declared {
    let place = (b"/s/a".to_vec(), at);
    let source = Some(slip_kiln::diagnostics::Ruled { unit: source[0], key: source[1] });
    Declared { written: place.clone(), expanded: place, key, kind, name: name.into(), source }
}

/// The movers, and the names that they meet, if an error at the first of `twice` shows a
/// namespace beside another entity. `MOVER` is a namespace of the moving root.
fn beside(twice: Vec<Declared>) -> Option<(BTreeSet<Digest>, Vec<String>)> {
    let image = Some(twice[0].written.clone());
    let about = About { image, twice, ..About::default() };
    of(&nothing(), &Physical::default(), |judged| {
        let openings = BTreeSet::from([(b"/s/a".to_vec(), 7)]);
        let space = spaces::Space { name: "legacy::format".into(), openings, ..Default::default() };
        assert!(judged.spaces.set(BTreeMap::from([(MOVER, space)])).is_ok());
        let two = judged.beside_namespace(&about)?;
        Some((two.movers, two.met.into_values().map(|met| met.name).collect()))
    })
}

/// `spec/landed/migrate/WP-997.md` §1: the rule gives the mover the key that its
/// declaration has in the image, and the other keeps its own.
#[test]
fn wp997_a_declaration_with_another_key_than_the_rule_gives_shows_no_collision() {
    let opening = |ruled| declared(KeyKind::Namespace, "acme::format", 7, FOUND, [MOVER, ruled]);
    let other = |ruled| declared(KeyKind::Function, "acme::format(int)", 3, THERE, [THERE, ruled]);
    let both = beside(vec![opening(FOUND), other(THERE)]);
    assert_eq!(both, Some((BTreeSet::from([MOVER]), vec!["acme::format(int)".into()])));
    assert_eq!(beside(vec![opening(OTHER), other(THERE)]), None);
    assert_eq!(beside(vec![opening(FOUND), other(OTHER)]), None);
}

/// §1: the two have one name. One that only starts with that of the namespace is another.
#[test]
fn wp997_a_name_that_starts_with_that_of_the_namespace_is_another_name() {
    let opening = declared(KeyKind::Namespace, "acme::format", 7, FOUND, [MOVER, FOUND]);
    let other = |kind, name| declared(kind, name, 3, THERE, [THERE; 2]);
    for (kind, longer, same) in [
        (KeyKind::Function, "acme::formatter(int)", "acme::format(int)"),
        (KeyKind::Class, "acme::formatter", "acme::format"),
    ] {
        let longer = other(kind, longer);
        assert_eq!(beside(vec![opening.clone(), longer.clone()]), None, "{}", longer.name);
        // It is not taken for the one that is there too.
        let found = beside(vec![opening.clone(), longer, other(kind, same)]);
        assert_eq!(found, Some((BTreeSet::from([MOVER]), vec![same.to_owned()])));
    }
}

/// §1: one of the two moves. The other entity is the mover only if the image moves it.
#[test]
fn wp997_an_entity_that_does_not_move_is_no_mover_beside_a_namespace() {
    let opening = declared(KeyKind::Namespace, "acme::format", 7, THERE, [THERE; 2]);
    let other = |unit| declared(KeyKind::Class, "acme::format", 3, FOUND, [unit, FOUND]);
    let moves = beside(vec![opening.clone(), other(OTHER)]);
    assert_eq!(moves, Some((BTreeSet::from([OTHER]), vec!["acme::format".into()])));
    assert_eq!(beside(vec![opening, other(FOUND)]), None);
}

/// WP-1045: an entity that is found in another way comes after the directive only for the
/// readers that the directive concerns. One more reader has another cause.
#[test]
fn wp1045_an_item_comes_after_a_directive_only_with_no_reader_of_its_own() {
    let row = |n, kind: &str, lo| {
        let mut row = Row::new(Some(reader(n)), Class::Proof, kind);
        row.at = Some(At::Offset(b"/s/a".to_vec(), lo));
        row
    };
    let after = |users: &[u8]| {
        let directive = [1, 2].map(|n| {
            let nominees = BTreeSet::from(["neu".to_owned()]);
            Row { nominees, ..row(n, DIRECTIVE, 7) }
        });
        let user = |n: &u8| Row { subjects: BTreeSet::from([MOVER]), ..row(*n, "function", 20) };
        let mut items = group(directive.into_iter().chain(users.iter().map(user)).collect(), &name);
        assert_eq!(items.len(), 2);
        // The entity is `neu::f`.
        let m = Measured { found: vec![found(MOVER)], ..nothing() };
        of(&m, &Physical::default(), |judged| judged.after_directives(&mut items));
        let of = |kind| items.iter().find(|item| item.row.kind == kind).unwrap();
        assert_eq!(of(DIRECTIVE).after, None);
        of("function").after.as_ref().map(|id| *id == of(DIRECTIVE).id)
    };
    assert_eq!(after(&[1]), Some(true));
    assert_eq!(after(&[1, 2]), Some(true));
    assert_eq!(after(&[1, 3]), None);
    assert_eq!(after(&[3]), None);
}

/// WP-1045: what a name of a directive finds is no other entity: neither of the two names of
/// a pair says so. Any other name does.
#[test]
fn wp1045_what_a_directive_finds_is_no_other_entity() {
    let names = [16, 23, 40].map(|at| {
        let path = b"/src/n.cpp".to_vec();
        Found { path, at, image: at, ..found(FOUND) }
    });
    let places = with_table(&one_directive(), projection(), |engine| {
        let names = engine.of_names(names.into(), &[at(16), second_name(), at(40)]);
        names.iter().map(|name| name.at).collect::<Vec<_>>()
    });
    assert_eq!(places, [40]);
}
