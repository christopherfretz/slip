//! Review-C CLI probe for WP-174 FR2 (MF1 through slip check). Not part of the PR.
#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;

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

fn scratch(name: &str) -> PathBuf {
    let dir = common::work_root().join(format!("wp174-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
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
        };
        let rules = RuleTable::new(vec![]).unwrap();
        let recs = records(&input, &rules, ReadOnly::NO_FILE, &[], &[]).unwrap();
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
        };
        check_spellings(p.unit(), &input, rules, ReadOnly::NO_FILE, &[], &[], obligations)
    })
    .expect("post-image parses")
}

fn script_request(owned: &[u8]) -> (Transform, Digest) {
    let t = Transform {
        kind: TransformKind::Script,
        ownership: Ownership { owned: vec![owned.to_vec()], readonly: vec![], rebuilt: vec![] },
        indivisible: true,
        rename: None,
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
        relaxed: None,
    };
    shard.validate().unwrap();
    shard
}

/// WP-174 named test: `insert-spelled-obligation-holds` (Decision 7 trusted base).

#[test]
fn zzc_slip_check_dependent_with_insertions() {
    let root = scratch("zzc_dep");
    let src = root.join("src");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    let file_path = src.join("a.cpp");
    let pre = "int foo(int);\nint x = foo(1);\n";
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
    let foo2 = pre.rfind("foo").unwrap() as u64;
    let ins = InsertClaim {
        file: 0,
        at: tok_int,
        side: Side::Before,
        rank: 0,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: tok_int, hi: tok_int + 3 }),
        pieces: vec![Piece::Literal(b"int y = 0;".to_vec())],
        subjects: vec![d(0x10)],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let rep = Claim {
        file: 0,
        lo: foo2,
        hi: foo2 + 3,
        stance: Stance::Replace,
        pieces: vec![Piece::Literal(b"foo".to_vec())],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    };
    let shard = map_shard(obs_id, req_id, fref, vec![rep], vec![ins]);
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
    let out_reduce = Command::new(SLIP)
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

    // Hand-edit the reduced set: the replace becomes a dependent piece.
    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let sid = store.find_object(Object::EditSet, set_id_str).unwrap()[0];
    let bytes = store.read_object(Object::EditSet, &sid).unwrap().unwrap();
    let mut set = slip_model::editset::EditSet::from_bytes(&bytes).unwrap();
    assert_eq!(set.insertions.edits.len(), 1);
    assert_eq!(set.edits.len(), 1);
    set.edits[0].pieces = vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }];
    set.validate().unwrap();
    let new_id = store.publish_object(Object::EditSet, &set.to_bytes()).unwrap();
    drop(store);
    let out_check = Command::new(SLIP)
        .args([
            "check",
            "--store",
            store_dir.to_str().unwrap(),
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
            "--edits",
            &new_id.to_string(),
        ])
        .output()
        .unwrap();
    eprintln!(
        "slip check: status={:?}\nstdout={}\nstderr={}",
        out_check.status.code(),
        String::from_utf8_lossy(&out_check.stdout),
        String::from_utf8_lossy(&out_check.stderr)
    );
    assert_eq!(out_check.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&out_check.stderr).contains("dependent"));
    let _ = fs::remove_dir_all(&root);
}
