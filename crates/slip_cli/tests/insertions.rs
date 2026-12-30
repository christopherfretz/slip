//! WP-174: end-to-end and trusted-base tests for insertion claims
//! (`docs/wp/WP-174.md`, Decision 7 & `spec/verify.md` §10).
//!
//! Named tests from `docs/wp/WP-174.md`:
//! - `insert_spelled_obligation_holds` (`insert-spelled-obligation-holds`)
//! - `insert_spelled_obligation_unseen_fails` (`insert-spelled-obligation-unseen-fails`)
//!
//! Plus: carried spelled insertion obligation holds, and `slip check` refuses
//! an insertion across a preprocessing directive.

#![forbid(unsafe_code)]

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeMap;
use std::fs;
use std::io;

use slip_apply::{Files, build};
use slip_digest::records::records;
use slip_digest::spelling::{Obligation as CheckObligation, Spelling, check_spellings};
use slip_digest::{Input, ReadOnly};
use slip_exec::store::{Access, Object, Store};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with_tables};
use slip_model::edits::{
    Claim, Edits, InsertClaim, InsertStance, Piece, Place, Reason, Role, SCHEME as EDITS_SCHEME,
    Side, Stance, Subject, TokenRange, tiers,
};
use slip_model::editset::SetState;
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::result::{RunVerdict, State, TransformResult, Why};
use slip_model::spellings::Spellings;
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::transform_run::TransformRun;
use slip_model::verdict::VerdictKind;
use slip_model::{
    Command as Cmd, Configuration, Digest, End, FileRef, Job, Language, Observer, Origin, Outcome,
    Phase, Plan, Run, RunRecord, Shard, Status,
};
use slip_reduce::{Options, Shards, reduce};
use slip_verify::spelling::{Fold, Outcome as Checked};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const MAIN: &str = "main.cpp";

struct Mem(BTreeMap<Vec<u8>, Vec<u8>>);

impl Files for Mem {
    fn read(&self, path: &[u8]) -> io::Result<Vec<u8>> {
        self.0.get(path).cloned().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn identity(&self, _: &[u8]) -> io::Result<Option<(u64, u64)>> {
        Ok(None)
    }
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

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn scratch(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::from_root(common::work_root, &format!("wp174-cli-{name}")).unwrap()
}

/// Parses `src` with Kiln and finds the pre-image `KeyId` of the unit whose
/// human name matches `needle`.
fn key_of(src: &str, needle: &str) -> Digest {
    let files = [(MAIN, src)];
    let snippet = Snippet { files: &files, main: MAIN, include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p: &Parsed<'_>| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let input = Input {
            ast: p.ast,
            sm: p.sm,
            subject_path: &|f| paths.get(f.index()).cloned().unwrap_or_default(),
            inclusions: Some(p.inclusions()),
        };
        let rules = RuleTable::new(vec![]).unwrap();
        let recs = records(&input, &rules, ReadOnly::NO_FILE, &[], &[], &[]).unwrap();
        recs.iter()
            .find(|r| r.name == needle)
            .unwrap_or_else(|| panic!("unit `{needle}` not found in {recs:?}"))
            .id
    })
    .expect("snippet parses")
}

/// Runs `slip_digest::spelling::check_spellings` on a Kiln parse of `post`.
fn check_post_spellings(
    post: &str,
    rules: &RuleTable,
    obligations: &[CheckObligation],
) -> Vec<Spelling> {
    let files = [(MAIN, post)];
    let snippet = Snippet { files: &files, main: MAIN, include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p: &Parsed<'_>| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let input = Input {
            ast: p.ast,
            sm: p.sm,
            subject_path: &|f| paths.get(f.index()).cloned().unwrap_or_default(),
            inclusions: Some(p.inclusions()),
        };
        check_spellings(p.unit(), &input, rules, ReadOnly::NO_FILE, &[], &[], &[], obligations)
    })
    .expect("post-image parses")
}

fn script_request(owned: &[u8]) -> (Transform, Digest) {
    let t = Transform {
        kind: TransformKind::Script,
        ownership: Ownership { owned: vec![owned.to_vec()], readonly: vec![], rebuilt: vec![] },
        indivisible: true,
        rename: None,
        batch: Vec::new(),
        script: Some(Script {
            id: d(0x44),
            file: b"/t/ins.cc".to_vec(),
            options: vec![],
            steps: 1000,
            bytes: 1000,
            depth: 64,
        }),
    };
    let id = content_id(&t.to_bytes()).unwrap();
    (t, id)
}

fn seed_subject() -> Subject {
    Subject {
        id: d(0x10),
        rule: None,
        role: Role::Seed,
        of: vec![],
        flags: 0,
        display: "n::s".into(),
    }
}

fn map_shard(
    obs: Digest,
    req_id: Digest,
    file: FileRef,
    claims: Vec<Claim>,
    insertions: Vec<InsertClaim>,
) -> Shard {
    let subjects = if insertions.iter().any(|c| !c.subjects.is_empty()) {
        vec![seed_subject()]
    } else {
        vec![]
    };
    let mut edits = Edits {
        scheme: EDITS_SCHEME,
        transform: req_id,
        failure: None,
        files: vec![file.clone()],
        subjects,
        links: vec![],
        claims,
        groups: vec![],
        reports: vec![],
        changed: vec![],
        renamed: vec![],
        instances: vec![],
        insertions,
        insert_groups: vec![],
        free_in: None,
    };
    edits.normalise();
    let shard = Shard {
        observer: obs,
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(vec![file]),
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
    shard
}

/// WP-174 named test: `insert-spelled-obligation-holds` (Decision 7 trusted base).
#[test]
#[allow(clippy::too_many_lines)]
fn insert_spelled_obligation_holds() {
    let pre = "namespace n {\n  int f(int);\n  int g(int);\n  int keep() { return 0; }\n}\n";
    let f_key = key_of(pre, "n::f(int)");
    let g_key = key_of(pre, "n::g(int)");
    assert_ne!(f_key, g_key);

    let path = b"/src/main.cpp".to_vec();
    let fref = FileRef {
        path: path.clone(),
        size: pre.len() as u64,
        content: content_digest(pre.as_bytes()),
    };
    let keep_lo = pre.find("int keep").unwrap() as u64;
    let (req, req_id) = script_request(b"/src");

    // 1. Right spelling: inserted `Piece::Spelled { key: f_key, text: "n::f" }` holds.
    let ins = InsertClaim {
        file: 0,
        at: keep_lo,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: keep_lo, hi: keep_lo + 3 }),
        pieces: vec![
            Piece::Literal(b"int call_f() { return ".to_vec()),
            Piece::Spelled { key: f_key, text: b"n::f".to_vec() },
            Piece::Literal(b"(1); }".to_vec()),
        ],
        subjects: vec![d(0x10)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let shard = map_shard(d(1), req_id, fref.clone(), vec![], vec![ins]);
    let shards = VecShards(vec![(d(1), shard.to_bytes())]);
    let scratch_case = scratch("spelled_holds");
    let reduced =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);

    let set_id = content_id(&reduced.edits.to_bytes()).unwrap();
    let mem = Mem(BTreeMap::from([(path.clone(), pre.as_bytes().to_vec())]));
    let built = build(&reduced.edits, set_id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();

    assert_eq!(built.overlay.spellings.len(), 1, "{:?}", built.overlay.spellings);
    let ob = built.overlay.spellings[0];
    assert_eq!(ob.file, 0);
    assert_eq!(ob.key, f_key);
    assert_eq!(&post[ob.lo as usize..ob.hi as usize], "n::f");

    let rules = RuleTable::new(vec![]).unwrap();
    let checked = check_post_spellings(
        &post,
        &rules,
        &[CheckObligation {
            file: MAIN.as_bytes().to_vec(),
            lo: u32::try_from(ob.lo).unwrap(),
            hi: u32::try_from(ob.hi).unwrap(),
            key: ob.key,
        }],
    );
    assert_eq!(checked, [Spelling::Holds]);

    // Fold in slip_verify::spelling::Fold -> Passed.
    let ov_file = &built.overlay.files[0];
    let inputs = [FileRef {
        path: ov_file.path.clone(),
        size: ov_file.post.size,
        content: ov_file.post.content,
    }];
    let section = Spellings {
        seen: 1,
        held: vec![slip_model::spellings::Span { first: 0, count: 1 }],
        failed: vec![],
        incomplete: vec![],
    };
    let mut fold = Fold::new(&built.overlay);
    fold.add(0, &inputs, &section).unwrap();
    assert_eq!(fold.finish(), [Checked::Passed { not_seen: 0 }]);

    // 2. Wrong spelling: inserted `Piece::Spelled { key: f_key, text: "n::g" }` fails as DenotesOther.
    let bad_ins = InsertClaim {
        file: 0,
        at: keep_lo,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: keep_lo, hi: keep_lo + 3 }),
        pieces: vec![
            Piece::Literal(b"int call_bad() { return ".to_vec()),
            Piece::Spelled { key: f_key, text: b"n::g".to_vec() },
            Piece::Literal(b"(1); }".to_vec()),
        ],
        subjects: vec![d(0x10)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let bad_shard = map_shard(d(1), req_id, fref, vec![], vec![bad_ins]);
    let bad_shards = VecShards(vec![(d(1), bad_shard.to_bytes())]);
    let scratch_case = scratch("spelled_bad");
    let bad_reduced =
        reduce(&req, req_id, d(9), 1, &bad_shards, &Options::new(scratch_case.to_path_buf()))
            .unwrap();
    let bad_set_id = content_id(&bad_reduced.edits.to_bytes()).unwrap();
    let bad_built = build(&bad_reduced.edits, bad_set_id, &mem).unwrap();
    let bad_post = String::from_utf8(bad_built.blobs[0].1.clone()).unwrap();
    let bad_ob = bad_built.overlay.spellings[0];
    assert_eq!(&bad_post[bad_ob.lo as usize..bad_ob.hi as usize], "n::g");
    let bad_checked = check_post_spellings(
        &bad_post,
        &rules,
        &[CheckObligation {
            file: MAIN.as_bytes().to_vec(),
            lo: u32::try_from(bad_ob.lo).unwrap(),
            hi: u32::try_from(bad_ob.hi).unwrap(),
            key: bad_ob.key,
        }],
    );
    let [Spelling::Fails { found: Some(found), found_name }] = bad_checked.as_slice() else {
        panic!("expected Fails with g_key, got {bad_checked:?}");
    };
    assert_eq!(*found, g_key);
    assert!(found_name.contains('g'), "{found_name}");
}

/// WP-174 named test: `insert-spelled-obligation-unseen-fails` (Decision 7 trusted base).
///
/// Runs the real `slip parse` -> `slip reduce` -> `slip check` verify worker
/// end-to-end (no hand-built `Spellings` section): inserting a `Piece::Spelled`
/// inside a `#if 0` group produces an obligation in `Overlay.spellings` that the
/// real verify worker reports as unseen, failing the run with `State::NotVerified`
/// and `Why::Unseen`.
#[test]
#[allow(clippy::too_many_lines)]
fn insert_spelled_obligation_unseen_fails() {
    let root = scratch("spelled_unseen_worker");
    let src = root.join("src");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    let pre = "namespace n {\n  int f(int);\n}\n#if 0\n  int dead();\n#endif\n";
    let main_path = src.join("main.cpp");
    fs::write(&main_path, pre).unwrap();
    let real_src = fs::canonicalize(&src).unwrap();
    let cdb_path = root.join("cdb.json");
    fs::write(
        &cdb_path,
        format!(
            "[{{\"directory\": \"{}\", \"file\": \"main.cpp\", \"command\": \"clang++ -std=c++20 -c main.cpp\"}}]\n",
            real_src.display()
        ),
    )
    .unwrap();

    // 1. Real `slip parse` to produce the plan and round-0 map shard with real digests & names.
    let out_parse = proc::program(SLIP)
        .args([
            "parse",
            "--db",
            cdb_path.to_str().unwrap(),
            "--store",
            store_dir.to_str().unwrap(),
            "-j",
            "1",
        ])
        .output()
        .unwrap();
    assert!(
        out_parse.status.success(),
        "slip parse failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out_parse.stdout),
        String::from_utf8_lossy(&out_parse.stderr)
    );
    let parse_stdout = String::from_utf8_lossy(&out_parse.stdout);
    let plan_hex =
        parse_stdout.lines().find_map(|l| l.strip_prefix("plan ")).expect("plan line").trim();
    let plan_id = Digest::from_hex(plan_hex).expect("valid plan digest");

    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().expect("plan bytes")).unwrap();
    assert_eq!(plan.observers.len(), 1);
    let obs_id = plan.observers[0].id;
    let real_file = plan.observers[0].main.clone();
    let real_src_bytes = real_src.as_os_str().as_encoded_bytes().to_vec();

    let base_shard_bytes =
        store.read_shard(&plan_id, Phase::Map, 0, &obs_id).unwrap().expect("round 0 map shard");
    let base_shard = Shard::from_bytes(&base_shard_bytes).unwrap();
    let f_key = key_of(pre, "n::f(int)");

    // 2. Attach an insertion with `Piece::Spelled { key: f_key, text: "n::f" }` inside `#if 0`
    //    and publish as round 1's map shard alongside real pre-image digests & names.
    let (req, req_id) = script_request(&real_src_bytes);
    let dead_lo = pre.find("int dead").unwrap() as u64;
    let ins = InsertClaim {
        file: 0,
        at: dead_lo,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: dead_lo, hi: dead_lo + 3 }),
        pieces: vec![
            Piece::Literal(b"int hidden() { return ".to_vec()),
            Piece::Spelled { key: f_key, text: b"n::f".to_vec() },
            Piece::Literal(b"(1); }".to_vec()),
        ],
        subjects: vec![d(0x10)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let mut edits = Edits {
        scheme: EDITS_SCHEME,
        transform: req_id,
        failure: None,
        files: vec![real_file],
        subjects: vec![seed_subject()],
        links: vec![],
        claims: vec![],
        groups: vec![],
        reports: vec![],
        changed: vec![],
        renamed: vec![],
        instances: vec![],
        insertions: vec![ins],
        insert_groups: vec![],
        free_in: None,
    };
    edits.normalise();
    let mut map_round1 = base_shard;
    map_round1.round = 1;
    map_round1.edits = Some(edits);
    map_round1.validate().unwrap();

    let published_req = store.publish_object(Object::Transform, &req.to_bytes()).unwrap();
    assert_eq!(published_req, req_id);
    store.publish_shard(&plan_id, Phase::Map, 1, &obs_id, &map_round1.to_bytes()).unwrap();
    let started = 1_001u64;
    let run_rec = RunRecord {
        run: Run {
            tool_slip: "slip test".into(),
            tool_kiln: slip_kiln::kiln_version().into(),
            plan: plan_id,
            phase: Phase::Map,
            round: 1,
            started_unix_ns: started,
            wall_ns: 1,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 0,
        },
        jobs: vec![Job {
            observer: obs_id,
            attempt: 1,
            end: End::Completed,
            shard: None,
            queued_ns: 0,
            wall_ns: 1,
            cpu_ns: 1,
            peak_rss: 0,
            estimate: 0,
            verify: None,
        }],
    };
    store.publish_run(&plan_id, Phase::Map, 1, started, &run_rec.to_bytes()).unwrap();
    let runt = TransformRun {
        tool_slip: "slip test".into(),
        tool_kiln: slip_kiln::kiln_version().into(),
        plan: plan_id,
        round: 1,
        transform: req_id,
        edits: None,
        declared: None,
        overlay: None,
        result: None,
        started_unix_ns: started,
        wall_ns: 1,
        steps: vec![],
    };
    store.publish_transform_run(&plan_id, 1, started, &runt.to_bytes()).unwrap();
    drop(store);

    // 3. Real `slip reduce`.
    let out_reduce = proc::program(SLIP)
        .args([
            "reduce",
            "--store",
            store_dir.to_str().unwrap(),
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
        ])
        .output()
        .unwrap();
    assert!(
        out_reduce.status.success(),
        "slip reduce failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out_reduce.stdout),
        String::from_utf8_lossy(&out_reduce.stderr)
    );
    let red_stdout = String::from_utf8_lossy(&out_reduce.stdout);
    let set_id_str =
        red_stdout.lines().find_map(|l| l.strip_prefix("edits ")).expect("edits line").trim();

    // 4. Real `slip check` (builds overlay and runs the real verify worker through Kiln).
    let out_check = proc::program(SLIP)
        .args([
            "check",
            "--store",
            store_dir.to_str().unwrap(),
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
            "--edits",
            set_id_str,
            "-j",
            "1",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out_check.status.code(),
        Some(1),
        "expected exit status 1 (not_verified) from real verify worker, got {:?}\nstdout={}\nstderr={}",
        out_check.status.code(),
        String::from_utf8_lossy(&out_check.stdout),
        String::from_utf8_lossy(&out_check.stderr),
    );
    let check_stdout = String::from_utf8_lossy(&out_check.stdout);
    let result_hex = check_stdout
        .lines()
        .find_map(|l| l.strip_prefix("result "))
        .expect("result line")
        .split(':')
        .next()
        .unwrap()
        .trim();
    let result_id = Digest::from_hex(result_hex).expect("valid result digest");

    // 5. Inspect the real verify worker's shard and concluded TransformResult.
    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let verify_bytes =
        store.read_shard(&plan_id, Phase::Verify, 1, &obs_id).unwrap().expect("real verify shard");
    let verify_shard = Shard::from_bytes(&verify_bytes).unwrap();
    assert_eq!(verify_shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    assert_eq!(
        verify_shard.spellings,
        Some(Spellings { seen: 1, held: vec![], failed: vec![], incomplete: vec![] }),
        "real verify worker must report 1 seen obligation with 0 held and 0 failed (unseen)"
    );

    let result_bytes =
        store.read_object(Object::Result, &result_id).unwrap().expect("result bytes");
    let result = TransformResult::from_bytes(&result_bytes).unwrap();
    assert_eq!(result.state, State::NotVerified);
    assert_eq!(result.verdict, Some(RunVerdict::NotVerified));
    assert_eq!(result.spellings.obligations, 1);
    assert_eq!(result.spellings.passed, 0);
    assert_eq!(result.spellings.failed.len(), 1);
    assert_eq!(result.spellings.failed[0].why, Why::Unseen);

    let _ = fs::remove_dir_all(&root);
}

/// Decision 7 + travel with copy: an insertion with a `Piece::Spelled` bound to
/// a token inside a copied range carries its obligation to the moved post-image
/// bytes, and `check_spellings` verifies it holds there.
#[test]
fn insert_spelled_carried_by_copy_obligation_holds() {
    let pre = "namespace n {\n  int f(int);\n  int a() { return 0; }\n  int b() { return 1; }\n  int slot;\n}\n";
    let f_key = key_of(pre, "n::f(int)");
    let path = b"/src/main.cpp".to_vec();
    let fref = FileRef {
        path: path.clone(),
        size: pre.len() as u64,
        content: content_digest(pre.as_bytes()),
    };
    let a_lo = pre.find("  int a()").unwrap() as u64;
    let a_hi = pre.find("  int b()").unwrap() as u64;
    let slot_lo = pre.find("  int slot;").unwrap() as u64;
    let slot_hi = slot_lo + "  int slot;\n".len() as u64;
    let tok_a_lo = pre.find("int a()").unwrap() as u64;

    let (req, req_id) = script_request(b"/src");
    let del_a = Claim {
        file: 0,
        lo: a_lo,
        hi: a_hi,
        stance: Stance::Replace,
        pieces: vec![],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let move_a = Claim {
        file: 0,
        lo: slot_lo,
        hi: slot_hi,
        stance: Stance::Replace,
        pieces: vec![Piece::Copy(Place { file: 0, lo: a_lo, hi: a_hi })],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let ins = InsertClaim {
        file: 0,
        at: tok_a_lo,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: tok_a_lo, hi: tok_a_lo + 3 }),
        pieces: vec![
            Piece::Literal(b"int moved_call() { return ".to_vec()),
            Piece::Spelled { key: f_key, text: b"n::f".to_vec() },
            Piece::Literal(b"(2); }".to_vec()),
        ],
        subjects: vec![d(0x10)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let shard = map_shard(d(1), req_id, fref, vec![del_a, move_a], vec![ins]);
    let shards = VecShards(vec![(d(1), shard.to_bytes())]);
    let scratch_case = scratch("carried_spelled");
    let reduced =
        reduce(&req, req_id, d(9), 1, &shards, &Options::new(scratch_case.to_path_buf())).unwrap();
    assert_eq!(reduced.edits.state, SetState::Accepted);

    let set_id = content_id(&reduced.edits.to_bytes()).unwrap();
    let mem = Mem(BTreeMap::from([(path.clone(), pre.as_bytes().to_vec())]));
    let built = build(&reduced.edits, set_id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    assert_eq!(built.overlay.spellings.len(), 1);
    let ob = built.overlay.spellings[0];
    assert_eq!(&post[ob.lo as usize..ob.hi as usize], "n::f");
    assert!(ob.lo as usize > post.find("int b()").unwrap(), "{post}");

    let rules = RuleTable::new(vec![]).unwrap();
    let checked = check_post_spellings(
        &post,
        &rules,
        &[CheckObligation {
            file: MAIN.as_bytes().to_vec(),
            lo: u32::try_from(ob.lo).unwrap(),
            hi: u32::try_from(ob.hi).unwrap(),
            key: ob.key,
        }],
    );
    assert_eq!(checked, [Spelling::Holds]);
}

/// Decision 4 through `slip check`: an edit set whose insertion has a
/// preprocessing directive between `at` and its bound token is refused by
/// `slip check` (exit status 3) and writes no overlay.
#[test]
#[allow(clippy::too_many_lines)]
fn insert_at_directive_refused_by_slip_check() {
    let root = scratch("check_directive");
    let src = root.join("src");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    let file_path = src.join("a.cpp");
    let pre = "#define M 1\nint x = M;\n";
    fs::write(&file_path, pre).unwrap();
    let real_src = fs::canonicalize(&src).unwrap();
    let real_file = fs::canonicalize(&file_path).unwrap();
    let real_file_bytes = real_file.as_os_str().as_encoded_bytes().to_vec();
    let real_src_bytes = real_src.as_os_str().as_encoded_bytes().to_vec();

    let fref = FileRef {
        path: real_file_bytes.clone(),
        size: pre.len() as u64,
        content: content_digest(pre.as_bytes()),
    };
    let cmd = Cmd {
        directory: real_src_bytes.clone(),
        argv: vec![b"clang++".to_vec(), b"-c".to_vec(), real_file_bytes.clone()],
        env: vec![],
    };
    let obs_id = cmd.observer_id();
    let plan = Plan {
        closed_world: false,
        tool_slip: "slip test".into(),
        tool_kiln: slip_kiln::kiln_version().into(),
        configurations: vec![Configuration {
            name: "default".into(),
            database: FileRef {
                path: real_src
                    .join("compile_commands.json")
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
                size: 0,
                content: content_digest(b""),
            },
        }],
        observers: vec![Observer {
            id: obs_id,
            command: cmd,
            main: fref.clone(),
            language: Language::Cxx,
            cost_hint: 0,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }],
        excluded: vec![],
    };
    let plan_bytes = plan.to_bytes();

    let (req, req_id) = script_request(&real_src_bytes);
    let tok_int = pre.find("int x").unwrap() as u64;
    let ins = InsertClaim {
        file: 0,
        at: 0,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: tok_int, hi: tok_int + 3 }),
        pieces: vec![Piece::Literal(b"// crosses #define".to_vec())],
        subjects: vec![d(0x10)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let shard = map_shard(obs_id, req_id, fref, vec![], vec![ins]);
    let shard_bytes = shard.to_bytes();

    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let plan_id = store.publish_plan(&plan_bytes).unwrap();
    let published_req = store.publish_object(Object::Transform, &req.to_bytes()).unwrap();
    assert_eq!(published_req, req_id);
    store.publish_shard(&plan_id, Phase::Map, 1, &obs_id, &shard_bytes).unwrap();
    let started = 1_001u64;
    let run_rec = RunRecord {
        run: Run {
            tool_slip: "slip test".into(),
            tool_kiln: slip_kiln::kiln_version().into(),
            plan: plan_id,
            phase: Phase::Map,
            round: 1,
            started_unix_ns: started,
            wall_ns: 1,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 0,
        },
        jobs: vec![Job {
            observer: obs_id,
            attempt: 1,
            end: End::Completed,
            shard: None,
            queued_ns: 0,
            wall_ns: 1,
            cpu_ns: 1,
            peak_rss: 0,
            estimate: 0,
            verify: None,
        }],
    };
    store.publish_run(&plan_id, Phase::Map, 1, started, &run_rec.to_bytes()).unwrap();
    let runt = TransformRun {
        tool_slip: "slip test".into(),
        tool_kiln: slip_kiln::kiln_version().into(),
        plan: plan_id,
        round: 1,
        transform: req_id,
        edits: None,
        declared: None,
        overlay: None,
        result: None,
        started_unix_ns: started,
        wall_ns: 1,
        steps: vec![],
    };
    store.publish_transform_run(&plan_id, 1, started, &runt.to_bytes()).unwrap();
    drop(store);

    // Reduce produces an accepted edit set (reduce reads no source).
    let out_reduce = proc::program(SLIP)
        .args([
            "reduce",
            "--store",
            store_dir.to_str().unwrap(),
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
        ])
        .output()
        .unwrap();
    assert!(
        out_reduce.status.success(),
        "slip reduce failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out_reduce.stdout),
        String::from_utf8_lossy(&out_reduce.stderr)
    );
    let stdout = String::from_utf8_lossy(&out_reduce.stdout);
    let set_id_str =
        stdout.lines().find_map(|l| l.strip_prefix("edits ")).expect("edits id line").trim();

    // `slip check` reads source and refuses the insertion crossing `#define` with exit status 3.
    let out_check = proc::program(SLIP)
        .args([
            "check",
            "--store",
            store_dir.to_str().unwrap(),
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
            "--edits",
            set_id_str,
        ])
        .output()
        .unwrap();
    assert_eq!(
        out_check.status.code(),
        Some(3),
        "expected exit status 3 (Input) from slip check, got {:?}\nstdout={}\nstderr={}",
        out_check.status.code(),
        String::from_utf8_lossy(&out_check.stdout),
        String::from_utf8_lossy(&out_check.stderr),
    );
    let stderr = String::from_utf8_lossy(&out_check.stderr);
    assert!(stderr.contains("directive"), "expected directive error in stderr, got: {stderr}");

    let _ = fs::remove_dir_all(&root);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
