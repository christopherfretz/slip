//! Section 59 (`outcome_digest`) of a verify shard (`spec/model.md` §8.16,
//! WP-953): round trips, the written forms, and what a reader refuses.

use slip_model::agreement::Binding;
use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{MESSAGE_MAX, dump, undump};
use slip_model::json::{self, Value};
use slip_model::names::Names;
use slip_model::outcome_digest::{
    Components, LISTED_MAX, OutcomeDigest, OutcomeRow, RowCounts, RowKind, RowVerdict, UnitVerdict,
};
use slip_model::verdict::{Verdict, VerdictKind};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn verified() -> Shard {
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
            kind: VerdictKind::Verified,
            pre: d(0x10),
            rules: d(0x20),
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: Vec::new(),
            total: 0,
            findings: Vec::new(),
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

fn with(x: OutcomeDigest) -> Shard {
    Shard { outcome_digest: Some(x), ..verified() }
}

fn row(verdict: RowVerdict) -> OutcomeRow {
    let core = verdict == RowVerdict::EqualInCore;
    let unknown = verdict == RowVerdict::Unknown;
    OutcomeRow {
        kind: RowKind::Function,
        verdict,
        components: Components { position: core, ..Components::default() },
        reason: if unknown { "NotCovered(class)".into() } else { String::new() },
        name: "legacy::f".into(),
        file: b"/src/a.h".to_vec(),
        offset: 17,
        key: Some(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210),
    }
}

/// The record of a unit with these live rows that are not equal, and one that is.
fn of(unit: UnitVerdict, rows: Vec<OutcomeRow>) -> OutcomeDigest {
    let mut live = RowCounts { equal: 1, ..RowCounts::default() };
    let mut reasons = std::collections::BTreeMap::new();
    for row in &rows {
        live.add(row.verdict);
        if !row.reason.is_empty() {
            *reasons.entry(row.reason.clone()).or_insert(0) += 1;
        }
    }
    let not_live = RowCounts { different: 2, ..RowCounts::default() };
    let reasons = reasons.into_iter().collect();
    OutcomeDigest { unit, reason: String::new(), live, not_live, reasons, rows }
}

/// Rows of every kind and verdict, with and without a key and a place.
fn every_form() -> OutcomeDigest {
    use RowVerdict::{Added, Different, EqualInCore, Removed, Unknown};
    let kinds = [
        (RowKind::Function, Different),
        (RowKind::Variable, EqualInCore),
        (RowKind::MemberInitializer, Unknown),
        (RowKind::Class, Added),
        (RowKind::Enumeration, Removed),
        (RowKind::Declared, Unknown),
    ];
    let mut rows: Vec<_> =
        kinds.map(|(kind, verdict)| OutcomeRow { kind, ..row(verdict) }).to_vec();
    rows[2].reason = "Unkeyable(InternalLinkage)".into();
    rows[5].key = None;
    rows[5].file.clear();
    rows[5].offset = 0;
    of(UnitVerdict::Different, rows)
}

/// The payload as the spec writes it, by a writer of its own.
fn payload(x: &OutcomeDigest) -> Vec<u8> {
    let mut e = Encoder::new();
    e.uv(x.unit as u64).str(&x.reason);
    for c in [&x.live, &x.not_live] {
        e.uv(c.equal).uv(c.equal_in_core).uv(c.different).uv(c.unknown).uv(c.added).uv(c.removed);
    }
    e.count(x.reasons.len());
    for (why, n) in &x.reasons {
        e.str(why).uv(*n);
    }
    e.count(x.rows.len());
    for r in &x.rows {
        let c = r.components;
        e.uv(r.kind as u64).uv(r.verdict as u64);
        e.u8(c.position.into()).u8(c.name_text.into()).u8(c.spelled_text.into());
        e.str(&r.reason).str(&r.name).bytes(&r.file).uv(r.offset);
        match r.key {
            None => e.u8(0),
            Some(key) => {
                let [high, low] = [key >> 64, key & u128::from(u64::MAX)];
                e.u8(1).uv(high.try_into().unwrap()).uv(low.try_into().unwrap())
            }
        };
    }
    e.as_bytes().to_vec()
}

fn text(x: &OutcomeDigest) -> String {
    const VERDICTS: [&str; 6] =
        ["equal", "equal_in_core", "different", "unknown", "added", "removed"];
    const KINDS: [&str; 6] =
        ["function", "variable", "member-initializer", "class", "enumeration", "declared"];
    let counts = |c: &RowCounts| {
        format!(
            r#"{{"equal":{},"equal_in_core":{},"different":{},"unknown":{},"added":{},"removed":{}}}"#,
            c.equal, c.equal_in_core, c.different, c.unknown, c.added, c.removed
        )
    };
    let reasons: Vec<_> =
        x.reasons.iter().map(|(why, n)| format!(r#"{{"reason":"{why}","rows":{n}}}"#)).collect();
    let row = |r: &OutcomeRow| {
        let c = r.components;
        let key = r.key.map_or_else(|| "null".into(), |key| format!("\"{key:032x}\""));
        format!(
            r#"{{"kind":"{}","verdict":"{}","position":{},"name_text":{},"spelled_text":{},"reason":"{}","name":"{}","file":"{}","offset":{},"key":{key}}}"#,
            KINDS[r.kind as usize - 1],
            VERDICTS[r.verdict as usize],
            c.position,
            c.name_text,
            c.spelled_text,
            r.reason,
            r.name,
            String::from_utf8(r.file.clone()).unwrap(),
            r.offset,
        )
    };
    let rows: Vec<_> = x.rows.iter().map(row).collect();
    format!(
        r#"{{"unit":"{}","reason":"{}","live":{},"not_live":{},"reasons":[{}],"rows":[{}]}}"#,
        VERDICTS[x.unit as usize],
        x.reason,
        counts(&x.live),
        counts(&x.not_live),
        reasons.join(","),
        rows.join(",")
    )
}

/// `s` in both forms, its section written by this file and not by the crate.
fn spliced(s: &Shard) -> (Vec<u8>, Value) {
    let mut base = s.clone();
    let x = base.outcome_digest.take().expect("the section");
    base.validate().expect("the shard without the section is valid");
    let bytes = base.to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).expect("open");
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in reader.ids() {
        w.section(id, reader.section(id).unwrap());
    }
    w.section(59, &payload(&x));
    let mut form = base.to_json();
    let Value::Object(top) = &mut form else { unreachable!() };
    let sections = top.iter_mut().find(|(name, _)| name == "sections").unwrap();
    let Value::Object(sections) = &mut sections.1 else { unreachable!() };
    let x = json::parse(text(&x).as_bytes()).expect("the text of the section");
    sections.push(("outcome_digest".to_owned(), x));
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

#[test]
fn every_form_round_trips() {
    round_trip(&with(every_form()));
    round_trip(&with(of(UnitVerdict::Equal, Vec::new())));
    round_trip(&with(of(UnitVerdict::EqualInCore, vec![row(RowVerdict::EqualInCore)])));
    round_trip(&with(of(UnitVerdict::Unknown, vec![row(RowVerdict::Unknown)])));
    // What the unit has beside its rows.
    let own = "file-scope items differ";
    round_trip(&with(OutcomeDigest {
        reason: own.into(),
        ..of(UnitVerdict::Different, Vec::new())
    }));
}

/// The forms spliced below are the ones that the crate writes.
#[test]
fn the_written_forms_are_those_of_the_spec() {
    let s = with(every_form());
    let (bytes, form) = spliced(&s);
    assert_eq!(s.to_bytes(), bytes);
    assert_eq!(Shard::from_json(&form).expect("the JSON"), s);
}

/// It is part of no digest, and a shard without it is as before.
#[test]
fn a_shard_without_the_section_has_none_of_it() {
    let s = verified();
    round_trip(&s);
    let bytes = s.to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(reader.section(59).is_none());
    assert_eq!(with(every_form()).digests, s.digests);
}

/// An image with errors has a record, and it says nothing but unknown.
#[test]
fn a_reader_that_does_not_parse_is_unknown() {
    let outcome =
        Outcome { status: Status::Diagnosed, errors: 1, warnings: 0, message: "no".to_owned() };
    let shard = |x| Shard {
        outcome: outcome.clone(),
        digests: None,
        names: None,
        verdict: None,
        ..with(x)
    };
    let mut x = OutcomeDigest {
        reason: "UnitHasErrors".into(),
        live: RowCounts::default(),
        ..of(UnitVerdict::Unknown, Vec::new())
    };
    round_trip(&shard(x.clone()));
    x.unit = UnitVerdict::Equal;
    x.reason.clear();
    refused(&shard(x), "sections.outcome_digest", "known in a shard whose status is not ok");
}

#[test]
fn a_shard_of_another_phase_has_none() {
    let s = Shard { phase: Phase::Map, binding: None, verdict: None, ..with(every_form()) };
    refused(&s, "sections.outcome_digest", "phase is not verify");
}

/// `Equal` accepts a reader: no row and no word may say otherwise.
#[test]
fn a_verdict_that_its_rows_do_not_give_is_refused() {
    use RowVerdict::{Added, Different, EqualInCore, Removed, Unknown};
    let what = "not that of its rows";
    for verdict in [EqualInCore, Different, Unknown, Added, Removed] {
        let x = of(UnitVerdict::Equal, vec![row(verdict)]);
        refused(&with(x), "sections.outcome_digest", what);
    }
    let said = OutcomeDigest { reason: "x".into(), ..of(UnitVerdict::Equal, Vec::new()) };
    refused(&with(said), "sections.outcome_digest", what);
    for (unit, verdict) in [
        (UnitVerdict::EqualInCore, Unknown),
        (UnitVerdict::EqualInCore, Different),
        (UnitVerdict::Unknown, Different),
        (UnitVerdict::Unknown, Added),
        (UnitVerdict::Unknown, Removed),
    ] {
        refused(&with(of(unit, vec![row(verdict)])), "sections.outcome_digest", what);
    }
}

#[test]
fn counts_and_lists_agree() {
    let many = |n: usize| of(UnitVerdict::Different, vec![row(RowVerdict::Different); n]);
    let at = "sections.outcome_digest";
    refused(&with(many(LISTED_MAX + 1)), at, "first 50 rows");
    let mut cut = many(LISTED_MAX + 1);
    cut.rows.truncate(LISTED_MAX);
    round_trip(&with(cut.clone()));
    cut.rows.truncate(LISTED_MAX - 1);
    refused(&with(cut), at, "first 50 rows");

    let mut x = every_form();
    x.reasons[0].1 += 1;
    refused(&with(x), at, "not those of its unknown rows");
    let mut x = every_form();
    // The JSON form has no such number.
    x.live.added = u64::MAX;
    assert!(with(x).validate().unwrap_err().contains("do not fit"));
    let mut x = every_form();
    x.reasons.swap(0, 1);
    refused(&with(x), "sections.outcome_digest.reasons[1]", "strictly ascending");
    let mut x = every_form();
    x.reasons[0].0.clear();
    refused(&with(x), "sections.outcome_digest.reasons[0]", "empty or longer");
    let mut x = every_form();
    x.reasons[0].1 = 2;
    x.reasons[1].1 = 0;
    refused(&with(x), "sections.outcome_digest.reasons[1]", "has no row");
}

#[test]
fn a_row_that_says_two_things_is_refused() {
    type Break = fn(&mut OutcomeRow);
    let broken: [(usize, Break, &str); 6] = [
        (0, |r| r.name = "n".repeat(MESSAGE_MAX + 1), "longer than 4096"),
        (0, |r| r.verdict = RowVerdict::Equal, "row is equal"),
        (0, |r| r.components.name_text = true, "exactly if it is equal in core"),
        (1, |r| r.components.position = false, "exactly if it is equal in core"),
        (0, |r| r.reason = "x".into(), "exactly if it is unknown"),
        (2, |r| r.reason.clear(), "exactly if it is unknown"),
    ];
    for (i, change, what) in broken {
        let mut x = every_form();
        change(&mut x.rows[i]);
        refused(&with(x), &format!("sections.outcome_digest.rows[{i}]"), what);
    }
}

#[test]
fn a_key_is_32_lower_case_digits() {
    let s = with(every_form());
    let text = json::write_compact(&s.to_json()).unwrap();
    let key = "0123456789abcdeffedcba9876543210";
    assert!(text.contains(key));
    for other in ["0123", "0123456789ABCDEFFEDCBA9876543210", "+123456789abcdeffedcba9876543210"] {
        let form = json::parse(text.replacen(key, other, 1).as_bytes()).unwrap();
        let said = Shard::from_json(&form).expect_err(other);
        assert!(said.message.contains("not a row key"), "{said:?}");
    }
}

/// `spec/landed/migrate/WP-963.md` §3, `spec/landed/migrate/WP-982.md` §2: the list of a unit
/// in which nothing differs but the texts of strings has no end. One row of another kind,
/// and it has one.
#[test]
fn wp963_rows_that_differ_by_a_text_alone_are_all_listed() {
    let both = Components { spelled_text: true, ..Components::NAME_TEXT };
    for components in [Components::NAME_TEXT, Components::SPELLED_TEXT, both] {
        texts_are_all_listed(components);
    }
}

fn texts_are_all_listed(components: Components) {
    let text = OutcomeRow { components, ..row(RowVerdict::EqualInCore) };
    let rows = vec![text.clone(); LISTED_MAX + 1];
    let all = of(UnitVerdict::EqualInCore, rows);
    assert!(all.lists_all());
    round_trip(&with(all.clone()));
    // The list of an older shard ends, and does not say that it is whole.
    let mut cut = all.clone();
    cut.rows.truncate(LISTED_MAX);
    assert!(!cut.lists_all());
    round_trip(&with(cut));
    let place = Components { position: true, ..components };
    for other in [row(RowVerdict::EqualInCore), OutcomeRow { components: place, ..text.clone() }] {
        let mut mixed = vec![text.clone(); LISTED_MAX];
        mixed.push(other);
        let mixed = of(UnitVerdict::EqualInCore, mixed);
        assert!(!mixed.lists_all());
        refused(&with(mixed), "sections.outcome_digest", "first 50 rows");
    }
}
