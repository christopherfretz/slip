//! WP-174: reduce tests for insertion claims (`spec/edits.md` §5.3–§5.5).
//!
//! Named tests from `docs/wp/WP-174.md`:
//! - `insert_unanimous` (`insert-unanimous`)
//! - `insert_divergent` (`insert-divergent`)
//! - `insert_refuse_wins_site` (`insert-refuse-wins-site`)
//! - `insert_inside_replaced_contested` (`insert-inside-replaced-contested`)
//! - `insert_in_readonly_file_refused` (`insert-in-readonly-file-refused`)
//!
//! Plus: different `side` at one offset stays distinct (mutation 5),
//! insertion carried by a copy survives, mixed groups, and cyclic copies.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use slip_model::edits::{
    Claim, Edits, GroupMember, InsertClaim, InsertStance, Piece, Place, Reason,
    SCHEME as EDITS_SCHEME, Side, Stance, TokenRange, tiers,
};
use slip_model::editset::{Cause, SetState};
use slip_model::formats;
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, FileRef, Outcome, Phase, Shard, Status};
use slip_reduce::{Options, ReduceError, Shards, reduce};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::var_os("SLIP_TEST_ROOT")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("wp174-reduce-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn request(indivisible: bool, owned: &[&[u8]], readonly: &[&[u8]]) -> (Transform, Digest) {
    let t = Transform {
        kind: TransformKind::Script,
        ownership: Ownership {
            owned: owned.iter().map(|p| p.to_vec()).collect(),
            readonly: readonly.iter().map(|p| p.to_vec()).collect(),
            rebuilt: vec![],
        },
        indivisible,
        rename: None,
        script: Some(Script {
            id: d(0x44),
            file: b"/t/x.cc".to_vec(),
            options: vec![],
            steps: 1000,
            bytes: 1000,
            depth: 64,
        }),
    };
    let id = formats::content_id(&t.to_bytes()).unwrap();
    (t, id)
}

struct VecShards(Vec<(Digest, Vec<u8>)>);

impl Shards for VecShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.0[index].0
    }
}

fn make_shard(
    obs: Digest,
    req_id: Digest,
    files: Vec<FileRef>,
    claims: Vec<Claim>,
    insertions: Vec<InsertClaim>,
    insert_groups: Vec<Vec<GroupMember>>,
) -> (Digest, Vec<u8>) {
    let mut edits = Edits {
        scheme: EDITS_SCHEME,
        transform: req_id,
        failure: None,
        files,
        subjects: vec![],
        links: vec![],
        claims,
        groups: vec![],
        reports: vec![],
        changed: vec![],
        renamed: vec![],
        instances: vec![],
        insertions,
        insert_groups,
    };
    edits.normalise();
    let shard = Shard {
        observer: obs,
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(edits.files.clone()),
        counters: vec![],
        digests: None,
        verdict: None,
        edits: Some(edits),
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
    };
    shard.validate().unwrap();
    (obs, shard.to_bytes())
}

fn file_ref(path: &[u8], size: u64) -> FileRef {
    FileRef { path: path.to_vec(), size, content: d(0x55) }
}

fn insert_claim(at: u64, side: Side, rank: u32, tok: (u64, u64), text: &[u8]) -> InsertClaim {
    InsertClaim {
        file: 0,
        at,
        side,
        rank,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: tok.0, hi: tok.1 }),
        pieces: vec![Piece::Literal(text.to_vec())],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

fn replace_claim(lo: u64, hi: u64, pieces: Vec<Piece>) -> Claim {
    Claim {
        file: 0,
        lo,
        hi,
        stance: Stance::Replace,
        pieces,
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

/// WP-174 named test: `insert-unanimous`.
#[test]
fn insert_unanimous() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let c = insert_claim(10, Side::Before, 0, (10, 14), b"} namespace legacy {");
    let shards = VecShards(vec![
        make_shard(d(1), req_id, f.clone(), vec![], vec![c.clone()], vec![]),
        make_shard(d(2), req_id, f, vec![], vec![c], vec![]),
    ]);
    let res = reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("unanimous"))).unwrap();
    assert_eq!(res.edits.state, SetState::Accepted);
    assert_eq!(res.edits.insertions.edits.len(), 1);
    let e = &res.edits.insertions.edits[0];
    assert_eq!((e.at, e.side, e.rank), (10, Side::Before, 0));
    assert_eq!(e.observers, 2);
    assert_eq!(e.votes, 2);
    assert_eq!(e.first, vec![d(1), d(2)]);
    assert!(res.edits.insertions.refusals.is_empty());
}

/// WP-174 named test: `insert-divergent`.
#[test]
fn insert_divergent() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let c1 = insert_claim(10, Side::Before, 0, (10, 14), b"} namespace legacy {");
    let c2 = insert_claim(10, Side::Before, 0, (10, 14), b"} namespace other {");
    let shards = VecShards(vec![
        make_shard(d(1), req_id, f.clone(), vec![], vec![c1], vec![]),
        make_shard(d(2), req_id, f, vec![], vec![c2], vec![]),
    ]);
    let res = reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("divergent"))).unwrap();
    assert_eq!(res.edits.state, SetState::Refused);
    assert!(res.edits.insertions.edits.is_empty());
    assert_eq!(res.edits.insertions.refusals.len(), 1);
    let r = &res.edits.insertions.refusals[0];
    assert_eq!(r.cause, Cause::Divergent);
    assert_eq!((r.at, r.side, r.rank), (10, Side::Before, 0));
    assert_eq!(r.observers, 2);
}

/// WP-174 named test: `insert-refuse-wins-site`.
#[test]
fn insert_refuse_wins_site() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let c1 = insert_claim(10, Side::After, 0, (5, 10), b"using namespace acme;");
    let c2 = InsertClaim {
        file: 0,
        at: 10,
        side: Side::After,
        rank: 0,
        stance: InsertStance::Refuse,
        token: None,
        pieces: vec![],
        subjects: vec![],
        reason: Reason::Directive,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let shards = VecShards(vec![
        make_shard(d(1), req_id, f.clone(), vec![], vec![c1], vec![]),
        make_shard(d(2), req_id, f, vec![], vec![c2], vec![]),
    ]);
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("refuse_wins"))).unwrap();
    assert_eq!(res.edits.state, SetState::Refused);
    assert!(res.edits.insertions.edits.is_empty());
    assert_eq!(res.edits.insertions.refusals.len(), 1);
    let r = &res.edits.insertions.refusals[0];
    assert_eq!(r.cause, Cause::SiteRefused);
    assert_eq!(r.reason, Reason::Directive);
    assert_eq!(r.observers, 1);
    assert_eq!(r.first, vec![d(2)]);
}

/// WP-174 named test: `insert-inside-replaced-contested` (also kills mutation 3).
#[test]
fn insert_inside_replaced_contested() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    // Replace [10, 40) without copying it, and insert strictly inside at 20.
    let rep = replace_claim(10, 40, vec![Piece::Literal(b"replacement".to_vec())]);
    let ins = insert_claim(20, Side::Before, 0, (20, 25), b"// inside");
    let shards = VecShards(vec![make_shard(d(1), req_id, f.clone(), vec![rep], vec![ins], vec![])]);
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("inside_replaced_contested")))
            .unwrap();
    assert_eq!(res.edits.state, SetState::Refused);
    assert!(res.edits.edits.is_empty(), "containing replace must also be rejected");
    assert!(res.edits.insertions.edits.is_empty(), "insertion inside replace must not survive");
    assert_eq!(res.edits.refusals.len(), 1);
    assert_eq!(res.edits.refusals[0].cause, Cause::Contested);
    assert_eq!(res.edits.insertions.refusals.len(), 1);
    assert_eq!(res.edits.insertions.refusals[0].cause, Cause::Contested);
    assert_eq!(res.edits.insertions.refusals[0].other, Some(Place { file: 0, lo: 10, hi: 40 }));

    // Contrast: an insertion at the BOUNDARY (at == 10, side == Before, token == [10, 14))
    // of a replace [10, 14) is NOT contested!
    let rep_boundary = replace_claim(10, 14, vec![Piece::Literal(b"acme::Mine".to_vec())]);
    let ins_boundary = insert_claim(10, Side::Before, 0, (10, 14), b"} namespace legacy {");
    let shards2 = VecShards(vec![make_shard(
        d(1),
        req_id,
        f,
        vec![rep_boundary],
        vec![ins_boundary],
        vec![],
    )]);
    let res2 =
        reduce(&req, req_id, d(9), 1, &shards2, &Options::new(scratch("boundary_ok"))).unwrap();
    assert_eq!(res2.edits.state, SetState::Accepted);
    assert_eq!(res2.edits.edits.len(), 1);
    assert_eq!(res2.edits.insertions.edits.len(), 1);
}

/// WP-174 named test: `insert-in-readonly-file-refused`.
#[test]
fn insert_in_readonly_file_refused() {
    let (req, req_id) = request(false, &[b"/src"], &[b"/src/third_party"]);
    let f = vec![file_ref(b"/src/third_party/dep.h", 100)];

    // 1. Attempting an `Insert` claim in a readonly (not owned) file fails pass 1 with Input error.
    let bad_ins = insert_claim(10, Side::Before, 0, (10, 14), b"// nope");
    let shards =
        VecShards(vec![make_shard(d(1), req_id, f.clone(), vec![], vec![bad_ins], vec![])]);
    let err =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("ro_input"))).unwrap_err();
    match err {
        ReduceError::Input { observer, message } => {
            assert_eq!(observer, d(1));
            assert!(message.contains("does not own"), "{message}");
        }
        other => panic!("expected Input error, got {other:?}"),
    }

    // 2. A map-side `Refuse(NotOwned)` at an insertion site in a readonly file produces a
    //    `SiteRefused(NotOwned)` refusal and refuses the edit set.
    let ref_ins = InsertClaim {
        file: 0,
        at: 10,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Refuse,
        token: None,
        pieces: vec![],
        subjects: vec![],
        reason: Reason::NotOwned,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let shards2 = VecShards(vec![make_shard(d(1), req_id, f, vec![], vec![ref_ins], vec![])]);
    let res = reduce(&req, req_id, d(9), 1, &shards2, &Options::new(scratch("ro_refuse"))).unwrap();
    assert_eq!(res.edits.state, SetState::Refused);
    assert_eq!(res.edits.insertions.refusals.len(), 1);
    assert_eq!(res.edits.insertions.refusals[0].cause, Cause::SiteRefused);
    assert_eq!(res.edits.insertions.refusals[0].reason, Reason::NotOwned);
}

/// Kills mutation 5: two insertions of different `side` at one offset must NOT
/// collapse into one site.
#[test]
fn insert_different_sides_at_one_offset_are_distinct_sites() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let after = insert_claim(20, Side::After, 0, (15, 20), b"// after prev");
    let before = insert_claim(20, Side::Before, 0, (20, 25), b"// before next");
    let shards = VecShards(vec![make_shard(d(1), req_id, f, vec![], vec![after, before], vec![])]);
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("distinct_sides"))).unwrap();
    assert_eq!(res.edits.state, SetState::Accepted);
    assert_eq!(res.edits.insertions.edits.len(), 2);
    assert_eq!(res.edits.insertions.edits[0].side, Side::After);
    assert_eq!(res.edits.insertions.edits[1].side, Side::Before);
    assert!(res.edits.insertions.refusals.is_empty());
}

/// An insertion strictly inside a replaced range IS accepted when carried by
/// an effective `Copy` of its bound token.
#[test]
fn insert_inside_replaced_but_carried_by_copy_is_accepted() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let del = replace_claim(10, 40, vec![]);
    let paste = replace_claim(60, 65, vec![Piece::Copy(Place { file: 0, lo: 10, hi: 40 })]);
    let ins = insert_claim(20, Side::Before, 0, (20, 25), b"// carried");
    let shards = VecShards(vec![make_shard(d(1), req_id, f, vec![del, paste], vec![ins], vec![])]);
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("carried_copy"))).unwrap();
    assert_eq!(res.edits.state, SetState::Accepted);
    assert_eq!(res.edits.edits.len(), 2);
    assert_eq!(res.edits.insertions.edits.len(), 1);
    assert!(res.edits.refusals.is_empty());
    assert!(res.edits.insertions.refusals.is_empty());
}
