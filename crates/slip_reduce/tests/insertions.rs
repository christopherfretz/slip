//! WP-174: reduce tests for insertion claims (`spec/edits.md` §5.3–§5.5).
//!
//! Named tests from `docs/wp/WP-174.md`:
//! - `insert_unanimous` (`insert-unanimous`)
//! - `insert_divergent` (`insert-divergent`)
//! - `insert_refuse_wins_site` (`insert-refuse-wins-site`)
//! - `insert_inside_replaced_contested` (`insert-inside-replaced-contested`)
//! - `insert_in_readonly_file_refused` (`insert-in-readonly-file-refused`)
//!
//! Additional tests (incl. WP-174 FR1):
//! - `insert_different_sides_at_one_offset_are_distinct_sites` (mutation 5)
//! - `insert_inside_replaced_but_carried_by_copy_is_accepted`
//! - `insert_keep_and_unresolved_at_site` (S2 X1)
//! - `insert_after_at_replace_hi_accepted` (S2 X5)
//! - `insert_inside_keep_or_unresolved_contested` (S2 X2)
//! - `insert_order_independence` (S2)
//! - `insert_mixed_groups` (S2)
//! - `insert_cyclic_sets` (S2)
//! - `insert_sites_counted_in_reduce_counters` (`reduce.sites*`)
//! - `g1_refuses_a_set_with_an_insertion_edit` (WP-174 I0, guard G1)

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
            rebuilt: vec![],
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
        rebuilt_use: None,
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
    let scratch_case = scratch("unanimous");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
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
    let scratch_case = scratch("divergent");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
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
    let scratch_case = scratch("refuse_wins");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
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
    let scratch_case = scratch("inside_replaced_contested");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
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
    let scratch_case = scratch("boundary_ok");
    let res2 =
        reduce(&req, req_id, d(9), 1, &shards2, &Options::new(scratch_case.to_path_buf())).unwrap();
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
    let scratch_case = scratch("ro_input");
    let err = reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf()))
        .unwrap_err();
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
    let scratch_case = scratch("ro_refuse");
    let res =
        reduce(&req, req_id, d(9), 1, &shards2, &Options::new(scratch_case.to_path_buf())).unwrap();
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
    let scratch_case = scratch("distinct_sides");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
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
    let scratch_case = scratch("carried_copy");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res.edits.state, SetState::Accepted);
    assert_eq!(res.edits.edits.len(), 2);
    assert_eq!(res.edits.insertions.edits.len(), 1);
    assert!(res.edits.refusals.is_empty());
    assert!(res.edits.insertions.refusals.is_empty());
}

fn keep_insert_claim(at: u64, side: Side, rank: u32) -> InsertClaim {
    InsertClaim {
        file: 0,
        at,
        side,
        rank,
        stance: InsertStance::Keep,
        token: None,
        pieces: vec![],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

fn unresolved_insert_claim(at: u64, side: Side, rank: u32) -> InsertClaim {
    InsertClaim {
        file: 0,
        at,
        side,
        rank,
        stance: InsertStance::Unresolved,
        token: None,
        pieces: vec![],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

fn stance_claim(lo: u64, hi: u64, stance: Stance) -> Claim {
    Claim {
        file: 0,
        lo,
        hi,
        stance,
        pieces: vec![],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

/// WP-174 FR1 (S2 X1): `Keep` and `Unresolved` claims at an insertion site.
#[test]
fn insert_keep_and_unresolved_at_site() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];

    // 1. `Insert` + `Keep` at the same insertion site -> `Cause::Contested`.
    let c_ins = insert_claim(10, Side::Before, 0, (10, 14), b"// ins");
    let c_keep = keep_insert_claim(10, Side::Before, 0);
    let shards = VecShards(vec![
        make_shard(d(1), req_id, f.clone(), vec![], vec![c_ins.clone()], vec![]),
        make_shard(d(2), req_id, f.clone(), vec![], vec![c_keep.clone()], vec![]),
    ]);
    let scratch_case = scratch("x1_contested");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res.edits.state, SetState::Refused);
    assert!(res.edits.insertions.edits.is_empty());
    assert_eq!(res.edits.insertions.refusals.len(), 1);
    let r = &res.edits.insertions.refusals[0];
    assert_eq!(r.cause, Cause::Contested);
    assert_eq!((r.at, r.side, r.rank), (10, Side::Before, 0));
    assert_eq!(r.observers, 1);
    assert_eq!(r.first, vec![d(2)]);

    // 2. `Keep` alone -> `insertions.kept`; `Unresolved` alone -> `insertions.unresolved`;
    //    `Insert` + `Unresolved` -> accepted `InsertEdit`.
    let live_ins = insert_claim(30, Side::Before, 0, (30, 34), b"// live");
    let live_unres = unresolved_insert_claim(30, Side::Before, 0);
    let only_keep = keep_insert_claim(40, Side::After, 1);
    let only_unres = unresolved_insert_claim(50, Side::Before, 2);
    let shards2 = VecShards(vec![
        make_shard(d(1), req_id, f.clone(), vec![], vec![live_ins, only_keep, only_unres], vec![]),
        make_shard(d(2), req_id, f, vec![], vec![live_unres], vec![]),
    ]);
    let scratch_case = scratch("x1_kept_unres");
    let res2 =
        reduce(&req, req_id, d(9), 1, &shards2, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res2.edits.state, SetState::Accepted);
    assert_eq!(res2.edits.insertions.edits.len(), 1);
    assert_eq!(res2.edits.insertions.edits[0].at, 30);
    assert_eq!(
        res2.edits.insertions.kept,
        vec![InsertSite { file: 0, at: 40, side: Side::After, rank: 1 }]
    );
    assert_eq!(
        res2.edits.insertions.unresolved,
        vec![InsertSite { file: 0, at: 50, side: Side::Before, rank: 2 }]
    );
}

/// WP-174 FR1 (S2 X5): an `after` insertion at `m.hi` (exact upper boundary of
/// a replace edit `m`) is NOT contested.
#[test]
fn insert_after_at_replace_hi_accepted() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let rep = replace_claim(10, 20, vec![Piece::Literal(b"acme::Mine".to_vec())]);
    let ins_after = insert_claim(20, Side::After, 0, (15, 20), b"} namespace acme {");
    let shards = VecShards(vec![make_shard(d(1), req_id, f, vec![rep], vec![ins_after], vec![])]);
    let scratch_case = scratch("x5_after_hi");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res.edits.state, SetState::Accepted);
    assert_eq!(res.edits.edits.len(), 1);
    assert_eq!(res.edits.insertions.edits.len(), 1);
    assert_eq!(res.edits.insertions.edits[0].at, 20);
    assert_eq!(res.edits.insertions.edits[0].side, Side::After);
    assert!(res.edits.refusals.is_empty());
    assert!(res.edits.insertions.refusals.is_empty());
}

/// WP-174 FR1 (S2 X2): an insertion strictly inside a `Keep` or `Unresolved`
/// range is rejected with `Cause::Contested`; at the boundary (`lo` or `hi`) it
/// is accepted.
#[test]
fn insert_inside_keep_or_unresolved_contested() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];

    // 1. Strictly inside a `Keep` range [10, 30) at 20 -> Contested.
    let keep = stance_claim(10, 30, Stance::Keep);
    let ins_mid = insert_claim(20, Side::Before, 0, (20, 24), b"// mid");
    let shards = VecShards(vec![make_shard(
        d(1),
        req_id,
        f.clone(),
        vec![keep.clone()],
        vec![ins_mid.clone()],
        vec![],
    )]);
    let scratch_case = scratch("x2_keep");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res.edits.state, SetState::Refused);
    assert!(res.edits.insertions.edits.is_empty());
    assert_eq!(res.edits.insertions.refusals.len(), 1);
    assert_eq!(res.edits.insertions.refusals[0].cause, Cause::Contested);
    assert_eq!(res.edits.insertions.refusals[0].other, Some(Place { file: 0, lo: 10, hi: 30 }));

    // 2. Strictly inside an `Unresolved` range [10, 30) at 20 -> Contested.
    let unres = stance_claim(10, 30, Stance::Unresolved);
    let shards2 =
        VecShards(vec![make_shard(d(1), req_id, f.clone(), vec![unres], vec![ins_mid], vec![])]);
    let scratch_case = scratch("x2_unres");
    let res2 =
        reduce(&req, req_id, d(9), 1, &shards2, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res2.edits.state, SetState::Refused);
    assert!(res2.edits.insertions.edits.is_empty());
    assert_eq!(res2.edits.insertions.refusals.len(), 1);
    assert_eq!(res2.edits.insertions.refusals[0].cause, Cause::Contested);
    assert_eq!(res2.edits.insertions.refusals[0].other, Some(Place { file: 0, lo: 10, hi: 30 }));

    // 3. Contrast: at the exact boundaries (`at == 10` Before, `at == 30` After) -> Accepted.
    let ins_lo = insert_claim(10, Side::Before, 0, (10, 14), b"// at_lo");
    let ins_hi = insert_claim(30, Side::After, 0, (26, 30), b"// at_hi");
    let shards3 =
        VecShards(vec![make_shard(d(1), req_id, f, vec![keep], vec![ins_lo, ins_hi], vec![])]);
    let scratch_case = scratch("x2_boundary");
    let res3 =
        reduce(&req, req_id, d(9), 1, &shards3, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res3.edits.state, SetState::Accepted);
    assert_eq!(res3.edits.insertions.edits.len(), 2);
    assert!(res3.edits.insertions.refusals.is_empty());
}

/// WP-174 FR1 (S2): order independence across claim order, `fan_in`, and threads.
#[test]
fn insert_order_independence() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let i1 = insert_claim(10, Side::Before, 0, (10, 14), b"// first");
    let i2 = insert_claim(20, Side::After, 1, (16, 20), b"// second");
    let k1 = keep_insert_claim(30, Side::Before, 0);
    let u1 = unresolved_insert_claim(40, Side::After, 0);
    let r1 = replace_claim(50, 54, vec![Piece::Literal(b"acme::X".to_vec())]);

    let make_all = |reverse_claims: bool| {
        let mut s = Vec::new();
        for idx in 1u8..=6 {
            let mut ins = vec![i1.clone(), i2.clone(), k1.clone(), u1.clone()];
            if reverse_claims {
                ins.reverse();
            }
            let grp = vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]];
            // Only attach group using post-normalise index when not reversed; normalise maps indices.
            let g = if reverse_claims {
                vec![vec![GroupMember::Replace(0), GroupMember::Insert(3)]]
            } else {
                grp
            };
            s.push(make_shard(d(idx), req_id, f.clone(), vec![r1.clone()], ins, g));
        }
        VecShards(s)
    };

    let scratch_case = scratch("ord_1");
    let mut opt1 = Options::new(scratch_case.to_path_buf());
    opt1.fan_in = 2;
    opt1.threads = 1;
    let res1 = reduce(&req, req_id, d(9), 1, &make_all(false), &opt1).unwrap();

    let scratch_case = scratch("ord_2");
    let mut opt2 = Options::new(scratch_case.to_path_buf());
    opt2.fan_in = 3;
    opt2.threads = 2;
    let res2 = reduce(&req, req_id, d(9), 1, &make_all(true), &opt2).unwrap();

    assert_eq!(res1.edits.state, SetState::Accepted);
    assert_eq!(res1.edits.to_bytes(), res2.edits.to_bytes());
}

/// WP-174 FR1 (S2): mixed groups (replace + insert) — accepted, replace fails
/// taking down insert (`WithGroup` + `other`), and insert fails taking down
/// replace and sibling insert (`WithGroup` + `other_insert`).
#[test]
fn insert_mixed_groups() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let rep_ok = replace_claim(10, 14, vec![Piece::Literal(b"acme::Ok".to_vec())]);
    let ins_ok = insert_claim(20, Side::Before, 0, (20, 24), b"// ok");
    let ins_sib = insert_claim(30, Side::After, 0, (26, 30), b"// sib");

    // 1. Accepted mixed group stays in `insertions.groups` (and not `set.groups`).
    let shards_ok = VecShards(vec![make_shard(
        d(1),
        req_id,
        f.clone(),
        vec![rep_ok.clone()],
        vec![ins_ok.clone()],
        vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]],
    )]);
    let scratch_case = scratch("mg_ok");
    let out_ok =
        reduce(&req, req_id, d(9), 1, &shards_ok, &Options::new(scratch_case.to_path_buf()))
            .unwrap();
    assert_eq!(out_ok.edits.state, SetState::Accepted);
    assert!(out_ok.edits.groups.is_empty());
    assert_eq!(
        out_ok.edits.insertions.groups,
        vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]]
    );

    // 2. Replace member diverges -> insertion member is taken down with `WithGroup` + `other`.
    let rep_div = replace_claim(10, 14, vec![Piece::Literal(b"acme::Other".to_vec())]);
    let shards_rep_fail = VecShards(vec![
        make_shard(
            d(1),
            req_id,
            f.clone(),
            vec![rep_ok.clone()],
            vec![ins_ok.clone()],
            vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]],
        ),
        make_shard(d(2), req_id, f.clone(), vec![rep_div], vec![ins_ok.clone()], vec![]),
    ]);
    let scratch_case = scratch("mg_rep_fail");
    let out_rep_fail =
        reduce(&req, req_id, d(9), 1, &shards_rep_fail, &Options::new(scratch_case.to_path_buf()))
            .unwrap();
    assert_eq!(out_rep_fail.edits.state, SetState::Refused);
    assert!(out_rep_fail.edits.edits.is_empty());
    assert!(out_rep_fail.edits.insertions.edits.is_empty());
    assert_eq!(out_rep_fail.edits.insertions.refusals.len(), 1);
    let ir = &out_rep_fail.edits.insertions.refusals[0];
    assert_eq!(ir.cause, Cause::WithGroup);
    assert_eq!(ir.other, Some(Place { file: 0, lo: 10, hi: 14 }));
    assert_eq!(ir.other_insert, None);

    // 3. Insertion member diverges -> replace member AND sibling insertion taken down (`WithGroup`).
    let ins_div = insert_claim(20, Side::Before, 0, (20, 24), b"// other");
    let shards_ins_fail = VecShards(vec![
        make_shard(
            d(1),
            req_id,
            f.clone(),
            vec![rep_ok.clone()],
            vec![ins_ok.clone(), ins_sib.clone()],
            vec![vec![GroupMember::Replace(0), GroupMember::Insert(0), GroupMember::Insert(1)]],
        ),
        make_shard(d(2), req_id, f, vec![rep_ok], vec![ins_div, ins_sib], vec![]),
    ]);
    let scratch_case = scratch("mg_ins_fail");
    let out_ins_fail =
        reduce(&req, req_id, d(9), 1, &shards_ins_fail, &Options::new(scratch_case.to_path_buf()))
            .unwrap();
    assert_eq!(out_ins_fail.edits.state, SetState::Refused);
    assert!(out_ins_fail.edits.edits.is_empty());
    assert!(out_ins_fail.edits.insertions.edits.is_empty());
    assert_eq!(out_ins_fail.edits.refusals.len(), 1);
    assert_eq!(out_ins_fail.edits.refusals[0].cause, Cause::WithGroup);
    assert_eq!(out_ins_fail.edits.insertions.refusals.len(), 2);
    let wg = out_ins_fail
        .edits
        .insertions
        .refusals
        .iter()
        .find(|r| r.cause == Cause::WithGroup)
        .expect("sibling WithGroup refusal");
    assert_eq!(wg.other, None);
    assert_eq!(wg.other_insert, Some(InsertSite { file: 0, at: 20, side: Side::Before, rank: 0 }));
}

/// WP-174 FR1 (S2): cyclic sets involving insertions (self-cycle, replace<->insert
/// cycle, and insert<->insert cycle) are rejected with `Cause::Cyclic`.
#[test]
fn insert_cyclic_sets() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];

    // 1. Self-cycle: insertion at 10 bound to [10, 14) copies [10, 14).
    let self_ins = InsertClaim {
        pieces: vec![Piece::Copy(Place { file: 0, lo: 10, hi: 14 })],
        ..insert_claim(10, Side::Before, 0, (10, 14), b"x")
    };
    let shards1 =
        VecShards(vec![make_shard(d(1), req_id, f.clone(), vec![], vec![self_ins], vec![])]);
    let scratch_case = scratch("cyc_self");
    let res1 =
        reduce(&req, req_id, d(9), 1, &shards1, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res1.edits.state, SetState::Refused);
    assert_eq!(res1.edits.insertions.refusals.len(), 1);
    assert_eq!(res1.edits.insertions.refusals[0].cause, Cause::Cyclic);

    // 2. Mutual cycle: replace [40, 44) copies [10, 14) (ins's token); ins copies [35, 50) (contains replace).
    let rep = replace_claim(40, 44, vec![Piece::Copy(Place { file: 0, lo: 10, hi: 14 })]);
    let ins_mut = InsertClaim {
        pieces: vec![Piece::Copy(Place { file: 0, lo: 35, hi: 50 })],
        ..insert_claim(10, Side::Before, 0, (10, 14), b"x")
    };
    let shards2 =
        VecShards(vec![make_shard(d(1), req_id, f.clone(), vec![rep], vec![ins_mut], vec![])]);
    let scratch_case = scratch("cyc_rep_ins");
    let res2 =
        reduce(&req, req_id, d(9), 1, &shards2, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res2.edits.state, SetState::Refused);
    assert_eq!(res2.edits.refusals.len(), 1);
    assert_eq!(res2.edits.refusals[0].cause, Cause::Cyclic);
    assert_eq!(res2.edits.insertions.refusals.len(), 1);
    assert_eq!(res2.edits.insertions.refusals[0].cause, Cause::Cyclic);

    // 3. Mutual insert<->insert cycle: ins A copies B's token, ins B copies A's token.
    let ins_a = InsertClaim {
        pieces: vec![Piece::Copy(Place { file: 0, lo: 30, hi: 34 })],
        ..insert_claim(10, Side::Before, 0, (10, 14), b"x")
    };
    let ins_b = InsertClaim {
        pieces: vec![Piece::Copy(Place { file: 0, lo: 10, hi: 14 })],
        ..insert_claim(30, Side::Before, 0, (30, 34), b"y")
    };
    let shards3 = VecShards(vec![make_shard(d(1), req_id, f, vec![], vec![ins_a, ins_b], vec![])]);
    let scratch_case = scratch("cyc_ins_ins");
    let res3 =
        reduce(&req, req_id, d(9), 1, &shards3, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res3.edits.state, SetState::Refused);
    assert_eq!(res3.edits.insertions.refusals.len(), 2);
    assert!(res3.edits.insertions.refusals.iter().all(|r| r.cause == Cause::Cyclic));
}

/// WP-174 FR1: `reduce.sites*` counters include insertion sites.
#[test]
fn insert_sites_counted_in_reduce_counters() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let live_ins = insert_claim(10, Side::Before, 0, (10, 14), b"// live");
    let kept_ins = keep_insert_claim(20, Side::Before, 0);
    let unres_ins = unresolved_insert_claim(30, Side::After, 0);
    let ref_ins = InsertClaim {
        file: 0,
        at: 40,
        side: Side::Before,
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
    let shards = VecShards(vec![make_shard(
        d(1),
        req_id,
        f,
        vec![],
        vec![live_ins, kept_ins, unres_ins, ref_ins],
        vec![],
    )]);
    let scratch_case = scratch("sites_cnt");
    let res =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(res.edits.state, SetState::Accepted);
    let cnt = |name: &str| res.edits.counters.iter().find(|c| c.name == name).map(|c| c.value);
    assert_eq!(cnt("reduce.sites"), Some(4));
    assert_eq!(cnt("reduce.sites.live"), Some(1));
    assert_eq!(cnt("reduce.sites.kept"), Some(1));
    assert_eq!(cnt("reduce.sites.unresolved"), Some(1));
    assert_eq!(cnt("reduce.sites.rejected"), Some(1));
}

/// WP-174 FR2 (MF1): `slip_reduce::declared` (and `slip_reduce::reduce` via it)
/// fails closed whenever an edit set combines any insertion with any
/// `Piece::Dependent` (whether in a replace edit on the fast or copy path, or
/// inside an insertion), and succeeds when no dependent piece is present.
#[test]
#[allow(clippy::too_many_lines)]
fn declared_refuses_dependent_piece_with_insertions() {
    use slip_model::editset::{Edit, EditSet, InsertEdit, SCHEME, SetInsertions};

    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];

    let make_set = |edits: Vec<Edit>, ins_edits: Vec<InsertEdit>| -> EditSet {
        let set = EditSet {
            scheme: SCHEME,
            plan: d(9),
            round: 1,
            transform: req_id,
            basis: d(1),
            state: SetState::Accepted,
            files: f.clone(),
            subjects: vec![],
            rules: vec![],
            edits,
            groups: vec![],
            changed: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
            reports: vec![],
            failures: vec![],
            unparsed: vec![],
            counters: vec![],
            instances: vec![],
            unresolved_reasons: vec![],
            insertions: SetInsertions {
                edits: ins_edits,
                groups: vec![],
                kept: vec![],
                unresolved: vec![],
                refusals: vec![],
            },
            pins: Vec::new(),
            residue: Vec::new(),
            flat: None,
        };
        set.validate().unwrap();
        set
    };
    let mk_edit = |lo: u64, hi: u64, pieces: Vec<Piece>| Edit {
        file: 0,
        lo,
        hi,
        pieces,
        subjects: vec![],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![d(1)],
    };
    let mk_ins = |at: u64, tok: (u64, u64), pieces: Vec<Piece>| InsertEdit {
        file: 0,
        at,
        side: Side::Before,
        rank: 0,
        token: TokenRange { lo: tok.0, hi: tok.1 },
        pieces,
        subjects: vec![d(0x10)],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![d(1)],
    };

    // 1. Dependent piece in a replace edit + an insertion (fast path): both
    //    `declared` directly and `reduce` end-to-end fail closed.
    let set1 = make_set(
        vec![mk_edit(
            20,
            23,
            vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }],
        )],
        vec![mk_ins(0, (0, 3), vec![Piece::Literal(b"using n::y;".to_vec())])],
    );
    let err1 = slip_reduce::declared(&set1, &req.ownership).unwrap_err();
    assert!(
        err1.contains("insertions") && err1.contains("dependent"),
        "expected named refusal for dependent+insertion, got: {err1}"
    );
    let dep_rep = Claim {
        file: 0,
        lo: 20,
        hi: 23,
        stance: Stance::Replace,
        pieces: vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let ins_lit = insert_claim(0, Side::Before, 0, (0, 3), b"using n::y;");
    let shards1 = VecShards(vec![make_shard(
        d(1),
        req_id,
        f.clone(),
        vec![dep_rep],
        vec![ins_lit.clone()],
        vec![],
    )]);
    let scratch_case = scratch("mf1_dep_edit");
    let red_err =
        reduce(&req, req_id, d(9), 1, &shards1, &Options::new(scratch_case.to_path_buf()))
            .unwrap_err();
    assert!(
        matches!(red_err, ReduceError::DependentWithInsertions),
        "expected reduce to fail closed by name (N-4), got: {red_err:?}"
    );
    assert!(
        red_err.to_string().contains("insertions") && red_err.to_string().contains("dependent"),
        "expected reduce to fail closed, got: {red_err}"
    );

    // 2. Dependent piece in a replace edit + copy + insertion (copy path).
    let set2 = make_set(
        vec![
            mk_edit(20, 23, vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }]),
            mk_edit(50, 54, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 5 })]),
        ],
        vec![mk_ins(0, (0, 3), vec![Piece::Literal(b"using n::y;".to_vec())])],
    );
    let err2 = slip_reduce::declared(&set2, &req.ownership).unwrap_err();
    assert!(
        err2.contains("insertions") && err2.contains("dependent"),
        "expected named refusal on copy path, got: {err2}"
    );

    // 3. Dependent piece inside an insertion (no replace edits at all).
    let set3 = make_set(
        vec![],
        vec![mk_ins(
            10,
            (10, 13),
            vec![
                Piece::Literal(b"auto c = ".to_vec()),
                Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() },
                Piece::Literal(b"(x);".to_vec()),
            ],
        )],
    );
    let err3 = slip_reduce::declared(&set3, &req.ownership).unwrap_err();
    assert!(
        err3.contains("insertions") && err3.contains("dependent"),
        "expected named refusal for dependent inside insertion, got: {err3}"
    );

    // 4. Control: insertions with NO dependent piece still succeed with empty tokens.
    let shards4 = VecShards(vec![make_shard(d(1), req_id, f, vec![], vec![ins_lit], vec![])]);
    let scratch_case = scratch("mf1_no_dep");
    let res4 =
        reduce(&req, req_id, d(9), 1, &shards4, &Options::new(scratch_case.to_path_buf())).unwrap();
    let decl4 = slip_reduce::declared(&res4.edits, &req.ownership).unwrap().unwrap();
    assert!(decl4.tokens().is_empty());
}

/// Adversarial sweep (Axis 1 + Axis 5, MF1): cross-file dependent piece +
/// insertion, shard fold order `[A, B]` vs `[B, A]`, insertion before vs after
/// dependent edit in file order, and negative controls (refused set -> `None`,
/// dependent + only `Keep`/`Unresolved` insertion sites -> succeeds with token).
#[test]
#[allow(clippy::too_many_lines)]
fn adv_declared_dependent_with_insertions_cross_file_and_both_orders() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let fa = file_ref(b"/src/a.h", 100);
    let fb = file_ref(b"/src/b.h", 100);

    let dep_claim = |file: u64, lo: u64, hi: u64| Claim {
        file,
        lo,
        hi,
        stance: Stance::Replace,
        pieces: vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let ins_in = |file: u64, at: u64, tok: (u64, u64)| InsertClaim {
        file,
        ..insert_claim(at, Side::Before, 0, tok, b"using n::y;")
    };

    // 1. Cross-file across two shards: shard A has dependent in file A, shard B
    //    has insertion in file B — fold in BOTH `[A, B]` and `[B, A]` orders.
    let shard_a =
        make_shard(d(1), req_id, vec![fa.clone()], vec![dep_claim(0, 10, 13)], vec![], vec![]);
    let shard_b =
        make_shard(d(2), req_id, vec![fb.clone()], vec![], vec![ins_in(0, 20, (20, 23))], vec![]);
    let scratch_case = scratch("adv_xf_ab");
    let err_ab = reduce(
        &req,
        req_id,
        d(9),
        1,
        &VecShards(vec![shard_a.clone(), shard_b.clone()]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap_err()
    .to_string();
    let scratch_case = scratch("adv_xf_ba");
    let err_ba = reduce(
        &req,
        req_id,
        d(9),
        1,
        &VecShards(vec![shard_b, shard_a]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap_err()
    .to_string();
    assert!(err_ab.contains("insertions") && err_ab.contains("dependent"), "{err_ab}");
    assert_eq!(err_ab, err_ba, "fold order [A, B] vs [B, A] must fail identically");

    // 2. Reversed cross-file order: insertion in file A, dependent in file B,
    //    folded in BOTH `[A, B]` and `[B, A]` orders.
    let shard_ins_a =
        make_shard(d(3), req_id, vec![fa.clone()], vec![], vec![ins_in(0, 5, (5, 8))], vec![]);
    let shard_dep_b =
        make_shard(d(4), req_id, vec![fb.clone()], vec![dep_claim(0, 30, 33)], vec![], vec![]);
    let scratch_case = scratch("adv_xf_rev_ab");
    let err_rev_ab = reduce(
        &req,
        req_id,
        d(9),
        1,
        &VecShards(vec![shard_ins_a.clone(), shard_dep_b.clone()]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap_err()
    .to_string();
    let scratch_case = scratch("adv_xf_rev_ba");
    let err_rev_ba = reduce(
        &req,
        req_id,
        d(9),
        1,
        &VecShards(vec![shard_dep_b, shard_ins_a]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap_err()
    .to_string();
    assert!(err_rev_ab.contains("insertions") && err_rev_ab.contains("dependent"), "{err_rev_ab}");
    assert_eq!(err_rev_ab, err_rev_ba);

    // 3. Same file, two shards: insertion AFTER dependent edit (`at = 50 > 13`)
    //    folded in both `[A, B]` and `[B, A]` orders.
    let s_dep =
        make_shard(d(5), req_id, vec![fa.clone()], vec![dep_claim(0, 10, 13)], vec![], vec![]);
    let s_ins_after =
        make_shard(d(6), req_id, vec![fa.clone()], vec![], vec![ins_in(0, 50, (50, 53))], vec![]);
    let scratch_case = scratch("adv_sf_after_ab");
    let err_after_ab = reduce(
        &req,
        req_id,
        d(9),
        1,
        &VecShards(vec![s_dep.clone(), s_ins_after.clone()]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap_err()
    .to_string();
    let scratch_case = scratch("adv_sf_after_ba");
    let err_after_ba = reduce(
        &req,
        req_id,
        d(9),
        1,
        &VecShards(vec![s_ins_after, s_dep]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap_err()
    .to_string();
    assert!(
        err_after_ab.contains("insertions") && err_after_ab.contains("dependent"),
        "{err_after_ab}"
    );
    assert_eq!(err_after_ab, err_after_ba);

    // 4. Negative controls:
    //    4a. Accepted set with a dependent replace and ONLY Keep/Unresolved
    //        insertion sites (no live InsertEdit) succeeds and emits the token.
    let s_keep_only = make_shard(
        d(7),
        req_id,
        vec![fa.clone()],
        vec![dep_claim(0, 10, 13)],
        vec![keep_insert_claim(40, Side::Before, 0), unresolved_insert_claim(60, Side::After, 0)],
        vec![],
    );
    let scratch_case = scratch("adv_dep_keep_only");
    let res_keep = reduce(
        &req,
        req_id,
        d(9),
        1,
        &VecShards(vec![s_keep_only]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap();
    assert_eq!(res_keep.edits.state, SetState::Accepted);
    let decl_keep = slip_reduce::declared(&res_keep.edits, &req.ownership).unwrap().unwrap();
    assert_eq!(decl_keep.tokens().len(), 1);
    assert_eq!((decl_keep.tokens()[0].lo, decl_keep.tokens()[0].hi), (10, 13));

    //    4b. Refused set (indivisible request with divergent insertion alongside
    //        dependent replace) yields `declared == Ok(None)`.
    let (indiv_req, indiv_id) = request(true, &[b"/src"], &[]);
    let s_div1 = make_shard(
        d(8),
        indiv_id,
        vec![fa.clone()],
        vec![dep_claim(0, 10, 13)],
        vec![insert_claim(50, Side::Before, 0, (50, 53), b"// one")],
        vec![],
    );
    let s_div2 = make_shard(
        d(9),
        indiv_id,
        vec![fa],
        vec![dep_claim(0, 10, 13)],
        vec![insert_claim(50, Side::Before, 0, (50, 53), b"// two")],
        vec![],
    );
    let scratch_case = scratch("adv_dep_refused");
    let res_div = reduce(
        &indiv_req,
        indiv_id,
        d(9),
        1,
        &VecShards(vec![s_div1, s_div2]),
        &Options::new(scratch_case.to_path_buf()),
    )
    .unwrap();
    assert_eq!(res_div.edits.state, SetState::Refused);
    assert!(slip_reduce::declared(&res_div.edits, &indiv_req.ownership).unwrap().is_none());
}

/// WP-174 I0, guard G1 (`spec/edits.md` §4.2, §6): under `reduce_guarded`
/// with G1's observers, a set that would be accepted with an insertion
/// edit is refused with one `header_units` refusal of the set (its
/// observers and first those given) and no edit; a set with replacements
/// only, or one refused already, is the set `reduce` makes; with no G1
/// observers the set is `reduce`'s.
#[test]
fn g1_refuses_a_set_with_an_insertion_edit() {
    let (req, req_id) = request(false, &[b"/src"], &[]);
    let f = vec![file_ref(b"/src/a.h", 100)];
    let g1 = HeaderUnits { observers: 9, first: (1..=9).map(d).collect() };
    let run = |name: &str, shards: &VecShards, g: Option<&HeaderUnits>| {
        let scratch_case = scratch(name);
        let o = Options::new(scratch_case.to_path_buf());
        reduce_guarded(&req, req_id, d(9), 1, shards, &o, g).unwrap()
    };
    // An insertion and a replacement: refused, both edits gone.
    let ins = insert_claim(10, Side::Before, 0, (10, 14), b"int x;");
    let rep = replace_claim(50, 53, vec![Piece::Literal(b"abc".to_vec())]);
    let both = VecShards(vec![make_shard(
        d(1),
        req_id,
        f.clone(),
        vec![rep.clone()],
        vec![ins.clone()],
        vec![],
    )]);
    let scratch_case = scratch("g1-plain");
    let plain =
        reduce(&req, req_id, d(9), 1, &both, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(plain.edits.state, SetState::Accepted);
    assert_eq!(run("g1-none", &both, None).edits, plain.edits);
    let g = run("g1-both", &both, Some(&g1));
    assert_eq!(g.edits.state, SetState::Refused);
    assert!(g.edits.edits.is_empty() && g.edits.insertions.edits.is_empty());
    assert!(g.declared.is_none());
    assert_eq!(g.edits.refusals.len(), 1, "{:?}", g.edits.refusals);
    let r = &g.edits.refusals[0];
    assert_eq!(r.cause, Cause::HeaderUnits);
    assert_eq!((r.file, r.subject, r.observers), (None, None, 9));
    assert_eq!(r.first, (1..=8).map(d).collect::<Vec<_>>());
    g.edits.validate().unwrap();
    let cnt = |name: &str| g.edits.counters.iter().find(|c| c.name == name).map(|c| c.value);
    assert_eq!(cnt("reduce.edits"), Some(0));
    // Replacements only: G1 does not apply.
    let reps = VecShards(vec![make_shard(d(1), req_id, f.clone(), vec![rep], vec![], vec![])]);
    let scratch_case = scratch("g1-rp");
    let plain =
        reduce(&req, req_id, d(9), 1, &reps, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(plain.edits.state, SetState::Accepted);
    assert_eq!(run("g1-reps", &reps, Some(&g1)).edits, plain.edits);
    // A set refused already (divergent insertion): no `header_units` beside it.
    let c2 = insert_claim(10, Side::Before, 0, (10, 14), b"int y;");
    let div = VecShards(vec![
        make_shard(d(1), req_id, f.clone(), vec![], vec![ins], vec![]),
        make_shard(d(2), req_id, f, vec![], vec![c2], vec![]),
    ]);
    let scratch_case = scratch("g1-dp");
    let plain =
        reduce(&req, req_id, d(9), 1, &div, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(plain.edits.state, SetState::Refused);
    assert_eq!(run("g1-div", &div, Some(&g1)).edits, plain.edits);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// WP-463, spec/landed/migrate/WP-463.md. Hold the map records fixed
/// independently of which diagnoses a new planner can avoid. Feed real
/// validated shards through the full external reducer and EDTS reader.
#[test]
fn wp463_refusal_ladders_and_disagreement_do_not_refuse_the_set() {
    use slip_reduce::ladder::{Base, Ladders, Proposals};
    struct Input(VecShards, Ladders);
    impl Shards for Input {
        fn len(&self) -> usize {
            self.0.len()
        }
        fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
            self.0.open(index)
        }
        fn observer(&self, index: usize) -> Digest {
            self.0.observer(index)
        }
        fn site_ladders(&self) -> Option<&Ladders> {
            Some(&self.1)
        }
    }
    let (mut req, _) = request(true, &[b"/src"], &[]);
    req.script.as_mut().unwrap().file = b"<migrate>".to_vec();
    let id = formats::content_id(&req.to_bytes()).unwrap();
    let reasons = [
        Reason::ShadowDeclined,
        Reason::LinkageIdentity,
        Reason::SpellRejected,
        Reason::TagDeclares,
        Reason::StayNotHonoured,
        Reason::UsesDisagree,
        Reason::Pasted,
        Reason::FoundSplit,
        Reason::UnnamedView,
    ];
    let mut claims = Vec::new();
    for (i, reason) in reasons.into_iter().enumerate() {
        let lo = i as u64 * 3;
        let mut c = replace_claim(lo, lo + 1, vec![]);
        c.stance = Stance::Refuse;
        c.reason = reason;
        claims.push(c);
    }
    let run = |reverse| {
        let mut rows = vec![];
        // z arrives at both ranks 5 and 0. Keeping the first rank
        // makes the competing a at rank 3 win in only one order.
        for (obs, text) in [(1, b"z"), (2, b"a"), (3, b"z")] {
            let mut input = claims.clone();
            input.push(replace_claim(80, 81, vec![Piece::Literal(text.to_vec())]));
            rows.push(make_shard(
                d(obs),
                id,
                vec![file_ref(b"/src/a.h", 100)],
                input,
                vec![],
                vec![],
            ));
        }
        if reverse {
            rows.reverse();
        }
        let mut p = Proposals::default();
        for (observer, raw) in &rows {
            let rank = if *observer == d(1) {
                5
            } else if *observer == d(2) {
                3
            } else {
                0
            };
            p.add_shard(&Shard::from_bytes(raw).unwrap(), rank).unwrap();
        }
        let ladders = p.reduce(|_, reasons| Base { rank: u32::MAX, start: !reasons.is_empty() });
        let expected =
            slip_reduce::ladder::Rung::replace(vec![slip_reduce::ladder::Piece::Literal(
                b"z".to_vec(),
            )]);
        let choice = ladders.sites.values().find(|l| l.number() != 0).unwrap();
        assert_eq!(choice.chosen(), &expected);
        assert_eq!(choice.rungs()[0], (0, expected));
        // Arrival order can differ, but EDTS binds the ordered plan's
        // shard digests. Both applications read exactly that same plan.
        rows.sort_by_key(|row| row.0);
        let scratch_case = scratch("wp463");
        let result = reduce(
            &req,
            id,
            d(9),
            1,
            &Input(VecShards(rows), ladders.clone()),
            &Options::new(scratch_case.to_path_buf()),
        )
        .unwrap();
        let set = result.edits;
        assert_eq!(set.state, SetState::Accepted);
        assert!(set.refusals.is_empty());
        assert_eq!(set.kept.len(), reasons.len());
        assert_eq!(set.edits.len(), 1);
        assert_eq!(set.edits[0].pieces, [Piece::Literal(b"z".to_vec())]);
        (ladders, set)
    };
    assert_eq!(run(false), run(true));
}
