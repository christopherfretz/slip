//! Section 47 (`cmdline_skipped`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §2.1 limit (iii), §9.3, §9.4; work package WP-180
//! limit (iii) follow-up, option (c)): round trips in both forms, every
//! invariant in both forms, a shard without it unchanged in its bytes, and
//! a reader that predates it refusing the shard (a critical section).

use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::formats::{JsonFormError, dump, undump};
use slip_model::json::{self, Value};
use slip_model::ownership::CmdlineSkipped;
use slip_model::wire::ErrorKind;
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn verify_shard(cmdline_skipped: Option<Vec<CmdlineSkipped>>) -> Shard {
    Shard {
        observer: Digest([0x45; 32]),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: None,
        counters: Vec::new(),
        digests: None,
        surplus: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins: None,
        facts: None,
        consulted: None,
        cmdline_skipped,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

fn sample() -> Vec<CmdlineSkipped> {
    vec![
        CmdlineSkipped {
            file: b"/src/dep/a.h".to_vec(),
            line: 1,
            column: 1,
            count: 2,
            macros: vec!["DEP_A".to_owned(), "DEP_B".to_owned()],
        },
        CmdlineSkipped {
            file: b"/src/dep/b.h".to_vec(),
            line: 12,
            column: 3,
            count: 1,
            macros: vec!["DEP_NO_Y".to_owned()],
        },
    ]
}

fn reseal(bytes: &[u8], payload: &[u8]) -> Vec<u8> {
    let r = Reader::open(bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    let ids: Vec<u64> = r.ids().collect();
    for id in ids {
        let p = if id == 47 { payload } else { r.section(id).unwrap() };
        w.section(id, p);
    }
    w.finish()
}

fn raw_cmdline_skipped(entries: &[CmdlineSkipped]) -> Vec<u8> {
    let mut e = slip_model::wire::Encoder::new();
    e.count(entries.len());
    for x in entries {
        e.bytes(&x.file).uv(x.line).uv(x.column).uv(x.count);
        e.count(x.macros.len());
        for m in &x.macros {
            e.str(m);
        }
    }
    e.as_bytes().to_vec()
}

#[test]
fn section_47_round_trips() {
    for entries in [
        sample(),
        vec![CmdlineSkipped {
            file: Vec::new(),
            line: 0,
            column: 0,
            count: 1,
            macros: vec!["X".to_owned()],
        }],
    ] {
        let s = verify_shard(Some(entries));
        s.validate().unwrap();
        let bytes = s.to_bytes();
        assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
        let text = dump(&bytes).unwrap();
        let v = json::parse(text.as_bytes()).unwrap();
        assert_eq!(Shard::from_json(&v).unwrap(), s);
        assert_eq!(undump(&v).unwrap(), bytes);
        assert!(text.contains("\"cmdline_skipped\""), "{text}");
        let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
        assert_eq!(
            r.section(47).unwrap(),
            raw_cmdline_skipped(s.cmdline_skipped.as_deref().unwrap())
        );
    }
}

#[test]
fn section_47_absent_leaves_the_shard_unchanged() {
    let s = verify_shard(None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.ids().all(|id| id != 47));
    assert!(!dump(&bytes).unwrap().contains("cmdline_skipped"));
    let with = verify_shard(Some(sample())).to_bytes();
    let rw = Reader::open(&with, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(rw.version(), r.version(), "no version change");
}

#[test]
fn section_47_is_critical_for_an_older_reader() {
    const { assert!(47 < FIRST_IGNORABLE) };
    let bytes = verify_shard(Some(sample())).to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let ids: Vec<u64> = r.ids().filter(|&id| id != 47).collect();
    for id in ids {
        let _ = r.section(id);
    }
    let err = r.finish().unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnknownSection, "{err}");
    assert_eq!(err.what, "unknown critical section");
}

#[allow(clippy::too_many_lines, reason = "checks every section 47 invariant in binary and JSON")]
#[test]
fn section_47_invariants() {
    let check = |s: &Shard, path: &str, what: &str| {
        assert_eq!(s.validate().unwrap_err(), format!("{path}: {what}"));
        let jerr = Shard::from_json(&s.to_json()).unwrap_err();
        assert_eq!(jerr, JsonFormError { path: path.into(), message: what.into() });
    };
    let base = verify_shard(Some(sample())).to_bytes();
    let wire = |entries: &[CmdlineSkipped], what: &str| {
        let err = Shard::from_bytes(&reseal(&base, &raw_cmdline_skipped(entries))).unwrap_err();
        assert_eq!((err.kind, err.what), (ErrorKind::Malformed, what), "{err}");
    };

    // Phase map.
    let mut s = verify_shard(Some(sample()));
    s.phase = Phase::Map;
    s.round = 0;
    check(
        &s,
        "sections.cmdline_skipped",
        "a cmdline_skipped section in a shard whose phase is not verify",
    );
    // Status not ok.
    for status in [Status::Diagnosed, Status::Rejected, Status::Failed] {
        let mut s = verify_shard(Some(sample()));
        s.outcome = Outcome { status, errors: 1, warnings: 0, message: "e".to_owned() };
        check(
            &s,
            "sections.cmdline_skipped",
            "a cmdline_skipped section in a shard whose status is not ok",
        );
    }
    // Empty list.
    check(
        &verify_shard(Some(Vec::new())),
        "sections.cmdline_skipped",
        "a cmdline_skipped section is empty",
    );
    wire(&[], "a cmdline_skipped section is empty");

    // Unsorted / duplicate entries.
    let mut rev = sample();
    rev.reverse();
    check(
        &verify_shard(Some(rev.clone())),
        "sections.cmdline_skipped[1]",
        "entries are not strictly ascending by (file, line, column)",
    );
    wire(&rev, "entries are not strictly ascending by (file, line, column)");
    let dup = vec![sample()[0].clone(), sample()[0].clone()];
    check(
        &verify_shard(Some(dup.clone())),
        "sections.cmdline_skipped[1]",
        "entries are not strictly ascending by (file, line, column)",
    );
    wire(&dup, "entries are not strictly ascending by (file, line, column)");

    // Line 0 iff column 0.
    for (line, column) in [(0, 2), (2, 0)] {
        let e = vec![CmdlineSkipped { line, column, ..sample()[0].clone() }];
        check(
            &verify_shard(Some(e.clone())),
            "sections.cmdline_skipped[0].line",
            "line is 0 and column is not, or column is 0 and line is not",
        );
        wire(&e, "line is 0 and column is not, or column is 0 and line is not");
    }

    // Count 0.
    let e = vec![CmdlineSkipped { count: 0, ..sample()[0].clone() }];
    check(&verify_shard(Some(e.clone())), "sections.cmdline_skipped[0].count", "count is 0");
    wire(&e, "count is 0");

    // Empty macros.
    let e = vec![CmdlineSkipped { macros: Vec::new(), ..sample()[0].clone() }];
    check(&verify_shard(Some(e.clone())), "sections.cmdline_skipped[0].macros", "macros is empty");
    wire(&e, "macros is empty");

    // Empty macro name.
    let e =
        vec![CmdlineSkipped { macros: vec![String::new(), "X".to_owned()], ..sample()[0].clone() }];
    check(
        &verify_shard(Some(e.clone())),
        "sections.cmdline_skipped[0].macros[0]",
        "an empty macro name",
    );
    wire(&e, "an empty macro name");

    // Macro name too long.
    let e = vec![CmdlineSkipped { macros: vec!["M".repeat(4097)], ..sample()[0].clone() }];
    check(
        &verify_shard(Some(e.clone())),
        "sections.cmdline_skipped[0].macros[0]",
        "longer than 4096 bytes",
    );
    wire(&e, "longer than 4096 bytes");

    // Unsorted / duplicate macros.
    for macros in [vec!["B", "A"], vec!["A", "A"]] {
        let e = vec![CmdlineSkipped {
            macros: macros.into_iter().map(str::to_owned).collect(),
            ..sample()[0].clone()
        }];
        check(
            &verify_shard(Some(e.clone())),
            "sections.cmdline_skipped[0].macros[1]",
            "macros are not strictly ascending",
        );
        wire(&e, "macros are not strictly ascending");
    }

    // Missing JSON member.
    let mut v = verify_shard(Some(sample())).to_json();
    let mut cut = false;
    if let Value::Object(top) = &mut v {
        for (k, sections) in top.iter_mut() {
            if let (true, Value::Object(sections)) = (k == "sections", sections) {
                for (k, cs) in sections.iter_mut() {
                    if let (true, Value::Array(arr)) = (k == "cmdline_skipped", cs)
                        && let Some(Value::Object(item)) = arr.first_mut()
                    {
                        item.retain(|(k, _)| k != "macros");
                        cut = true;
                    }
                }
            }
        }
    }
    assert!(cut);
    assert!(Shard::from_json(&v).is_err());
}
