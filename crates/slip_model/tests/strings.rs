//! Section 71 (`strings`, ignorable) of a verify shard: binary and JSON
//! round-trips, ignorable framing, and every format invariant.

use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json::parse;
use slip_model::names::Names;
use slip_model::verdict::{ChangedStrings, Strings, UnknownStrings, Verdict, VerdictKind};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Binding, Digest, Outcome, Phase, Shard, Status};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn named(key: u8, file: &[u8], name: &str, count: u64) -> ChangedStrings {
    ChangedStrings { key: d(key), file: file.to_vec(), name: name.to_owned(), count }
}

fn unknown(key: u8, causes: &[&str]) -> UnknownStrings {
    let causes = causes.iter().map(|&c| c.to_owned()).collect();
    UnknownStrings { key: d(key), file: b"/src/a.cpp".to_vec(), causes }
}

fn verify_shard(strings: Option<Strings>) -> Shard {
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: Vec::new(),
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        verdict: Some(Verdict {
            kind: VerdictKind::Verified,
            pre: d(0x03),
            rules: d(0x04),
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: Vec::new(),
            total: 0,
            findings: Vec::new(),
        }),
        edits: None,
        binding: Some(Binding { overlay: None, declared: d(0x02), pre: 0 }),
        rule_use: None,
        spellings: None,
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        strings,
        base_image: None,
    }
}

/// Two declarations share a key: internal linkage, one per file.
fn sample() -> Strings {
    Strings {
        named: vec![named(0x10, b"/src/a.cpp", "s()", 2), named(0x10, b"/src/b.cpp", "s()", 1)],
        unknown: vec![
            unknown(0x20, &["undeclared_local"]),
            UnknownStrings { file: b"/src/b.cpp".to_vec(), ..unknown(0x20, &["undeclared_local"]) },
            unknown(0x30, &["unsupported TypeView/VariableArray", "undeclared_local"]),
        ],
    }
}

#[test]
fn section_71_round_trips_binary_and_json() {
    for strings in [
        sample(),
        Strings { unknown: Vec::new(), ..sample() },
        Strings { named: Vec::new(), ..sample() },
    ] {
        let s = verify_shard(Some(strings));
        let bytes = s.to_bytes();
        assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
        assert_eq!(Shard::from_json(&s.to_json()).unwrap(), s);
        let text = dump(&bytes).unwrap();
        assert!(text.contains("\"strings\""), "{text}");
        assert_eq!(undump(&parse(text.as_bytes()).unwrap()).unwrap(), bytes);
    }
}

#[test]
fn section_71_is_ignorable_and_absent_leaves_shard_unchanged() {
    let with = verify_shard(Some(sample())).to_bytes();
    let without = verify_shard(None);
    let r = Reader::open(&with, Shard::KIND, Shard::VERSION).unwrap();
    let ids: Vec<u64> = r.ids().collect();
    assert!(ids.contains(&71), "{ids:?}");
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in ids.into_iter().filter(|&id| id != 71) {
        w.section(id, r.section(id).unwrap());
    }
    let stripped = w.finish();
    assert_eq!(stripped, without.to_bytes());
    assert_eq!(Shard::from_bytes(&stripped).unwrap(), without);
}

#[test]
fn section_71_shard_context_invariants() {
    let mut phase = verify_shard(Some(sample()));
    phase.phase = Phase::Map;
    phase.verdict = None;
    phase.binding = None;
    let mut status = verify_shard(Some(sample()));
    status.outcome.status = Status::Diagnosed;
    status.outcome.message = "err".to_owned();
    status.digests = None;
    status.names = None;
    status.verdict = None;
    let mut verdict = verify_shard(Some(sample()));
    verdict.verdict = None;
    let mut unverifiable = verify_shard(Some(sample()));
    let v = unverifiable.verdict.as_mut().unwrap();
    v.kind = VerdictKind::Unverifiable;
    v.reason = "why".to_owned();
    for (shard, says) in [
        (phase, "whose phase is not verify"),
        (status, "whose status is not ok"),
        (verdict, "without a verified or mismatch verdict"),
        (unverifiable, "without a verified or mismatch verdict"),
    ] {
        let error = shard.validate().unwrap_err();
        assert!(error.contains("strings section") && error.contains(says), "{error}");
    }
    let mut mismatch = verify_shard(Some(sample()));
    mismatch.verdict.as_mut().unwrap().kind = VerdictKind::Mismatch;
    if let Err(error) = mismatch.validate() {
        assert!(!error.contains("strings"), "{error}");
    }
}

#[test]
fn section_71_entry_invariants() {
    let long = "x".repeat(4097);
    let a = || named(1, b"/a.cpp", "a()", 1);
    let u = || unknown(1, &["undeclared_local"]);
    let first = || UnknownStrings { file: b"/a.cpp".to_vec(), ..u() };
    for (named_entries, unknown_entries, says) in [
        (vec![], vec![], "an empty strings section"),
        (vec![a(), a()], vec![], "ascending by (key, file)"),
        (vec![named(1, b"/b.cpp", "a()", 1), a()], vec![], "ascending by (key, file)"),
        (vec![named(2, b"/a.cpp", "b()", 1), a()], vec![], "ascending by (key, file)"),
        (vec![named(1, b"/a.cpp", &long, 1)], vec![], "a name longer than 4096 bytes"),
        (vec![named(1, b"/a.cpp", "a()", 0)], vec![], "count is 0"),
        (vec![], vec![u(), u()], "ascending by (key, file)"),
        (vec![], vec![unknown(2, &["x"]), u()], "ascending by (key, file)"),
        (vec![], vec![u(), first()], "ascending by (key, file)"),
        (vec![], vec![unknown(1, &[])], "no cause"),
        (vec![], vec![unknown(1, &[""])], "a cause empty or longer"),
        (vec![], vec![unknown(1, &[&long])], "a cause empty or longer"),
        (vec![], vec![unknown(1, &["x", "y", "x"])], "a cause given twice"),
    ] {
        let s = verify_shard(Some(Strings { named: named_entries, unknown: unknown_entries }));
        let error = s.validate().unwrap_err();
        assert!(error.contains(says), "{says}: {error}");
        // The reader refuses the same shard, at the section's own bytes.
        let mut e = Encoder::new();
        let x = s.strings.as_ref().unwrap();
        e.count(x.named.len());
        for n in &x.named {
            e.digest(&n.key).bytes(&n.file).str(&n.name).uv(n.count);
        }
        e.count(x.unknown.len());
        for u in &x.unknown {
            e.digest(&u.key).bytes(&u.file).count(u.causes.len());
            for c in &u.causes {
                e.str(c);
            }
        }
        let read = Shard::from_bytes(&with_section(e.as_bytes())).unwrap_err();
        assert!(read.kind == ErrorKind::Malformed && read.what.contains(says), "{read:?}");
    }
}

/// A shard whose section 71 is `bytes`.
fn with_section(bytes: &[u8]) -> Vec<u8> {
    let plain = verify_shard(None).to_bytes();
    let r = Reader::open(&plain, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    let mut sections: Vec<(u64, &[u8])> = r.ids().map(|id| (id, r.section(id).unwrap())).collect();
    sections.push((71, bytes));
    sections.sort_unstable_by_key(|&(id, _)| id);
    for (id, section) in sections {
        w.section(id, section);
    }
    w.finish()
}
