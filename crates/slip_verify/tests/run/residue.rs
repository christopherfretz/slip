//! `spec/verify.md` §10.2, migration residue grading across both images.

use std::collections::BTreeMap;

use slip_model::FileRef;
use slip_model::overlay::{Content, Overlay, OverlayFile, ResidueSite};

use super::{
    Declared, Digest, MAP_OK, Phase, Report, RunVerdict, Shard, State, Status, Value, at, d,
    header, tier_shard, unparsed_shard, verified,
};

const FILE: &[u8] = b"/s/has-residue.h";
const MAIN: &[u8] = b"/s/main.cpp";
const OVERLAY: Digest = Digest([0xbb; 32]);

fn report(observers: u64, named: &[u8]) -> Report {
    let content = Content { size: 1, content: d(0xa0) };
    let overlay = Overlay {
        edits: d(0xaa),
        files: vec![OverlayFile {
            path: FILE.to_vec(),
            pre: content,
            post: content,
            spans: vec![],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: Vec::new(),
        residue: vec![ResidueSite {
            path: FILE.to_vec(),
            lo: 0,
            hi: 1,
            expected_entities: vec![],
            reasons: vec!["macro_body".to_owned()],
            observers: named.iter().copied().map(d).collect(),
        }],
    };
    let mut r = Report::new(header(vec![], observers), &Declared::none());
    r.overlay(OVERLAY, &overlay);
    r
}

fn input(path: &[u8]) -> Vec<FileRef> {
    vec![FileRef { path: path.to_vec(), size: 1, content: d(0xa0) }]
}

fn map(obs: u8, path: &[u8]) -> Shard {
    let mut s = verified(obs);
    s.phase = Phase::Map;
    s.round = 0;
    s.binding = None;
    s.verdict = None;
    s.counters.clear();
    s.inputs = Some(input(path));
    s.validate().unwrap();
    s
}

fn with_overlay(mut shard: Shard) -> Shard {
    shard.binding.as_mut().unwrap().overlay = Some(OVERLAY);
    shard
}

fn assert_row(row: &Value, observer: u8, independent: State) {
    assert_eq!(row.get("observer").unwrap().as_str(), Some(d(observer).to_string().as_str()));
    assert_eq!(row.get("state").unwrap().as_str(), Some("unverifiable"));
    assert_eq!(row.get("message").unwrap().as_str(), Some("residue"));
    assert_eq!(
        row.get("independent").unwrap().get("state").unwrap().as_str(),
        Some(independent.name())
    );
}

#[test]
fn residue_matches_recorded_inputs_in_either_image() {
    let mut r = report(3, &[]);
    r.set_pattern_premise(true, true, false);
    let mut post = with_overlay(verified(2));
    post.inputs = Some(input(FILE));
    r.record_residue_inputs(&d(1), &map(1, FILE));
    r.add_at(0, &d(1), MAIN, Some(&with_overlay(verified(1))), MAP_OK);
    r.add_at(1, &d(2), MAIN, Some(&post), MAP_OK);
    // Other rounds cannot establish that this observer read the residue.
    let mut foreign = map(3, FILE);
    foreign.round += 1;
    r.record_residue_inputs(&d(3), &foreign);
    r.add_at(2, &d(3), MAIN, Some(&with_overlay(verified(3))), MAP_OK);

    assert_eq!(r.accepting_observers(), vec![d(3)]);
    assert_eq!(r.states()[at(State::Verified)], 1);
    assert_eq!(r.states()[at(State::Unverifiable)], 2);
    assert!(!r.run_wide_failure());
    assert_eq!(r.verdict(), RunVerdict::Incomplete);
    let j = r.to_json();
    let rows = j.get("not_verified").unwrap().as_array().unwrap();
    assert_row(&rows[0], 1, State::Verified);
    assert_row(&rows[1], 2, State::Verified);
    assert_eq!(j.get("outcome_verdict").unwrap().as_str(), Some("not_verified"));
    assert_eq!(j.get("observers").unwrap().get("strict_verified").unwrap().as_u64(), Some(1));
}

#[test]
fn residue_grade_survives_failed_or_missing_post_job() {
    let mut r = report(3, &[1, 2]);
    r.add_at(0, &d(1), MAIN, None, None);
    r.add_failed_at(1, &d(2), MAIN, "bad ownership list".to_owned());
    r.record_residue_inputs(&d(3), &map(3, FILE));
    let failed = unparsed_shard(3, Status::Failed, "worker exited");
    r.add_at(2, &d(3), MAIN, Some(&failed), MAP_OK);

    assert_eq!(r.states()[at(State::Unverifiable)], 3);
    assert!(r.accepting_observers().is_empty());
    assert_eq!(r.verdict(), RunVerdict::Incomplete);
    let j = r.to_json();
    let rows = j.get("not_verified").unwrap().as_array().unwrap();
    for (row, observer, message) in
        [(&rows[0], 1, ""), (&rows[1], 2, "bad ownership list"), (&rows[2], 3, "worker exited")]
    {
        assert_row(row, observer, State::Failed);
        assert_eq!(row.get("independent").unwrap().get("message").unwrap().as_str(), Some(message));
    }
}

#[test]
fn residue_grade_keeps_a_post_image_parse_diagnostic() {
    let mut r = report(1, &[]);
    let mut post = with_overlay(unparsed_shard(1, Status::Diagnosed, "missing semicolon"));
    post.inputs = Some(input(FILE));
    r.add_at(0, &d(1), MAIN, Some(&post), MAP_OK);

    assert_eq!(r.verdict(), RunVerdict::NotVerified);
    let j = r.to_json();
    let row = &j.get("not_verified").unwrap().as_array().unwrap()[0];
    assert_row(row, 1, State::NotParsed);
    assert_eq!(
        row.get("independent").unwrap().get("message").unwrap().as_str(),
        Some("missing semicolon")
    );
}

#[test]
fn residue_grade_blocks_unchanged_shortcut() {
    let mut r = report(2, &[1]);
    r.identities(BTreeMap::from([(FILE.to_vec(), (1, 1)), (MAIN.to_vec(), (1, 2))]));
    r.add_unchanged_at(0, &d(1), MAIN, &map(1, MAIN));
    r.add_unchanged_at(1, &d(2), MAIN, &map(2, MAIN));

    assert_eq!(r.accepting_observers(), vec![d(2)]);
    assert_eq!(r.states()[at(State::Unchanged)], 1);
    assert_eq!(r.verdict(), RunVerdict::Incomplete);
    let j = r.to_json();
    let rows = j.get("not_verified").unwrap().as_array().unwrap();
    assert_row(&rows[0], 1, State::Unchanged);
}

#[test]
fn residue_grade_blocks_outcome_waiver_and_keeps_findings() {
    let mut r = report(2, &[1]);
    r.set_pattern_premise(true, true, false);
    for observer in 1..=2 {
        let shard = with_overlay(tier_shard(observer, u64::from(observer), true));
        r.add_at(u64::from(observer - 1), &d(observer), MAIN, Some(&shard), MAP_OK);
    }

    assert_eq!(r.verified_by_outcome(), vec![d(2)]);
    assert_eq!(r.verdict(), RunVerdict::NotVerified);
    let j = r.to_json();
    assert_eq!(j.get("outcome_verdict").unwrap().as_str(), Some("not_verified"));
    let rows = j.get("not_verified").unwrap().as_array().unwrap();
    assert_row(&rows[0], 1, State::Mismatch);
    assert_eq!(rows[0].get("findings").unwrap().as_u64(), Some(1));
    assert_eq!(j.get("findings").unwrap().get("total").unwrap().as_u64(), Some(3));
}
