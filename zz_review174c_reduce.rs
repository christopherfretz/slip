//! Review-C reduce probes for WP-174 FR2 (MF1). Not part of the PR.
#![allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]
use std::path::PathBuf;

use slip_model::edits::{
    Claim, Edits, GroupMember, InsertClaim, InsertStance, Piece, Place, Reason, Role,
    SCHEME as EDITS_SCHEME, Side, Stance, Subject, TokenRange, tiers,
};
use slip_model::editset::{Cause, InsertSite, SetState};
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

fn seed_subject() -> Subject {
    Subject {
        id: d(0x10),
        rule: None,
        role: Role::Seed,
        of: vec![],
        flags: 0,
        display: "ns::s".into(),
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
    let subjects = if insertions.iter().any(|c| !c.subjects.is_empty()) {
        vec![seed_subject()]
    } else {
        vec![]
    };
    let mut edits = Edits {
        scheme: EDITS_SCHEME,
        transform: req_id,
        failure: None,
        files,
        subjects,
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
        relaxed: None,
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
        subjects: vec![d(0x10)],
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

/// MF1 end to end: a dependent piece inside an insert CLAIM (reduce carries
/// it into the insertion edit, set.rs) makes reduce fail closed, by name.
#[test]
fn zzc_reduce_dependent_inside_insert_claim() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let mut ic = insert_claim(10, Side::Before, 0, (10, 13), b"x");
    ic.pieces = vec![
        Piece::Literal(b"auto c = ".to_vec()),
        Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() },
        Piece::Literal(b";".to_vec()),
    ];
    let shards = VecShards(vec![make_shard(d(1), req_id, f.clone(), vec![], vec![ic.clone()], vec![])]);
    let r = reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("zzc_dep_in_claim")));
    match r {
        Err(e) => {
            let s = e.to_string();
            eprintln!("reduce error: {s}");
            assert!(s.contains("dependent") && s.contains("insertions"), "{s}");
        }
        Ok(x) => panic!("reduce accepted: tokens={:?} ins={}", x.declared.map(|d| d.tokens().len()), x.edits.insertions.edits.len()),
    }
    // control: the same claim from two observers that disagree is contested,
    // so no insertion is accepted and a dependent replace elsewhere still lands
    let mut ic2 = ic.clone();
    ic2.pieces = vec![Piece::Literal(b"other;".to_vec())];
    let dep_rep = replace_claim(20, 23, vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }]);
    let shards = VecShards(vec![
        make_shard(d(1), req_id, f.clone(), vec![dep_rep.clone()], vec![ic], vec![]),
        make_shard(d(2), req_id, f.clone(), vec![dep_rep], vec![ic2], vec![]),
    ]);
    let r = reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch("zzc_dep_contested")));
    match r {
        Ok(x) => eprintln!(
            "contested: state={:?} ins={} refusals={} tokens={:?}",
            x.edits.state,
            x.edits.insertions.edits.len(),
            x.edits.insertions.refusals.len(),
            x.declared.map(|d| d.tokens().len())
        ),
        Err(e) => eprintln!("contested: reduce error {e}"),
    }
}
