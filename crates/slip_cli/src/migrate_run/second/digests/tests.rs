use std::collections::BTreeSet;

use slip_model::outcome_digest::{Components, OutcomeRow};
use slip_model::verdict::FindingKind;
use slip_verify::run::migration::{JudgedRow, RowClass};

use super::super::settle_by_digest;
use super::super::tests::{observer as made_observer, over_of};
use super::super::{NOT_CLOSED, OpenRows, Over, Overruled, Reader, Refusing, Said, Verdict};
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
    /// The records' acceptance stands, though the digest does not know the reader.
    ByRecords,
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
    /// Whether the digest refuses it over verify's records.
    over_records: bool,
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
    let mut digests = BTreeMap::from([(id, Digested::of(said))]);
    let mut verdict = Verdict::default();
    if let Some(rows) = open {
        verdict.undecided.insert(id, rows);
        verdict.unaccepted.insert(id);
    }
    let edits = BTreeMap::from([("/s/a.h".into(), Vec::new())]);
    let file = if changes { "/s/a.h" } else { "/s/b.h" };
    let readers = [Reader { observer: &observer, inputs: Some([file.into()].into()) }];
    let how = (uses, closed_world, hold);
    let settled = settle_by_digest(how, &mut digests, (&readers, &edits), &mut verdict);
    assert_eq!(settled.unread.contains(&id), !changes);
    let end = if settled.accepted.contains(&id) {
        End::Accepted
    } else if settled.by_records.contains(&id) {
        assert_eq!(digests[&id].kind, None);
        End::ByRecords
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
        over_records: settled.over_records.contains(&id),
        words: digests[&id].words(),
    }
}

/// Only `equal` accepts a reader, whether verify can decide it or not. Any
/// other verdict leaves it to the compiler with `first`, and refuses it with
/// `only`, but for a reader that verify accepts and the digest only does not know (WP-984).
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
                    Some(Kind::Unknown) if !marked => End::ByRecords,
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
    let beside = |said: &OutcomeDigest| Digested::of(said).beside().map(|said| said.kind.unwrap());
    assert_eq!(beside(&equal()), None);
    assert_eq!(beside(&OutcomeDigest::unknown(OPEN)), Some(Kind::Unknown));
    let core = made(UnitVerdict::EqualInCore, &[RowVerdict::EqualInCore]);
    assert_eq!(beside(&core), Some(Kind::Different));
    let checked = Digested { kind: Some(Kind::CheckFailed), ..Digested::of(&equal()) };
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
    let words = |said: &OutcomeDigest| Digested::of(said).words();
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
    for kind in ["Redundant", "DifferentTargets", "DestinationAmbiguous"] {
        let prefix = if kind == "DestinationAmbiguous" { "" } else { "DestinationCollision " };
        let why = format!(
            "source: the front end refuses the move of the plan: {prefix}{kind}: `a` and `b`"
        );
        table.add(&observer("/s/a.cpp"), Records::Undecided, Ok(&OutcomeDigest::unknown(&why)));
        assert_eq!(table.refusals[kind], 1);
    }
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
    let words = |unit, rows: &[RowVerdict]| Digested::of(&made(unit, rows)).words();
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

const NAME: Components = Components::NAME_TEXT;

/// `spec/landed/migrate/WP-963.md` §2: a string made from a name is the one thing that
/// can differ, in every row, and the front end has nothing against the unit besides.
#[test]
fn wp963_only_rows_that_differ_by_a_name_alone_are_of_the_class() {
    use RowVerdict::{Added, Different, EqualInCore, Removed, Unknown};
    let of = |said: &OutcomeDigest| Digested::of(said).name_text.len();
    let mut rows = core(&[NAME, NAME]);
    rows.live.add(RowVerdict::Equal);
    rows.not_live.add(Different);
    assert_eq!(of(&rows), 2);

    let position = Components { position: true, ..Components::default() };
    let spelled = Components { spelled_text: true, ..Components::default() };
    for (what, other) in [
        ("position", position),
        ("spelled_text", spelled),
        ("position and name_text", Components { position: true, ..NAME }),
        ("spelled_text and name_text", Components { spelled_text: true, ..NAME }),
        ("nothing that is named", Components::default()),
    ] {
        assert_eq!(of(&core(&[other])), 0, "{what} alone");
        assert_eq!(of(&core(&[NAME, other])), 0, "{what} beside a name");
    }
    for other in [Different, Added, Removed, Unknown] {
        // Whatever the unit says, the row decides.
        for unit in [UnitVerdict::EqualInCore, UnitVerdict::Different, UnitVerdict::Unknown] {
            let mut said = made(unit, &[EqualInCore, other]);
            said.rows[0].components = NAME;
            assert_eq!(of(&said), 0, "{other:?} in {unit:?}");
        }
    }
    for unit in [UnitVerdict::Equal, UnitVerdict::Different, UnitVerdict::Unknown] {
        assert_eq!(of(&OutcomeDigest { unit, ..core(&[NAME]) }), 0, "{unit:?}");
    }
    let started = OutcomeDigest { reason: "in another order".into(), ..core(&[NAME]) };
    assert_eq!(of(&started), 0);
    let mut more = core(&[NAME]);
    more.live.add(EqualInCore);
    assert_eq!(of(&more), 0, "a row that is not listed");
    assert_eq!(of(&core(&[])), 0);
    assert_eq!(of(&equal()), 0);
}

/// §2: with `first` the command's own compiler has to find that only strings differ.
/// With `only` it need not be asked, and what it says against the reader still counts.
#[test]
fn wp963_the_compiled_comparison_has_to_agree() {
    use super::super::tests::{said as answer, same};
    use super::super::{Answer, Left, by_name_text};
    let digest = Digested::of(&core(&[NAME]));
    let strings = |to: bool| {
        let mut answer = answer("a string constant changed");
        let Answer::Refused { strings, .. } = &mut answer else { panic!() };
        *strings = to;
        answer
    };
    let accepts = |uses, answer: Option<&Answer>| {
        !by_name_text(&digest, (uses, true, false), None, answer).is_empty()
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
            let rows = by_name_text(&digest, how, Some(Left::Rows(&open)), Some(&answer));
            assert_eq!(!rows.is_empty(), accepted, "{uses:?}, closed world: {closed_world}");
            // One that verify accepts is not barred.
            assert_eq!(by_name_text(&digest, how, None, Some(&answer)).len(), 1);
        }
    }
    let equal = Digested::of(&equal());
    assert!(by_name_text(&equal, (DigestUse::Only, true, false), None, None).is_empty());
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
        assert!(ask(&order(), (true, false), true).unwrap().digest.name_text.is_empty());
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
    use super::super::{Left, by_name_text};
    let digest = Digested::of(&core(&[NAME]));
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
        let accepted =
            by_name_text(&digest, (DigestUse::Only, true, false), Some(Left::Rows(&rows)), None);
        assert_eq!(accepted.is_empty(), class == RowClass::Unknown, "{class:?}");
    }
}

/// A unit in which `verdicts` live and whose variables start in an order that is `order`.
fn started(unit: UnitVerdict, verdicts: &[RowVerdict], order: &str) -> OutcomeDigest {
    OutcomeDigest { reason: format!("init_order: {order}"), ..made(unit, verdicts) }
}

const ANOTHER_ORDER: &str = "the unit starts its variables in another order, or other ones";

/// The first two rows of the table of `spec/landed/migrate/WP-984.md` §1, by made answers.
/// The first word is of a reader that verify accepts, the second of one that it cannot
/// decide. Whatever refuses the first is counted as a refusal over the records.
#[test]
fn wp984_the_digest_judges_where_it_speaks() {
    use RowVerdict::{Added, Different, Equal, EqualInCore, Removed, Unknown};
    let [different, unknown] = [Kind::Different, Kind::Unknown];
    let both = |kind| [End::Refused(kind), End::Refused(kind)];
    let open = || [End::ByRecords, End::Refused(unknown)];
    let core = |rows: &[RowVerdict]| made(UnitVerdict::EqualInCore, rows);
    let of_unknown = |rows: &[RowVerdict], order| started(UnitVerdict::Unknown, rows, order);
    let cases = [
        ("equal", equal(), [End::Accepted, End::Accepted]),
        ("core", core(&[EqualInCore]), both(different)),
        ("different", made(UnitVerdict::Different, &[Different]), both(different)),
        ("added", made(UnitVerdict::Different, &[Equal, Added]), both(different)),
        ("removed", made(UnitVerdict::Different, &[Removed]), both(different)),
        ("order", started(UnitVerdict::EqualInCore, &[Equal], ANOTHER_ORDER), both(different)),
        ("unknown", made(UnitVerdict::Unknown, &[Equal, Unknown]), open()),
        ("no unit", OutcomeDigest::unknown("source: UnitHasErrors"), open()),
        ("order not known", of_unknown(&[Equal], "image: Unkeyable"), open()),
        // Not known, and something is known against it.
        ("core beside", made(UnitVerdict::Unknown, &[EqualInCore, Unknown]), both(unknown)),
        ("different beside", made(UnitVerdict::Unknown, &[Different, Unknown]), both(unknown)),
        ("added beside", made(UnitVerdict::Unknown, &[Added, Unknown]), both(unknown)),
        ("removed beside", made(UnitVerdict::Unknown, &[Removed, Unknown]), both(unknown)),
        ("order beside", of_unknown(&[Unknown], ANOTHER_ORDER), both(unknown)),
    ];
    for (what, said, ends) in cases {
        for (marked, end) in [false, true].into_iter().zip(ends) {
            let asked = ask(&said, (DigestUse::Only, true, false), (marked, true));
            assert_eq!(asked.end, end, "{what}, undecided: {marked}");
            let refused = matches!(end, End::Refused(_));
            assert_eq!(asked.over_records, refused && !marked, "{what}, undecided: {marked}");
        }
    }
}

/// §1: the records' acceptance stands over an unknown digest in a closed world alone, and
/// not against `--hold-unseen-rows`. With `first` the compiler is asked, as before.
#[test]
fn wp984_the_bars_of_an_unknown_digest() {
    let said = OutcomeDigest::unknown(OPEN);
    let ask = |uses, closed, hold| ask(&said, (uses, closed, hold), (false, true));
    let refused = End::Refused(Kind::Unknown);
    for (closed, hold, over) in [(true, true, true), (false, false, false), (false, true, false)] {
        let only = ask(DigestUse::Only, closed, hold);
        assert_eq!((&only.end, only.over_records), (&refused, over), "{closed} {hold}");
        let first = ask(DigestUse::First, closed, hold);
        assert_eq!((first.end, first.over_records), (End::Compiled, false), "{closed} {hold}");
    }
}

/// §1: a reason that was cut can have lost what is against the unit.
#[test]
fn wp984_a_cut_reason_is_not_open() {
    let of = |n: usize| OutcomeDigest::unknown(&"x".repeat(n)).says_nothing_against();
    assert_eq!([100, 4092, 4096, 9000].map(of), [true, true, false, false]);
}
