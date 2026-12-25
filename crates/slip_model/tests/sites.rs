//! Section 70 (`sites`, ignorable) of a verify shard (`spec/model.md` §8.13; WP-799): round
//! trips in both forms, its invariant, and the names it keeps.

use slip_model::container::{FIRST_IGNORABLE, Reader};
use slip_model::formats::{dump, undump};
use slip_model::json;
use slip_model::relaxed::SubstitutionSites;
use slip_model::{Digest, Outcome, Phase, Shard, Status};

const SECTION_ID: u64 = 70;

fn shard(phase: Phase, sites: Vec<SubstitutionSites>) -> Shard {
    Shard {
        observer: Digest([0x70; 32]),
        phase,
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
        c_homes: None,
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
        sites: Some(sites),
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        base_image: None,
    }
}

fn sample() -> Vec<SubstitutionSites> {
    let known = vec!["f(int)".to_owned(), "n::C<int>".to_owned()];
    let place =
        |key, holders, further| SubstitutionSites { key: Digest([key; 32]), holders, further };
    vec![place(1, None, false), place(2, Some(known), true), place(3, Some(Vec::new()), false)]
}

#[test]
fn wp799_sites_round_trip_in_both_forms() {
    const { assert!(SECTION_ID >= FIRST_IGNORABLE) };
    let s = shard(Phase::Verify, sample());
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    assert!(
        Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap().section(SECTION_ID).is_some()
    );
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"sites\"") && !text.contains("\"#70\""), "{text}");
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(Shard::from_json(&v).unwrap(), s);
}

#[test]
fn wp799_sites_are_of_a_verify_shard() {
    let error = shard(Phase::Map, sample()).validate().unwrap_err();
    assert!(error.to_string().contains("phase is not verify"), "{error}");
}
