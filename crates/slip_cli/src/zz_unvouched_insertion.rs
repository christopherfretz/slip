//! Review probe: the unvouched-edit guard must also reject an accepted
//! insertion (not only a replacement edit) in a file that only a reader whose
//! final map failed lists. Kills "drop the insertions arm of the guard".

use super::*;
use slip_model::FileRef;
use slip_model::edits::{Piece, Side, TokenRange, tiers};
use slip_model::editset::{InsertEdit, SCHEME, SetInsertions};
use slip_reduce::fold::{FrozenFile, FrozenObserver};

fn failed_track(path: &[u8]) -> UnitTrack {
    let mut track = UnitTrack {
        observer: content_digest(b"observer"),
        main_path: b"a.cpp".to_vec(),
        round0_status: Status::Ok,
        inputs: BTreeSet::new(),
        refusal_reasons: BTreeSet::new(),
        proposed_edits_last_round: false,
        survey_indeterminate: BTreeMap::new(),
        rounds: vec![UnitRound { round: 1, ..UnitRound::default() }],
    };
    track.inputs.insert(path.to_vec());
    track.map_failed("map_failed", "qualifier chain forks".to_owned());
    track
}

#[test]
fn zz_unvouched_guard_rejects_an_insertion_in_an_unvouched_file() {
    let path = b"/src/reading-only.h";
    let failed = failed_track(path);
    let mut frozen = BTreeMap::new();
    assert_eq!(join_failed_maps(&mut frozen, std::slice::from_ref(&failed), 2), 1);
    let explanation = FrozenExplain {
        observers: vec![FrozenObserver {
            observer: failed.observer,
            failure: frozen[&failed.observer].clone(),
            files: vec![FrozenFile { path: path.to_vec(), incomplete_blobs: BTreeSet::new() }],
            units: BTreeMap::new(),
            marginal_units: 0,
        }],
        ..FrozenExplain::default()
    };
    let key = content_digest(b"test");
    let set = EditSet {
        scheme: SCHEME,
        plan: key,
        round: 2,
        transform: key,
        basis: key,
        state: SetState::Accepted,
        files: vec![FileRef { path: path.to_vec(), size: 1, content: content_digest(b"x") }],
        subjects: Vec::new(),
        rules: Vec::new(),
        edits: Vec::new(),
        groups: Vec::new(),
        changed: Vec::new(),
        kept: Vec::new(),
        unresolved: Vec::new(),
        refusals: Vec::new(),
        reports: Vec::new(),
        failures: Vec::new(),
        unparsed: vec![failed.observer],
        counters: Vec::new(),
        instances: Vec::new(),
        unresolved_reasons: Vec::new(),
        insertions: SetInsertions {
            edits: vec![InsertEdit {
                file: 0,
                at: 0,
                side: Side::Before,
                rank: 0,
                token: TokenRange { lo: 0, hi: 1 },
                pieces: vec![Piece::Literal(b"y".to_vec())],
                subjects: Vec::new(),
                tiers: tiers::T0,
                macro_site: None,
                notes: Vec::new(),
                observers: 1,
                votes: 1,
                first: vec![failed.observer],
            }],
            ..SetInsertions::default()
        },
        pins: Vec::new(),
    };
    assert_eq!(unvouched_edit(&set, &explanation, std::slice::from_ref(&failed)), Some(&path[..]));
}
