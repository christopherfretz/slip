//! Section 65 (`made_by`, ignorable) of a map shard (`spec/model.md` §8.13; design
//! 254r2 §1.2, WP-254 fix round 3): round trips in both forms, its invariants in both
//! forms, a shard without it unchanged in its bytes, and the ignorable contract (an
//! older reader that does not know 65 skips it).

use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::formats::{dump, undump};
use slip_model::json::{self, Value};
use slip_model::migrate::{Facts, MigrateRule};
use slip_model::wire::ErrorKind;
use slip_model::{Digest, MadeBy, Outcome, Phase, Shard, Status};

const SECTION_ID: u64 = 65;
const FACTS_ID: u64 = 40;

fn map_shard(facts: bool, made_by: Option<MadeBy>) -> Shard {
    Shard {
        observer: Digest([0x65; 32]),
        phase: Phase::Map,
        round: 0,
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
        token_homes: None,
        watched_rows: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        facts: facts.then(|| Facts {
            rule: MigrateRule::parse("legacy", "acme").unwrap(),
            pp_complete: true,
            blobs: vec![Digest([0x40; 32])],
        }),
        consulted: None,
        cmdline_skipped: None,
        pins: None,
        read_only_cuts: None,
        made_by,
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

fn sample() -> MadeBy {
    MadeBy { tool: Digest([0xa1; 32]), files: Digest([0xf1; 32]), cover_records: None }
}

#[test]
fn made_by_is_an_ignorable_section() {
    const { assert!(SECTION_ID >= FIRST_IGNORABLE) };
}

#[test]
fn made_by_round_trips_in_both_forms() {
    let s = map_shard(true, Some(sample()));
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut payload = vec![0xa1; 32];
    payload.extend([0xf1; 32]);
    assert_eq!(r.section(SECTION_ID).unwrap(), payload.as_slice());

    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"made_by\""), "{text}");
    assert!(!text.contains("\"#65\""), "{text}");
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(Shard::from_json(&v).unwrap(), s);
}

#[test]
fn made_by_with_cover_records_round_trips() {
    let s = map_shard(true, Some(MadeBy { cover_records: Some(Digest([0xce; 32])), ..sample() }));
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(r.section(SECTION_ID).unwrap().len(), 96);
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"cover_records\""), "{text}");
    assert_eq!(undump(&json::parse(text.as_bytes()).unwrap()).unwrap(), bytes);
}

#[test]
fn a_shard_without_made_by_keeps_its_bytes() {
    let s = map_shard(true, None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.ids().all(|id| id != SECTION_ID));
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    // The content id differs with the section: a re-stamped shard is another shard.
    assert_ne!(
        slip_model::formats::content_id(&bytes).unwrap(),
        slip_model::formats::content_id(&map_shard(true, Some(sample())).to_bytes()).unwrap()
    );
}

/// Drops section `drop` from a valid shard's bytes and reseals the container (the
/// writer refuses an invalid value, so an invalid shard is made at the byte level).
fn without_section(bytes: &[u8], drop: u64) -> Vec<u8> {
    let r = Reader::open(bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    let ids: Vec<u64> = r.ids().collect();
    for id in ids.into_iter().filter(|&id| id != drop) {
        w.section(id, r.section(id).unwrap());
    }
    w.finish()
}

fn sections(v: &mut Value) -> &mut Vec<(String, Value)> {
    let Value::Object(root) = v else { panic!("a shard's JSON form is an object") };
    let Some((_, Value::Object(secs))) = root.iter_mut().find(|(k, _)| k == "sections") else {
        panic!("no sections object")
    };
    secs
}

/// Invariants: phase `map`, and `facts` present (§8.13), in the value, the binary
/// form and the JSON form.
#[test]
fn made_by_invariants() {
    let no_facts = map_shard(false, Some(sample()));
    let err = no_facts.validate().unwrap_err();
    assert!(err.contains("no facts section"), "{err}");

    let good = map_shard(true, Some(sample()));
    let bytes = without_section(&good.to_bytes(), FACTS_ID);
    let err = Shard::from_bytes(&bytes).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed, "{err:?}");
    assert!(err.to_string().contains("no facts section"), "{err}");

    let mut v = good.to_json();
    sections(&mut v).retain(|(k, _)| k != "facts");
    let err = Shard::from_json(&v).unwrap_err();
    assert_eq!(err.path, "sections.made_by");
    assert!(err.message.contains("no facts section"), "{err:?}");

    let mut verify = map_shard(false, Some(sample()));
    verify.phase = Phase::Verify;
    verify.round = 1;
    let err = verify.validate().unwrap_err();
    assert!(err.contains("phase is not map"), "{err}");
    let mut v = map_shard(false, None).to_json();
    let secs = sections(&mut v);
    if let Some((_, Value::Object(hdr))) = secs.iter_mut().find(|(k, _)| k == "header") {
        for (k, x) in hdr.iter_mut() {
            match k.as_str() {
                "phase" => *x = Value::Str("verify".to_owned()),
                "round" => *x = Value::Int(1),
                _ => {}
            }
        }
    }
    let mut with = good.to_json();
    let m = sections(&mut with).iter().find(|(k, _)| k == "made_by").unwrap().1.clone();
    secs.push(("made_by".to_owned(), m));
    let err = Shard::from_json(&v).unwrap_err();
    assert_eq!(err.path, "sections.made_by", "{err:?}");
    assert!(err.message.contains("phase is not map"), "{err:?}");
}
