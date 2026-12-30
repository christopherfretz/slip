//! Section 56 (`differing_rows`) of a verify shard (`spec/model.md` §8.15,
//! WP-799): round trips, the written forms, and what a reader refuses.

use slip_model::agreement::Binding;
use slip_model::container::{Reader, Writer};
use slip_model::differing::{DifferingRow, HolderKind, RowHolder, RowSites};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{MESSAGE_MAX, dump, undump};
use slip_model::json::{self, Value};
use slip_model::names::Names;
use slip_model::verdict::{Finding, FindingKind, Verdict, VerdictKind};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

/// A verify shard with one finding, which these rows can stand in.
fn mismatch() -> Shard {
    let finding = Finding {
        kind: FindingKind::DerivedChanged,
        key: Some(d(0x10)),
        file: b"/src/b.h".to_vec(),
        pre: Some(d(0x91)),
        post: Some(d(0x92)),
        name: "S<int>".to_owned(),
        location: None,
    };
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        binding: Some(Binding { overlay: None, declared: d(0x02), pre: 0 }),
        verdict: Some(Verdict {
            kind: VerdictKind::Mismatch,
            pre: d(0x10),
            rules: d(0x20),
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: Vec::new(),
            total: 1,
            findings: vec![finding],
        }),
        counters: Vec::new(),
        edits: None,
        rule_use: None,
        spellings: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        token_homes: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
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

fn with(rows: Vec<DifferingRow>) -> Shard {
    Shard { differing_rows: Some(rows), ..mismatch() }
}

/// A row that both images have, with a place in each.
fn row(key: u8) -> DifferingRow {
    let holder = RowHolder {
        kind: HolderKind::Compiled,
        units: vec![d(0x41), d(0x42)],
        file: b"/src/a.h".to_vec(),
        line: 7,
    };
    let sites = RowSites { holders: vec![holder], ..RowSites::default() };
    DifferingRow {
        key: d(key),
        kind: FindingKind::DerivedChanged,
        assertion: false,
        file: b"/src/b.h".to_vec(),
        name: "bindings in the match of S for [T = int]".to_owned(),
        pre: Some(sites.clone()),
        post: Some(sites),
    }
}

fn unknown(why: &str) -> RowSites {
    RowSites { unknown: why.to_owned(), ..RowSites::default() }
}

/// The payload as the spec writes it, by a writer of its own.
fn payload(rows: &[DifferingRow]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(rows.len());
    for r in rows {
        e.digest(&r.key).uv(r.kind as u64).u8(u8::from(r.assertion)).bytes(&r.file).str(&r.name);
        for sites in [&r.pre, &r.post] {
            let Some(s) = sites else {
                e.u8(0);
                continue;
            };
            e.u8(1).u8(u8::from(s.further)).str(&s.unknown).count(s.holders.len());
            for h in &s.holders {
                e.uv(h.kind as u64).count(h.units.len());
                for u in &h.units {
                    e.digest(u);
                }
                e.bytes(&h.file).uv(h.line);
            }
        }
    }
    e.as_bytes().to_vec()
}

fn text(rows: &[DifferingRow]) -> String {
    let sites = |s: &Option<RowSites>| {
        let Some(s) = s else { return "null".to_owned() };
        let holder = |h: &RowHolder| {
            let kind = ["compiled", "not_compiled", "class", "not_recorded"][h.kind as usize];
            let units: Vec<_> = h.units.iter().map(|u| format!("\"{u}\"")).collect();
            let file = String::from_utf8(h.file.clone()).unwrap();
            let units = units.join(",");
            format!(r#"{{"kind":"{kind}","units":[{units}],"file":"{file}","line":{}}}"#, h.line)
        };
        let holders: Vec<_> = s.holders.iter().map(holder).collect();
        let holders = holders.join(",");
        format!(r#"{{"further":{},"unknown":"{}","holders":[{holders}]}}"#, s.further, s.unknown)
    };
    let row = |r: &DifferingRow| {
        let kind = match r.kind {
            FindingKind::Changed => "changed",
            FindingKind::Removed => "removed",
            FindingKind::Added => "added",
            _ => "derived_changed",
        };
        let file = String::from_utf8(r.file.clone()).unwrap();
        let (pre, post) = (sites(&r.pre), sites(&r.post));
        let name = &r.name;
        format!(
            r#"{{"key":"{}","kind":"{kind}","assertion":{},"file":"{file}","name":"{name}","pre":{pre},"post":{post}}}"#,
            r.key, r.assertion
        )
    };
    format!("[{}]", rows.iter().map(row).collect::<Vec<_>>().join(","))
}

/// `s` in both forms, its section written by this file and not by the crate.
fn spliced(s: &Shard) -> (Vec<u8>, Value) {
    let mut base = s.clone();
    let rows = base.differing_rows.take().expect("the section");
    base.validate().expect("the shard without the section is valid");
    let bytes = base.to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).expect("open");
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in reader.ids() {
        w.section(id, reader.section(id).unwrap());
    }
    w.section(56, &payload(&rows));
    let mut form = base.to_json();
    let Value::Object(top) = &mut form else { unreachable!() };
    let sections = top.iter_mut().find(|(name, _)| name == "sections").unwrap();
    let Value::Object(sections) = &mut sections.1 else { unreachable!() };
    let rows = json::parse(text(&rows).as_bytes()).expect("the text of the rows");
    sections.push(("differing_rows".to_owned(), rows));
    (w.finish(), form)
}

fn round_trip(s: &Shard) {
    s.validate().expect("valid shard");
    let bytes = s.to_bytes();
    assert_eq!(&Shard::from_bytes(&bytes).expect("the bytes"), s);
    assert_eq!(&Shard::from_json(&s.to_json()).expect("the JSON"), s);
    let text = dump(&bytes).expect("dump");
    assert_eq!(undump(&json::parse(text.as_bytes()).unwrap()).expect("undump"), bytes);
}

/// Refused with `what` at `path`: by the check, by the reader of the bytes and
/// by that of the JSON.
fn refused(s: &Shard, path: &str, what: &str) {
    let said = s.validate().expect_err("the check");
    assert!(said.contains(path) && said.contains(what), "{said}");
    let (bytes, form) = spliced(s);
    let said = Shard::from_bytes(&bytes).expect_err("the bytes");
    assert_eq!(said.kind, ErrorKind::Malformed, "{said:?}");
    assert!(said.what.contains(what), "{said:?}");
    let said = Shard::from_json(&form).expect_err("the JSON");
    assert_eq!(said.path, path);
    assert!(said.message.contains(what), "{said:?}");
}

/// Rows of every form: in both images, in one, with places of each kind, with
/// a reason why there is none, and with further places; an assertion under two
/// keys, and the class that lists it.
fn every_form() -> Vec<DifferingRow> {
    let mut one_sided = row(0x20);
    one_sided.pre = None;
    let mut open = row(0x30);
    open.pre = Some(unknown("place/no-holder-unit"));
    let post = open.post.as_mut().unwrap();
    post.further = true;
    for (kind, key) in [
        (HolderKind::NotCompiled, 0x43),
        (HolderKind::Class, 0x44),
        (HolderKind::NotRecorded, 0x45),
    ] {
        post.holders.push(RowHolder { kind, units: vec![d(key)], ..post.holders[0].clone() });
    }
    let pair = DifferingRow { kind: FindingKind::Removed, assertion: true, ..row(0x40) };
    let class = DifferingRow { kind: FindingKind::Changed, assertion: true, ..row(0x50) };
    vec![row(0x10), one_sided, open, pair, class]
}

#[test]
fn every_form_of_a_row_round_trips() {
    round_trip(&with(every_form()));
}

/// The forms spliced below are the ones that the crate writes.
#[test]
fn the_written_forms_are_those_of_the_spec() {
    let s = with(every_form());
    let (bytes, form) = spliced(&s);
    assert_eq!(s.to_bytes(), bytes);
    assert_eq!(Shard::from_json(&form).expect("the JSON"), s);
}

/// The rows are part of no digest, and a shard without them is as before.
#[test]
fn a_shard_without_the_section_has_none_of_it() {
    let s = mismatch();
    round_trip(&s);
    let bytes = s.to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(reader.section(56).is_none());
    assert_eq!(with(every_form()).digests, s.digests);
}

/// A reader that does not know a critical section refuses the shard: this one
/// for the ids after the last known one (60, WP-943), one from before 56 for 56.
#[test]
fn an_unknown_section_beside_it_is_refused() {
    let bytes = with(every_form()).to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    for id in [62, 63] {
        let mut w = Writer::new(Shard::KIND, Shard::VERSION);
        for id in reader.ids() {
            w.section(id, reader.section(id).unwrap());
        }
        w.section(id, &[0]);
        let said = Shard::from_bytes(&w.finish()).expect_err("an unknown section");
        assert_eq!(said.kind, ErrorKind::UnknownSection, "{id}: {said:?}");
    }
}

#[test]
fn only_a_verify_shard_with_findings_has_rows() {
    refused(&with(Vec::new()), "sections.differing_rows", "is empty");
    let mut verified = with(vec![row(0x10)]);
    let verdict = verified.verdict.as_mut().unwrap();
    (verdict.kind, verdict.total) = (VerdictKind::Verified, 0);
    verdict.findings.clear();
    refused(&verified, "sections.differing_rows", "verdict is not mismatch");
}

const NO_PAIR: &str = "a removed differing row is no assertion that stands in both images";

/// Makes a valid row invalid.
type Break = fn(&mut DifferingRow);

#[test]
fn a_row_says_one_thing_of_each_image() {
    for keys in [[0x20, 0x10], [0x10, 0x10]] {
        let s = with(keys.map(row).to_vec());
        refused(&s, "sections.differing_rows[1]", "strictly ascending by key");
    }
    let cases: [(Break, &str); 14] = [
        (|r| (r.pre, r.post) = (None, None), "stands in neither image"),
        (|r| r.kind = FindingKind::Removed, NO_PAIR),
        (|r| (r.kind, r.assertion, r.pre) = (FindingKind::Removed, true, None), NO_PAIR),
        (|r| (r.kind, r.assertion, r.post) = (FindingKind::Removed, true, None), NO_PAIR),
        (|r| (r.kind, r.assertion) = (FindingKind::Added, true), "a differing row is added"),
        (|r| r.assertion = true, "a differing row of its kind is of no assertion"),
        (|r| r.pre.as_mut().unwrap().holders.clear(), "not either holders or a reason"),
        (|r| r.post.as_mut().unwrap().unknown = "x".to_owned(), "not either holders or a reason"),
        (|r| r.post = Some(unknown(&"x".repeat(MESSAGE_MAX + 1))), "the reason of a differing row"),
        (|r| r.name = "a".repeat(MESSAGE_MAX + 1), "the name of a differing row"),
        (
            |r| {
                let holders = &mut r.pre.as_mut().unwrap().holders;
                holders.push(holders[0].clone());
            },
            "holders of a differing row are not strictly ascending",
        ),
        (|r| r.pre.as_mut().unwrap().holders[0].units.clear(), "units of a holder are empty"),
        (|r| r.pre.as_mut().unwrap().holders[0].units.reverse(), "not strictly ascending"),
        (
            |r| {
                let units = &mut r.post.as_mut().unwrap().holders[0].units;
                units[1] = units[0];
            },
            "not strictly ascending",
        ),
    ];
    for (make, what) in cases {
        let mut broken = row(0x20);
        make(&mut broken);
        refused(&with(vec![row(0x10), broken]), "sections.differing_rows[1]", what);
    }
}
