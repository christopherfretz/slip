use slip_model::outcome_digest::{Components, OutcomeRow};

use super::super::tests::observer as made_observer;
use super::super::{OpenRows, Reader, Verdict, settle_by_digest};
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
    said: &OutcomeDigest,
    (uses, closed_world, hold): (DigestUse, bool, bool),
    (marked, changes): (bool, bool),
) -> Asked {
    let observer = observer("/s/a.cpp");
    let id = observer.id;
    let mut digests = BTreeMap::from([(id, Digested::of(said))]);
    let mut verdict = Verdict::default();
    if marked {
        verdict.undecided.insert(id, OpenRows { equal: 1, differing: Vec::new() });
        verdict.unaccepted.insert(id);
    }
    let edits = BTreeMap::from([("/s/a.h".into(), Vec::new())]);
    let file = if changes { "/s/a.h" } else { "/s/b.h" };
    let readers = [Reader { observer: &observer, inputs: Some([file.into()].into()) }];
    let how = (uses, closed_world, hold);
    let settled = settle_by_digest(how, &mut digests, (&readers, &edits), &mut verdict);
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

/// A reader that verify cannot decide needs the closed world here too.
#[test]
fn wp953_an_undecided_reader_needs_the_closed_world() {
    let end = |uses, marked| ask(&equal(), (uses, false, false), (marked, true)).end;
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
    assert_eq!(of(first, "reason").as_str(), Some(OPEN));
    assert_eq!((of(first, "rows").as_u64(), of(first, "readers").as_u64()), (Some(2), Some(1)));
    assert_eq!(
        (of(second, "reason").as_str(), of(second, "rows").as_u64()),
        (Some("no digest"), Some(0))
    );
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
