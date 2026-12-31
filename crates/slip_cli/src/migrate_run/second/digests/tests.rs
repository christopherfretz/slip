use std::collections::BTreeSet;

use slip_model::outcome_digest::{Components, OutcomeRow};
use slip_model::verdict::FindingKind;
use slip_verify::run::migration::{JudgedRow, RowClass};

use super::super::settle_by_digest;
use super::super::tests::{observer as made_observer, over_of};
use super::super::{NOT_CLOSED, OpenRows, Opened, Over, Overruled, Refusing, Said, Verdict};
use super::*;

fn observer(main: &str) -> Observer {
    let mut observer = made_observer();
    observer.main.path = main.into();
    observer
}

/// What a made row or unit that is not known says.
const OPEN: &str = "a made reason";

/// What the front end says of a unit of functions, one live row for each of `rows`.
fn made(unit: UnitVerdict, rows: &[RowVerdict]) -> OutcomeDigest {
    let mut said = OutcomeDigest { unit, ..OutcomeDigest::unknown("") };
    for (n, &verdict) in rows.iter().enumerate() {
        said.live.add(verdict);
        if verdict == RowVerdict::Equal {
            continue;
        }
        let open = verdict == RowVerdict::Unknown;
        said.rows.push(OutcomeRow {
            kind: RowKind::Function,
            verdict,
            components: Components {
                position: verdict == RowVerdict::EqualInCore,
                ..Components::default()
            },
            reason: if open { OPEN.to_owned() } else { String::new() },
            name: format!("old::f{n}()"),
            file: b"/s/a.h".to_vec(),
            offset: 10,
            key: Some(n as u128 + 1),
        });
    }
    if said.live.unknown > 0 {
        said.reasons = vec![(OPEN.to_owned(), said.live.unknown)];
    }
    said
}

fn equal() -> OutcomeDigest {
    made(UnitVerdict::Equal, &[RowVerdict::Equal])
}

const ALL: [DigestUse; 2] = [DigestUse::First, DigestUse::Only];

/// What becomes of one reader.
#[derive(Debug, PartialEq, Eq)]
enum End {
    Accepted,
    /// The compiled comparison is asked.
    Compiled,
    Refused(Kind),
    /// Refused for this, though the digest is equal.
    Barred(String),
}

struct Asked {
    end: End,
    /// Whether verify's list has the reader still.
    unaccepted: bool,
    /// Whether it is counted as one that verify's records accept and the digest is
    /// against, and as one that it does not know.
    told: [bool; 2],
    words: String,
}

/// `marked`: verify cannot decide the reader. `changes`: it reads a file that
/// the image changes.
fn ask(
    said: &OutcomeDigest,
    how: (DigestUse, bool, bool),
    (marked, changes): (bool, bool),
) -> Asked {
    let rows = OpenRows { equal: 1, differing: Vec::new() };
    ask_of(said, how, marked.then_some(rows), changes)
}

/// `open`: the rows that verify cannot decide, if there are any.
fn ask_of(
    said: &OutcomeDigest,
    (uses, closed_world, hold): (DigestUse, bool, bool),
    open: Option<OpenRows>,
    changes: bool,
) -> Asked {
    let observer = observer("/s/a.cpp");
    let id = observer.id;
    let mut digests = BTreeMap::from([(id, Digested::of(said, true))]);
    let mut verdict = Verdict::default();
    if let Some(rows) = open {
        verdict.undecided.insert(id, rows);
        verdict.unaccepted.insert(id);
    }
    let edits = BTreeSet::from(["/s/a.h".into()]);
    let inputs = BTreeSet::from([if changes { b"/s/a.h" } else { b"/s/b.h" }.to_vec()]);
    let readers = [Opened { observer: &observer, inputs: Some(&inputs) }];
    let how = (uses, closed_world, hold);
    let settled = settle_by_digest(how, &mut digests, (&readers, &edits), &mut verdict);
    assert_eq!(settled.unread.contains(&id), !changes);
    let end = if settled.accepted.contains(&id) {
        End::Accepted
    } else if settled.refused.contains(&id) {
        End::Refused(digests[&id].kind.unwrap())
    } else if let Some(why) = settled.barred.get(&id) {
        assert_eq!(digests[&id].kind, None);
        End::Barred(why.clone())
    } else {
        End::Compiled
    };
    Asked {
        end,
        unaccepted: verdict.unaccepted.contains(&id),
        told: [&settled.over_records, &settled.not_known].map(|of| of.contains(&id)),
        words: digests[&id].words(),
    }
}

/// Only `equal` accepts a reader, whether verify can decide it or not. Any
/// other verdict leaves it to the compiler with `first`, and refuses it with
/// `only`.
#[test]
fn wp953_only_an_equal_digest_accepts() {
    use RowVerdict::{Added, Different, Equal, EqualInCore, Removed, Unknown};
    let mut not_live = equal();
    not_live.not_live.add(Different);
    let cases = [
        (equal(), None),
        (not_live, None),
        (made(UnitVerdict::EqualInCore, &[EqualInCore]), Some(Kind::Different)),
        (made(UnitVerdict::Different, &[Different]), Some(Kind::Different)),
        (made(UnitVerdict::Different, &[Equal, Added]), Some(Kind::Different)),
        (made(UnitVerdict::Different, &[Equal, Removed]), Some(Kind::Different)),
        (made(UnitVerdict::Unknown, &[Equal, Unknown]), Some(Kind::Unknown)),
        (OutcomeDigest::unknown(OPEN), Some(Kind::Unknown)),
    ];
    for (n, (said, refused)) in cases.into_iter().enumerate() {
        for uses in ALL {
            for marked in [false, true] {
                let asked = ask(&said, (uses, true, false), (marked, true));
                let end = match refused {
                    None => End::Accepted,
                    Some(_) if uses == DigestUse::First => End::Compiled,
                    Some(kind) => End::Refused(kind),
                };
                let at = format!("{n} {uses:?} {marked} {}", asked.words);
                assert_eq!(asked.end, end, "{at}");
                assert_eq!(asked.unaccepted, marked && refused.is_some(), "{at}");
            }
        }
    }
}

/// Who is asked: each of the readers without a digest, those that it does not
/// accept with `first`, none with `only`, and each again for the cross-check.
#[test]
fn wp953_the_cross_check_asks_about_every_reader() {
    use DigestUse::{First, Off, Only};
    let asks = |digest, cross_check| {
        let how = Use { digest, cross_check };
        [true, false].map(|accepted| how.asks_compiler(accepted))
    };
    assert_eq!(
        [Off, First, Only].map(|uses| asks(uses, false)),
        [[true, true], [false, true], [false, false]]
    );
    for uses in ALL {
        assert_eq!(asks(uses, true), [true, true], "{uses:?}");
    }
}

/// A reader that verify cannot decide needs the closed world here too. The reason
/// is that, and not what an equal digest does not say.
#[test]
fn wp953_an_undecided_reader_needs_the_closed_world() {
    let end = |uses, marked| ask(&equal(), (uses, false, false), (marked, true)).end;
    assert_eq!(end(DigestUse::First, true), End::Compiled);
    assert_eq!(end(DigestUse::Only, true), End::Barred(NOT_CLOSED.to_owned()));
    for uses in ALL {
        assert_eq!(end(uses, false), End::Accepted);
    }
    // One that is not equal is refused for that.
    let different = made(UnitVerdict::Different, &[RowVerdict::Different]);
    let end = ask(&different, (DigestUse::Only, false, false), (true, true)).end;
    assert_eq!(end, End::Refused(Kind::Different));
}

/// `--hold-unseen-rows` holds a reader that the digest would accept, for a row that
/// its own code may not show.
#[test]
fn wp953_an_unseen_row_holds_an_equal_digest() {
    let row = |class| JudgedRow {
        key: Digest([3; 32]),
        kind: FindingKind::DerivedChanged,
        assertion: false,
        name: "f<int>".into(),
        class,
        file: b"/s/a.h".to_vec(),
        line: 7,
        why: String::new(),
        further: false,
    };
    for uses in ALL {
        let end = |class, hold| {
            let rows = OpenRows { equal: 0, differing: vec![row(class)] };
            ask_of(&equal(), (uses, true, hold), Some(rows), true)
        };
        for (class, hold) in [(RowClass::Class, false), (RowClass::Compiled, true)] {
            assert_eq!(end(class, hold).end, End::Accepted, "{uses:?} {class:?}");
        }
        let held = end(RowClass::Class, true);
        assert!(held.unaccepted, "{uses:?}");
        match held.end {
            End::Compiled if uses == DigestUse::First => {}
            End::Barred(why) if uses == DigestUse::Only => {
                assert!(why.starts_with("--hold-unseen-rows: 1 row(s)"), "{why}");
            }
            end => panic!("{uses:?}: {end:?}"),
        }
    }
}

/// The three ends of a cross-check that refuses, each with its kind and words.
#[test]
fn wp953_a_cross_check_has_three_ends() {
    let end = |differs, failed| {
        let kind = Kind::of_check(differs, failed);
        assert!(kind.is_of_check());
        (kind.name(), kind.check_words("G", "W"))
    };
    let of = |kind, words: &str| (kind, words.to_owned());
    assert_eq!(end(true, false), of("digest_disagrees", "G, compiled code differs: W"));
    assert_eq!(
        end(false, true),
        of("cross_check_failed", "G, and the compiler of the cross-check failed: W")
    );
    assert_eq!(
        end(false, false),
        of("cross_check_unanswered", "G, and the cross-check has no answer: W")
    );
    assert!(![Kind::Different, Kind::Unknown].iter().any(|kind| kind.is_of_check()));
}

/// What the digest has against a reader is evidence beside the reasons of others,
/// and an equal one is none.
#[test]
fn wp953_an_equal_digest_is_nothing_against_a_reader() {
    let beside =
        |said: &OutcomeDigest| Digested::of(said, true).beside().map(|said| said.kind.unwrap());
    assert_eq!(beside(&equal()), None);
    assert_eq!(beside(&OutcomeDigest::unknown(OPEN)), Some(Kind::Unknown));
    let core = made(UnitVerdict::EqualInCore, &[RowVerdict::EqualInCore]);
    assert_eq!(beside(&core), Some(Kind::Different));
    let checked = Digested { kind: Some(Kind::CheckFailed), ..Digested::of(&equal(), true) };
    assert_eq!(checked.beside(), Some(checked));
}

/// No compiler is asked about a reader of nothing that the image changes, and
/// neither is the digest: it does not refuse it, and its word does not count.
#[test]
fn wp953_a_reader_without_a_changed_file_is_not_asked_about() {
    for said in [equal(), OutcomeDigest::unknown(OPEN)] {
        for uses in ALL {
            for marked in [false, true] {
                let asked = ask(&said, (uses, true, false), (marked, false));
                assert_eq!((asked.end, asked.unaccepted), (End::Compiled, marked), "{uses:?}");
            }
        }
    }
}

#[test]
fn wp953_the_words_name_the_row_and_the_reason() {
    let words = |said: &OutcomeDigest| Digested::of(said, true).words();
    assert_eq!(
        words(&made(UnitVerdict::Different, &[RowVerdict::Different])),
        "the outcome digest is different: 1 live row(s) are not equal, first function \
         `old::f0()` different"
    );
    assert_eq!(
        words(&made(UnitVerdict::EqualInCore, &[RowVerdict::EqualInCore])),
        "the outcome digest is equal in core: 1 live row(s) are not equal, first function \
         `old::f0()` equal in core but for position"
    );
    let said = OutcomeDigest::unknown(OPEN);
    assert_eq!(words(&said), format!("the outcome digest is unknown: {OPEN}"));
}

/// Every reader is in one field, and the first one that the records accept and
/// the digest does not is named.
#[test]
fn wp953_the_table_has_every_reader() {
    let equal = equal();
    let different = made(UnitVerdict::Different, &[RowVerdict::Different]);
    let open = made(UnitVerdict::Unknown, &[RowVerdict::Unknown; 2]);
    let mut table = Table::default();
    let reader = |main| observer(main);
    table.add(&reader("/s/a.cpp"), Records::Accepted, Ok(&equal));
    table.add(&reader("/s/b.cpp"), Records::Undecided, Ok(&different));
    table.add(&reader("/s/c.cpp"), Records::Accepted, Ok(&different));
    table.add(&reader("/s/d.cpp"), Records::Accepted, Ok(&different));
    table.add(&reader("/s/e.cpp"), Records::Refused, Ok(&open));
    table.add(&reader("/s/f.cpp"), Records::Accepted, Err("no digest"));
    assert_eq!(table.counts, [[1, 0, 2, 1], [0, 0, 1, 0], [0, 0, 0, 1]]);
    let [parts, hole] = &table.lines()[..] else { panic!() };
    assert_eq!(
        parts,
        "outcome digest by the word of the records: accepted 1 equal, 0 equal in core, 2 \
         different, 1 unknown; undecided 0 equal, 0 equal in core, 1 different, 0 unknown; \
         refused 0 equal, 0 equal in core, 0 different, 1 unknown"
    );
    assert_eq!(
        hole,
        "accepted by records, digest different: 2 reader(s), first /s/c.cpp: the outcome digest \
         is different: 1 live row(s) are not equal, first function `old::f0()` different"
    );
    let reasons = table.json().into_iter().find(|(name, _)| *name == "digest_unknown_reasons");
    let of = |v: &Value, key: &str| v.get(key).cloned().unwrap();
    let reasons = reasons.unwrap().1;
    let [first, second] = reasons.as_array().unwrap() else { panic!("{reasons:?}") };
    assert_eq!(
        (of(first, "reason").as_str(), of(first, "rows").as_u64()),
        (Some("no digest"), Some(0))
    );
    assert_eq!(of(second, "reason").as_str(), Some(OPEN));
    assert_eq!((of(second, "rows").as_u64(), of(second, "readers").as_u64()), (Some(2), Some(1)));
}

/// More reasons of rows than the summary lists hide no reason of a unit, and each
/// panic is there with its reader, whatever the records say of it.
#[test]
fn wp953_the_reason_of_a_unit_is_never_cut() {
    let mut table = Table::default();
    let mut rows = made(UnitVerdict::Unknown, &[RowVerdict::Unknown]);
    rows.reasons = (0..REASONS + 5).map(|n| (format!("row {n:02}"), 9)).collect();
    table.add(&observer("/s/rows.cpp"), Records::Accepted, Ok(&rows));
    assert!(!table.json().iter().any(|(name, _)| *name == "digest_panics"));
    let unit = |main: &str, records, why: &str| {
        table.add(&observer(main), records, Ok(&OutcomeDigest::unknown(why)));
    };
    let mut unit = unit;
    unit("/s/a.cpp", Records::Accepted, "panicked: one");
    unit("/s/b.cpp", Records::Refused, "panicked: two");
    for main in ["/s/c.cpp", "/s/d.cpp"] {
        unit(main, Records::Undecided, "image: UnitHasErrors");
    }
    let field = |name| table.json().into_iter().find(|(key, _)| *key == name).unwrap().1;
    let words = |of: &Value, key| of.get(key).and_then(Value::as_str).unwrap().to_owned();
    let reasons = field("digest_unknown_reasons");
    let reasons = reasons.as_array().unwrap();
    assert_eq!(reasons.len(), 3 + REASONS);
    let first = reasons[..4].iter().map(|of| {
        let count = |key| of.get(key).and_then(Value::as_u64).unwrap();
        (words(of, "reason"), count("rows"), count("readers"))
    });
    let want = [
        ("image: UnitHasErrors", 0, 2),
        ("panicked: one", 0, 1),
        ("panicked: two", 0, 1),
        ("row 00", 9, 1),
    ];
    assert_eq!(first.collect::<Vec<_>>(), want.map(|(why, a, b)| (why.to_owned(), a, b)));
    let panics = field("digest_panics");
    let panics =
        panics.as_array().unwrap().iter().map(|of| [words(of, "main"), words(of, "message")]);
    let want = [["/s/a.cpp", "one"], ["/s/b.cpp", "two"]];
    assert_eq!(panics.collect::<Vec<_>>(), want.map(|of| of.map(str::to_owned)));
}

#[test]
fn wp966_counts_owners_and_distinguishes_map_refusals() {
    let mut table = Table::default();
    // The kind of a collision is counted without what it carries.
    for (kind, said) in [
        ("Clash", &["DestinationCollision Clash"][..]),
        (
            "OneEntity",
            &[
                "DestinationCollision OneEntity(Function)",
                "DestinationCollision OneEntity(Variable)",
                "DestinationCollision OneEntity(ClassOrEnum)",
                "DestinationCollision OneEntity(TypedefName)",
                "DestinationCollision OneEntity(NamespaceAlias)",
            ],
        ),
        ("SpecializationMayRebind", &["DestinationCollision SpecializationMayRebind"]),
        ("DestinationAmbiguous", &["DestinationAmbiguous"]),
        ("DestinationInlineMismatch", &["DestinationInlineMismatch"]),
        ("Unkeyable", &["Unkeyable"]),
    ] {
        for said in said {
            let names = if kind == "Unkeyable" { "" } else { ": `a(int)` and `b(int)`" };
            let why = format!("source: the front end refuses the move of the plan: {said}{names}");
            let said = OutcomeDigest::unknown(&why);
            table.add(&observer("/s/a.cpp"), Records::Undecided, Ok(&said));
        }
        assert_eq!(table.refusals.get(kind), Some(&(said.len() as u64)), "{:?}", table.refusals);
    }
    assert_eq!(table.refusals.len(), 6, "{:?}", table.refusals);
    let name = "map_entries_dropped_not_at_namespace_scope.cxxrecord".to_owned();
    table.count_dropped(&[slip_model::Counter { name, value: 3 }]);
    assert_eq!(table.dropped["cxxrecord"], 3);
    let total = table
        .json()
        .into_iter()
        .find(|(k, _)| *k == "map_entries_dropped_not_at_namespace_scope")
        .unwrap();
    assert_eq!(total.1.as_u64(), Some(3));
}

/// WP-978 §1, R3. One entity that the image alone has. In the first reader it is not
/// live: the reader is equal, and the summary has the count. In the second it is, and
/// the digest accepts nothing.
#[test]
fn wp978_an_added_row_counts_where_it_is_not_live_and_decides_where_it_is() {
    for verdict in [RowVerdict::Added, RowVerdict::Removed] {
        let mut without = equal();
        without.not_live.add(verdict);
        let with = made(UnitVerdict::Different, &[RowVerdict::Equal, verdict]);
        let mut table = Table::default();
        for (main, said) in [("/s/a.cpp", &without), ("/s/b.cpp", &with)] {
            table.add(&observer(main), Records::Undecided, Ok(said));
        }
        assert_eq!(table.counts[Records::Undecided as usize], [1, 0, 1, 0]);
        let (_, count) =
            table.json().into_iter().find(|(k, _)| *k == "digest_rows_not_live_unequal").unwrap();
        let of = |key| count.get(key).and_then(Value::as_u64);
        assert_eq!((of("readers"), of(verdict_name(verdict))), (Some(1), Some(1)), "{count:?}");
        let end = |said| ask(said, (DigestUse::First, true, false), (true, true)).end;
        assert_eq!((end(&without), end(&with)), (End::Accepted, End::Compiled));
    }
}

/// WP-978 §1, R4. The message names one row. Where the unit is not known it is one that
/// has the reason, wherever the row stands. In a unit with another verdict it is the
/// first row that names a difference, as before.
#[test]
fn wp978_the_message_has_the_reason_of_an_unknown() {
    use RowVerdict::{Different, EqualInCore, Unknown};
    let words = |unit, rows: &[RowVerdict]| Digested::of(&made(unit, rows), true).words();
    for rows in [[Unknown, EqualInCore], [EqualInCore, Unknown]] {
        let open = words(UnitVerdict::Unknown, &rows);
        assert!(open.contains(OPEN), "{rows:?}: {open}");
    }
    for rows in [[Unknown, Different], [Different, Unknown]] {
        let different = words(UnitVerdict::Different, &rows);
        assert!(different.ends_with(" different"), "{rows:?}: {different}");
    }
}

/// A unit that is equal in core, with a live row for each of `rows`.
fn core(rows: &[Components]) -> OutcomeDigest {
    let mut said = made(UnitVerdict::EqualInCore, &vec![RowVerdict::EqualInCore; rows.len()]);
    for (row, components) in said.rows.iter_mut().zip(rows) {
        row.components = *components;
    }
    said
}

const SPELLED: Components = Components::SPELLED_TEXT;
const BOTH: Components = Components { spelled_text: true, ..Components::NAME_TEXT };
const NAME: Components = Components::NAME_TEXT;

/// `spec/landed/migrate/WP-963.md` §2, `spec/landed/migrate/WP-982.md` §1: the text of a
/// string is the one thing that can differ, in every row, and the front end has nothing
/// against the unit besides.
#[test]
fn wp963_only_rows_that_differ_by_a_text_alone_are_of_a_class() {
    use RowVerdict::{Added, Different, EqualInCore, Removed, Unknown};
    let of = |said: &OutcomeDigest| Digested::of(said, true).texts.len();
    for class in [NAME, SPELLED, BOTH] {
        let mut rows = core(&[class, class]);
        rows.live.add(RowVerdict::Equal);
        rows.not_live.add(Different);
        assert_eq!(of(&rows), 2);

        let position = Components { position: true, ..Components::default() };
        for (what, other) in [
            ("position", position),
            ("position in the row", Components { position: true, ..class }),
            ("nothing that is named", Components::default()),
        ] {
            assert_eq!(of(&core(&[other])), 0, "{what} alone");
            assert_eq!(of(&core(&[class, other])), 0, "{what} beside {class:?}");
        }
        for other in [Different, Added, Removed, Unknown] {
            // Whatever the unit says, the row decides.
            for unit in [UnitVerdict::EqualInCore, UnitVerdict::Different, UnitVerdict::Unknown] {
                let mut said = made(unit, &[EqualInCore, other]);
                said.rows[0].components = class;
                assert_eq!(of(&said), 0, "{other:?} in {unit:?}");
            }
        }
        for unit in [UnitVerdict::Equal, UnitVerdict::Different, UnitVerdict::Unknown] {
            assert_eq!(of(&OutcomeDigest { unit, ..core(&[class]) }), 0, "{unit:?}");
        }
        let started = OutcomeDigest { reason: "in another order".into(), ..core(&[class]) };
        assert_eq!(of(&started), 0);
        let mut more = core(&[class]);
        more.live.add(EqualInCore);
        assert_eq!(of(&more), 0, "a row that is not listed");
    }
    assert_eq!(of(&core(&[])), 0);
    assert_eq!(of(&equal()), 0);
}

/// `spec/landed/migrate/WP-982.md` §1: without the table of the literals that builtin
/// macros made a place can be in a `spelled_text`, so it says nothing. One text made from a
/// name asks for the line.
#[test]
fn wp982_a_spelled_text_counts_only_if_places_are_told_from_it() {
    use super::super::TextClass::{Name, Spelled};
    let class = |rows: &[Components], told| TextClass::of(&Digested::of(&core(rows), told).texts);
    for (rows, with, without) in [
        (&[SPELLED][..], Some(Spelled), None),
        (&[SPELLED, SPELLED], Some(Spelled), None),
        (&[NAME], Some(Name), Some(Name)),
        (&[SPELLED, NAME], Some(Name), None),
        (&[BOTH], Some(Name), None),
        (&[SPELLED, BOTH], Some(Name), None),
        (&[], None, None),
    ] {
        assert_eq!((class(rows, true), class(rows, false)), (with, without), "{rows:?}");
    }
}

/// §2: with `first` the command's own compiler has to find that only strings differ.
/// With `only` it need not be asked, and what it says against the reader still counts.
#[test]
fn wp963_the_compiled_comparison_has_to_agree() {
    use super::super::tests::{said as answer, same};
    use super::super::{Answer, Left, Same, by_texts};
    let digest = Digested::of(&core(&[NAME]), true);
    let strings = |to: bool| {
        let mut answer = answer("a string constant changed");
        let Answer::Refused { strings, .. } = &mut answer else { panic!() };
        *strings = to;
        answer
    };
    let accepts = |uses, answer: Option<&Answer>| {
        !by_texts(&digest, (uses, true, false), None, answer).is_empty()
    };
    for (what, answer, first, only) in [
        ("only strings differ", Some(strings(true)), true, true),
        ("the code differs", Some(strings(false)), false, false),
        ("equal", Some(same(1)), false, true),
        ("no compiler", Some(answer("no compiler")), false, true),
        ("not asked", None, false, true),
    ] {
        assert_eq!(accepts(DigestUse::First, answer.as_ref()), first, "first: {what}");
        assert_eq!(accepts(DigestUse::Only, answer.as_ref()), only, "only: {what}");
    }
    // Of a reader that verify cannot decide, what bars an equal digest bars this one.
    let open = OpenRows { equal: 1, differing: Vec::new() };
    let answer = strings(true);
    for uses in ALL {
        for (closed_world, hold, accepted) in [(true, false, true), (false, false, false)] {
            let how = (uses, closed_world, hold);
            let rows = by_texts(&digest, how, Some(Left::Rows(&open)), Some(&answer));
            assert_eq!(!rows.is_empty(), accepted, "{uses:?}, closed world: {closed_world}");
            // One that verify accepts has no rows to hold, and needs the closed world too.
            let accepted = by_texts(&digest, how, None, Some(&answer)).len();
            assert_eq!(accepted, usize::from(closed_world), "{uses:?}, {closed_world}");
        }
    }
    // Of a spelled text equal code says enough, if the command's own compiler says it.
    let spelled = Digested::of(&core(&[SPELLED]), true);
    let mixed = Digested::of(&core(&[SPELLED, NAME]), true);
    let accepts = |digest: &Digested, uses, answer: Option<&Answer>| {
        !by_texts(digest, (uses, true, false), Some(Left::Refused), answer).is_empty()
    };
    let another = |change: fn(&mut Same)| {
        let Answer::Same(mut same) = same(1) else { panic!() };
        change(&mut same);
        Some(Answer::Same(same))
    };
    for (what, answer, first, only, line) in [
        ("only strings differ", Some(strings(true)), true, true, true),
        ("the code differs", Some(strings(false)), false, false, false),
        ("equal", Some(same(1)), true, true, false),
        ("equal by another", another(|s| s.instead = Some("c++".into())), false, true, false),
        ("no changed file", another(|s| s.image_files = 0), false, true, false),
        ("not compiled", Some(Answer::NotCompiled { compiler: "c++".into() }), false, true, false),
        ("not asked", None, false, true, false),
    ] {
        let answer = answer.as_ref();
        assert_eq!(accepts(&spelled, DigestUse::First, answer), first, "first: {what}");
        assert_eq!(accepts(&spelled, DigestUse::Only, answer), only, "only: {what}");
        assert_eq!(accepts(&mixed, DigestUse::First, answer), line, "beside a name: {what}");
    }
    for how in [(DigestUse::Only, false, false), (DigestUse::Only, true, true)] {
        // An open world, and `--hold-unseen-rows`.
        for rows in [Left::Refused, Left::Rows(&open)] {
            let held = !matches!(rows, Left::Rows(_)) || !how.1;
            let rows = by_texts(&spelled, how, Some(rows), None);
            assert_eq!(rows.is_empty(), held, "{how:?}");
        }
    }
    let equal = Digested::of(&equal(), true);
    assert!(by_texts(&equal, (DigestUse::Only, true, false), None, None).is_empty());
}

/// WP-979: a reader that verify refuses is asked with what is asked of one that it
/// cannot decide. Only `equal` speaks for it: not a unit whose objects start in another
/// order, nor one with a live row that the source does not have.
#[test]
fn wp979_only_an_equal_digest_speaks_over_the_records() {
    use RowVerdict::{Added, Different, Equal, EqualInCore, Unknown};
    let reader = Digest([7; 32]);
    let order = || made(UnitVerdict::EqualInCore, &[Equal]);
    let not_equal = [
        order(),
        made(UnitVerdict::EqualInCore, &[EqualInCore]),
        made(UnitVerdict::Different, &[Equal, Added]),
        made(UnitVerdict::Different, &[Different]),
        made(UnitVerdict::Unknown, &[Equal, Unknown]),
        OutcomeDigest::unknown(OPEN),
    ];
    for uses in ALL {
        let ask = |said: &OutcomeDigest, how: (bool, bool), changes| {
            over_of(reader, said, (uses, how.0, how.1), changes)
        };
        let over = ask(&equal(), (true, false), true).unwrap();
        assert!(matches!(over.speaks(), Some(Ok(_))));
        for (n, said) in not_equal.iter().enumerate() {
            let over = ask(said, (true, false), true).unwrap();
            assert!(over.speaks().is_none(), "{uses:?} {n}");
        }
        assert!(ask(&order(), (true, false), true).unwrap().digest.texts.is_empty());
        let why = |over: Option<Over>| match over.unwrap().speaks() {
            Some(Err(why)) => why,
            other => panic!("{uses:?}: {other:?}"),
        };
        let held = why(ask(&equal(), (true, true), true));
        assert!(held.contains("`--hold-unseen-rows`"), "{held}");
        let unread = why(ask(&equal(), (true, false), false));
        assert!(unread.contains("reads no file that the image changes"), "{unread}");
        assert!(ask(&equal(), (false, false), true).is_none(), "an open world");
    }
    assert!(over_of(reader, &equal(), (DigestUse::Off, true, false), true).is_none());
}

/// Each reader is in one part, also one that the digest accepts over the records, and
/// the words about it are there only then.
#[test]
fn wp979_an_overruled_reader_is_a_part_of_its_own() {
    let [by_records, overruled, refused] = [1, 2, 3].map(|n| Digest([n; 32]));
    let row = Refusing { kind: "Changed".into(), entity: "old::f()".into() };
    let mut over = Overruled::default();
    over.accepted.insert(overruled, ("/s/b.cpp".into(), BTreeSet::from([row])));
    over.refused.insert(refused, ("/s/c.cpp".into(), "a bar".into()));
    let mut said = Said {
        readers: 3,
        asked: BTreeSet::from([by_records, refused]),
        against: BTreeSet::from([refused]),
        digests: Some(Table::default()),
        over_records: Some(over.clone()),
        ..Said::default()
    };
    said.ask_over(overruled, None);
    let parts = "3 reader(s): 1 decided_by_records, 0 decided_by_compiler_equal_rows, \
                 0 decided_by_compiler_differing_rows, 1 not_decided, 0 decided_by_digest, \
                 1 decided_by_digest_over_records";
    assert_eq!(said.decided(3).line(), parts);
    assert!(said.reading_only.contains(&overruled));
    let whole = "; 1 accepted by the outcome digest over the records; 1 refused";
    assert!(said.whose().1.ends_with(whole), "{}", said.whose().1);
    let lines = [
        "records overruled by an equal outcome digest: /s/b.cpp: 1 row(s): Changed old::f()",
        "outcome digest equal, refused all the same: /s/c.cpp: a bar",
    ];
    assert_eq!(over.lines(), lines);
}

/// A row that differs and has no known place bars an equal digest (WP-971), and so the
/// line `waive-class name-text`, also without `--hold-unseen-rows`.
#[test]
fn wp981_a_row_of_no_known_place_bars_the_line() {
    use super::super::{Left, by_texts};
    let digest = Digested::of(&core(&[NAME]), true);
    for class in RowClass::ALL {
        let row = JudgedRow {
            key: Digest([3; 32]),
            kind: FindingKind::DerivedChanged,
            assertion: false,
            name: "f<int>".into(),
            class,
            file: b"/s/a.h".to_vec(),
            line: 7,
            why: "place/none".into(),
            further: false,
        };
        let rows = OpenRows { equal: 0, differing: vec![row] };
        let how = (DigestUse::Only, true, false);
        let accepted = by_texts(&digest, how, Some(Left::Rows(&rows)), None);
        assert_eq!(accepted.is_empty(), class == RowClass::Unknown, "{class:?}");
    }
}

/// The first two rows of the table of `spec/landed/migrate/WP-984.md` §1, by made answers:
/// a reader that verify accepts and one that it cannot decide end alike. What the digest
/// refuses of the first is counted, a difference apart from what is not known.
#[test]
fn wp984_the_digest_judges_where_it_speaks() {
    use RowVerdict::{Added, Different, Equal, EqualInCore, Removed, Unknown};
    // What the front end says of a unit whose variables start in another order.
    let order = |unit, rows: &[RowVerdict]| OutcomeDigest {
        reason: "init_order: the unit starts its variables in another order, or other ones".into(),
        ..made(unit, rows)
    };
    let (different, unknown) = (Some(Kind::Different), Some(Kind::Unknown));
    let cases = [
        ("equal", equal(), None),
        ("core", made(UnitVerdict::EqualInCore, &[EqualInCore]), different),
        ("name_text without its line", core(&[NAME]), different),
        ("different", made(UnitVerdict::Different, &[Different]), different),
        ("added", made(UnitVerdict::Different, &[Equal, Added]), different),
        ("removed", made(UnitVerdict::Different, &[Removed]), different),
        ("order", order(UnitVerdict::EqualInCore, &[Equal]), different),
        ("unknown", made(UnitVerdict::Unknown, &[Equal, Unknown]), unknown),
        ("no unit", OutcomeDigest::unknown("source: UnitHasErrors"), unknown),
        ("order and unknown", order(UnitVerdict::Unknown, &[Unknown]), unknown),
    ];
    for (what, said, refused) in cases {
        for marked in [false, true] {
            let at = format!("{what}, undecided: {marked}");
            let ask = |uses, closed, hold| ask(&said, (uses, closed, hold), (marked, true));
            let only = ask(DigestUse::Only, true, false);
            assert_eq!(only.end, refused.map_or(End::Accepted, End::Refused), "{at}");
            let told = [different, unknown].map(|kind| !marked && refused == kind);
            assert_eq!(only.told, told, "{at}");
            // The other ways tell nothing of it, and `first` asks the compiler.
            let open = ask(DigestUse::Only, false, false);
            assert_eq!(open.told, [false; 2], "{at}");
            let first = ask(DigestUse::First, true, false);
            let end = if refused.is_none() { End::Accepted } else { End::Compiled };
            assert_eq!((first.end, first.told), (end, [false; 2]), "{at}");
        }
    }
}
