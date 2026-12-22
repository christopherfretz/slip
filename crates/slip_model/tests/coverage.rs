//! Section 16 (`coverage`, critical) of a verify shard (`spec/model.md` §8.15,
//! `spec/verify.md` §7.4; WP-545): round trips in both forms, every invariant
//! in both forms, a shard without it, and the edit spans its indices name.

use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::formats::{dump, undump};
use slip_model::json;
use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Coverage, Digest, FileCover, Outcome, Phase, Shard, Status};

const SECTION_ID: u64 = 16;

fn shard(files: Option<Vec<FileCover>>) -> Shard {
    Shard {
        observer: Digest([0x16; 32]),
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
        facts: None,
        consulted: None,
        cmdline_skipped: None,
        pins: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        base_image: None,
        coverage: files.map(|files| Coverage { files }),
    }
}

fn cover(file: u64, pre: &[u64], post: &[u64]) -> FileCover {
    FileCover { file, pre: pre.to_vec(), post: post.to_vec() }
}

fn sample() -> Vec<FileCover> {
    vec![cover(0, &[0], &[0]), cover(2, &[1, 300], &[]), cover(200, &[], &[0, 7])]
}

/// Written here by hand, so that the test does not use the writer it checks.
fn raw(files: &[FileCover]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(files.len());
    for f in files {
        e.uv(f.file);
        for spans in [&f.pre, &f.post] {
            e.count(spans.len());
            for &span in spans {
                e.uv(span);
            }
        }
    }
    e.as_bytes().to_vec()
}

/// `shard(Some(sample()))` with `payload` as its section 16.
fn resealed(payload: &[u8]) -> Vec<u8> {
    let bytes = shard(Some(sample())).to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids().collect::<Vec<_>>() {
        w.section(id, if id == SECTION_ID { payload } else { r.section(id).unwrap() });
    }
    w.finish()
}

// spec/model.md §8.15: the layout, both forms, and no section for a shard
// without it.
#[test]
fn wp545_section_16_round_trips() {
    const { assert!(SECTION_ID < FIRST_IGNORABLE) };
    let x = shard(Some(sample()));
    let bytes = x.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(r.section(SECTION_ID).unwrap(), raw(&sample()));
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), x);
    let json = dump(&bytes).unwrap();
    assert!(json.contains("\"coverage\""));
    assert_eq!(undump(&json::parse(json.as_bytes()).unwrap()).unwrap(), bytes);

    let bytes = shard(None).to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.section(SECTION_ID).is_none());
    assert!(Shard::from_bytes(&bytes).unwrap().coverage.is_none());
}

// spec/model.md §8.15: every invariant, for the writer and for the reader.
#[test]
fn wp545_section_16_invariants() {
    for (files, reason) in [
        (vec![], "a coverage section is empty"),
        (
            vec![cover(1, &[0], &[]), cover(1, &[], &[0])],
            "coverage files are not strictly ascending",
        ),
        (
            vec![cover(1, &[0], &[]), cover(0, &[0], &[])],
            "coverage files are not strictly ascending",
        ),
        (vec![cover(1, &[], &[])], "a coverage file has no span"),
        (vec![cover(1, &[1, 1], &[])], "coverage spans are not strictly ascending"),
        (vec![cover(1, &[2, 1], &[])], "coverage spans are not strictly ascending"),
        (vec![cover(1, &[0], &[1, 1])], "coverage spans are not strictly ascending"),
    ] {
        let e = shard(Some(files.clone())).validate().unwrap_err();
        assert!(e.to_string().contains(reason), "{e}");
        let bytes = resealed(&raw(&files));
        let e = Shard::from_bytes(&bytes).unwrap_err();
        assert_eq!((e.kind, e.what), (ErrorKind::Malformed, reason), "{files:?}");
        assert!(dump(&bytes).is_err());
    }
    for (phase, status) in [(Phase::Map, Status::Ok), (Phase::Verify, Status::Diagnosed)] {
        let mut x = shard(Some(sample()));
        (x.phase, x.outcome.status) = (phase, status);
        x.outcome.errors = u64::from(status != Status::Ok);
        x.outcome.message = if status == Status::Ok { "" } else { "error" }.into();
        let e = x.validate().unwrap_err();
        assert!(e.to_string().contains("not verify and ok"), "{e}");
    }
}

// spec/verify.md §7.4: what a span index of section 16 names.
#[test]
fn wp545_edit_spans_of_an_overlay_file() {
    let content = |size, byte| Content { size, content: Digest([byte; 32]) };
    let span = |pre_lo, pre_hi, post_lo, post_hi| OverlaySpan { pre_lo, pre_hi, post_lo, post_hi };
    let mut file = OverlayFile {
        path: b"/s/a.h".to_vec(),
        pre: content(9, 1),
        post: content(9, 1),
        spans: Vec::new(),
    };
    assert_eq!(file.edit_spans(), [], "unchanged");
    file.post = content(11, 2);
    assert_eq!(file.edit_spans(), [span(0, 9, 0, 11)], "no spans: the whole file");
    file.spans = vec![span(1, 2, 1, 3), span(4, 4, 5, 6)];
    assert_eq!(file.edit_spans(), file.spans);
}
