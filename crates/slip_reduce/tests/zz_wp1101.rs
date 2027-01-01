//! Review probe.

#![forbid(unsafe_code)]

#[allow(dead_code, reason = "a part of the shared helper")]
#[path = "../../slip_kiln/tests/common/work_root.rs"]
mod work_root;

use slip_model::edits::{
    Claim, Edits, GroupMember, InsertClaim, InsertStance, Piece, Place, Reason, Role,
    SCHEME as EDITS_SCHEME, Side, Stance, Subject, TokenRange, tiers,
};
use slip_model::editset::{Cause, InsertSite, SetState};
use slip_model::formats;
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, FileRef, Outcome, Phase, Shard, Status};
use slip_reduce::{HeaderUnits, Options, ReduceError, Shards, reduce, reduce_guarded};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

/// A scratch directory under `$SLIP_TEST_ROOT` when set, else
/// `CARGO_TARGET_TMPDIR` (`spec/harness.md` §11.5), never the system's.
fn scratch(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::from_cargo_root(work_root::work_root_or, &format!("wp174-reduce-{name}"))
        .unwrap()
}

fn request(indivisible: bool, owned: &[&[u8]], readonly: &[&[u8]]) -> (Transform, Digest) {
    let t = Transform {
        kind: TransformKind::Script,
        ownership: Ownership {
            owned: owned.iter().map(|p| p.to_vec()).collect(),
            readonly: readonly.iter().map(|p| p.to_vec()).collect(),
        },
        indivisible,
        rename: None,
        batch: Vec::new(),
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
    let subjects = if claims.iter().any(|c| !c.subjects.is_empty())
        || insertions.iter().any(|c| !c.subjects.is_empty())
    {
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
        free_in: None,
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
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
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

/// Two groups that hold one edit in two forms are one group, insertions included:
/// a rejected member of either takes down the insertions of both.
#[test]
fn zz_wp1101_joined_groups_take_their_insertions_with_them() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let shared = |p: Piece| Claim { subjects: vec![d(0x10)], ..replace_claim(10, 14, vec![p]) };
    let literal = shared(Piece::Literal(b"U".to_vec()));
    let spelled = shared(Piece::Spelled { key: d(0x10), text: b"U".to_vec() });
    let other = replace_claim(30, 34, vec![Piece::Literal(b"x".to_vec())]);
    let keep = Claim { stance: Stance::Keep, ..replace_claim(30, 34, vec![]) };
    let first = insert_claim(20, Side::Before, 0, (20, 24), b"// one");
    let second = insert_claim(50, Side::Before, 0, (50, 54), b"// two");
    let shards = VecShards(vec![
        make_shard(
            d(1),
            req_id,
            f.clone(),
            vec![literal],
            vec![first],
            vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]],
        ),
        make_shard(
            d(2),
            req_id,
            f.clone(),
            vec![spelled, other],
            vec![second],
            vec![vec![GroupMember::Replace(0), GroupMember::Replace(1), GroupMember::Insert(0)]],
        ),
        make_shard(d(3), req_id, f, vec![keep], vec![], vec![]),
    ]);
    let scratch_case = scratch("zz_joined_inserts");
    let out =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert!(out.edits.edits.is_empty(), "{:?}", out.edits.edits);
    assert!(out.edits.insertions.edits.is_empty(), "{:?}", out.edits.insertions.edits);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
