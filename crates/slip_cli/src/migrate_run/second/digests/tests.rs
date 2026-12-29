use slip_kiln::kiln::outcome::{RowState, UnitOutcome, UnknownReason};

use super::super::tests::observer as made_observer;
use super::super::{OpenRows, Reader, Verdict, settle_by_digest};
use super::*;
use crate::verify_job::outcome_digest::tests::made::{digest, no_unit, unit};
use crate::verify_job::outcome_digest::told;

fn observer(main: &str) -> Observer {
    let mut observer = made_observer();
    observer.main.path = main.into();
    observer
}

const LIVE: bool = true;
const ALL: [DigestUse; 2] = [DigestUse::First, DigestUse::Only];

/// What becomes of one reader.
#[derive(Debug, PartialEq, Eq)]
enum End {
    Accepted,
    /// The compiled comparison is asked.
    Compiled,
    Refused(Kind),
}

struct Asked {
    end: End,
    /// Whether verify's list has the reader still.
    unaccepted: bool,
    words: String,
}

/// `marked`: verify cannot decide the reader. `changes`: it reads a file that
/// the image changes.
fn ask(
    sides: [&UnitOutcome; 2],
    (uses, closed_world, hold): (DigestUse, bool, bool),
    (marked, changes): (bool, bool),
) -> Asked {
    let observer = observer("/s/a.cpp");
    let id = observer.id;
    let said = told(sides[0], sides[1]);
    let mut digests = BTreeMap::from([(id, Digested::of(&said))]);
    let mut verdict = Verdict::default();
    if marked {
        verdict.undecided.insert(id, OpenRows { equal: 1, differing: Vec::new() });
        verdict.unaccepted.insert(id);
    }
    let changed = BTreeMap::from([("/s/a.h".into(), Vec::new())]);
    let file = if changes { "/s/a.h" } else { "/s/b.h" };
    let readers = [Reader { observer: &observer, inputs: Some([file.into()].into()) }];
    let how = (uses, closed_world, hold);
    let settled = settle_by_digest(how, &mut digests, (&readers, &changed), &mut verdict);
    let plain = Use { digest: uses, cross_check: false };
    let end = if settled.accepted.contains(&id) {
        assert!(!plain.asks_compiler(true));
        assert!(Use { cross_check: true, ..plain }.asks_compiler(true));
        End::Accepted
    } else if settled.refused.contains(&id) {
        assert!(!plain.asks_compiler(false));
        End::Refused(digests[&id].kind.unwrap())
    } else {
        End::Compiled
    };
    Asked { end, unaccepted: verdict.unaccepted.contains(&id), words: digests[&id].words() }
}

/// Only `equal` accepts a reader, whether verify can decide it or not. Any
/// other verdict leaves it to the compiler with `first`, and refuses it with
/// `only`.
#[test]
fn wp953_only_an_equal_digest_accepts() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let of = |state, live| unit(&[(digest(1, 1), LIVE), (state, live)]);
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    let core = unit(&[(digest(1, 2), LIVE)]);
    let errors = no_unit(UnknownReason::UnitHasErrors);
    let cases = [
        ([&one, &one], None),
        ([&of(digest(1, 0), !LIVE), &of(digest(2, 0), !LIVE)], None),
        ([&one, &core], Some(Kind::Different)),
        ([&one, &unit(&[(digest(2, 1), LIVE)])], Some(Kind::Different)),
        ([&one, &of(digest(3, 0), LIVE)], Some(Kind::Different)),
        ([&of(digest(3, 0), LIVE), &one], Some(Kind::Different)),
        ([&of(unknown, LIVE), &of(unknown, LIVE)], Some(Kind::Unknown)),
        ([&errors, &one], Some(Kind::Unknown)),
        ([&one, &errors], Some(Kind::Unknown)),
    ];
    for (n, (sides, refused)) in cases.into_iter().enumerate() {
        for uses in ALL {
            for marked in [false, true] {
                let asked = ask(sides, (uses, true, false), (marked, true));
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

/// A reader that verify cannot decide needs the closed world here too.
#[test]
fn wp953_an_undecided_reader_needs_the_closed_world() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let end = |uses, marked| ask([&one, &one], (uses, false, false), (marked, true)).end;
    assert_eq!(end(DigestUse::First, true), End::Compiled);
    assert_eq!(end(DigestUse::Only, true), End::Refused(Kind::Unknown));
    for uses in ALL {
        assert_eq!(end(uses, false), End::Accepted);
    }
}

/// No compiler is asked about a reader of nothing that the image changes, and
/// neither is the digest: it does not refuse it, and its word does not count.
#[test]
fn wp953_a_reader_without_a_changed_file_is_not_asked_about() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let errors = no_unit(UnknownReason::UnitHasErrors);
    for sides in [[&one, &one], [&errors, &errors]] {
        for uses in ALL {
            for marked in [false, true] {
                let asked = ask(sides, (uses, true, false), (marked, false));
                assert_eq!((asked.end, asked.unaccepted), (End::Compiled, marked), "{uses:?}");
            }
        }
    }
}

#[test]
fn wp953_the_words_name_the_row_and_the_reason() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let words = |other: &UnitOutcome| Digested::of(&told(&one, other)).words();
    assert_eq!(
        words(&unit(&[(digest(2, 1), LIVE)])),
        "the outcome digest is different: 1 live row(s) are not equal, first function \
         `old::f0()` different"
    );
    assert_eq!(
        words(&unit(&[(digest(1, 2), LIVE)])),
        "the outcome digest is equal in core: 1 live row(s) are not equal, first function \
         `old::f0()` equal in core but for position"
    );
    let why = UnknownReason::UnitHasErrors;
    assert_eq!(words(&no_unit(why)), format!("the outcome digest is unknown: {why}"));
}

/// Every reader is in one field, and the first one that the records accept and
/// the digest does not is named.
#[test]
fn wp953_the_table_has_every_reader() {
    let one = unit(&[(digest(1, 1), LIVE)]);
    let other = unit(&[(digest(2, 1), LIVE)]);
    let unknown = RowState::Unknown(UnknownReason::Reflection);
    let open = unit(&[(unknown, LIVE), (unknown, LIVE)]);
    let [equal, different, open] =
        [(&one, &one), (&one, &other), (&open, &open)].map(|(a, b)| told(a, b));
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
    assert_eq!(of(first, "reason").as_str(), Some(&*UnknownReason::Reflection.to_string()));
    assert_eq!((of(first, "rows").as_u64(), of(first, "readers").as_u64()), (Some(2), Some(1)));
    assert_eq!(
        (of(second, "reason").as_str(), of(second, "rows").as_u64()),
        (Some("no digest"), Some(0))
    );
}
