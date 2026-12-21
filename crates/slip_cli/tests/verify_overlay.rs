//! The verify phase of `slip check` and `slip rename` over an overlay,
//! through the executable (`spec/edits.md` §8.2, §8.3; `spec/verify.md`
//! §5.5, §9.3): who gets a verify job, `unchanged`, and the binding of the
//! shards. WP-076, "Tests". The verify job itself over an overlay (a correct
//! rename, an included overlay file, O1 and O2, blobs that fail the job)
//! is `tests/tasks.rs`'s (WP-074); a map shard replaced between a job and
//! the report is `slip_verify`'s `tests/run.rs` (WP-114).

#![cfg(target_os = "linux")]

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::io::Read;
use std::process::Stdio;
use std::time::{Duration, Instant};

use slip_exec::store::{Access, Store};
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::transform_run::{StepName, TransformRun};
use slip_model::{Digest, Phase, RunRecord, Shard};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

struct Tree {
    root: case_scratch::Scratch,
}

impl Tree {
    /// `f` declared in `h.h`, defined in `a.cpp`, called in `b.cpp`; `c.cpp`
    /// includes nothing of it.
    fn new(name: &str) -> Tree {
        let root =
            case_scratch::Scratch::from_root(common::work_root, &format!("wp076-overlay-{name}"))
                .unwrap()
                .canonicalized()
                .unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let t = Tree { root };
        t.write("src/h.h", "#pragma once\nint f(int);\n");
        t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
        t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
        t.write("src/c.cpp", "int c() { return 3; }\n");
        let dir = t.root.to_str().unwrap();
        let items: Vec<String> = ["src/a.cpp", "src/b.cpp", "src/c.cpp"]
            .iter()
            .map(|u| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                     -std=c++17 -c {u}\"}}"
                )
            })
            .collect();
        t.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
        t
    }

    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.root.join(rel), text).unwrap();
    }

    fn slip(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let mut child = proc::program(SLIP)
            .args(args)
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let read = |mut r: Box<dyn Read + Send>| {
            std::thread::spawn(move || {
                let mut s = String::new();
                let _ = r.read_to_string(&mut s);
                s
            })
        };
        let out = read(Box::new(child.stdout.take().unwrap()));
        let err = read(Box::new(child.stderr.take().unwrap()));
        let deadline = Instant::now() + Duration::from_mins(3);
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("slip did not finish");
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        (status.code(), out.join().unwrap(), err.join().unwrap())
    }

    fn store(&self) -> Store {
        Store::open(&self.root.join("store"), Access::Shared).unwrap()
    }
}

fn value<'a>(stdout: &'a str, key: &str) -> &'a str {
    stdout
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no `{key}`: {stdout}"))
}

fn id(stdout: &str, key: &str) -> Digest {
    Digest::from_hex(value(stdout, key).split(':').next().unwrap()).unwrap()
}

/// The plan, its map round 1 and its reduced edit set.
fn mapped(t: &Tree) -> (String, String) {
    let (code, out, err) = t.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
    assert_eq!(code, Some(0), "{out}{err}");
    let plan = value(&out, "plan").to_owned();
    let (code, out, err) = t.slip(&[
        "map", "--plan", &plan, "--from", "f", "--to", "renamed", "--owned", "src", "--store",
        "store",
    ]);
    assert_eq!(code, Some(0), "{out}{err}");
    let (code, out, err) = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    assert_eq!(code, Some(0), "{out}{err}");
    (plan, value(&out, "edits").split(':').next().unwrap().to_owned())
}

/// The jobs of the verify phase of the last transform run record.
fn verify_jobs(t: &Tree, plan: &str) -> Vec<Digest> {
    let dir = t.root.join("store").join("runs").join(plan);
    let mut runs: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| (e.file_name().to_str().unwrap().to_owned(), std::fs::read(e.path()).unwrap()))
        .collect();
    runs.sort();
    let (_, last) = runs.iter().rev().find(|(n, _)| n.starts_with("transform.")).unwrap();
    let r = TransformRun::from_bytes(last).unwrap();
    let step = r.steps.iter().find(|s| s.name == StepName::Verify).unwrap();
    let want = step.run.unwrap();
    let (_, bytes) = runs.iter().find(|(_, b)| content_id(b).ok() == Some(want)).unwrap();
    let mut jobs: Vec<Digest> =
        RunRecord::from_bytes(bytes).unwrap().jobs.iter().map(|j| j.observer).collect();
    jobs.sort();
    jobs.dedup();
    jobs
}

// §8.2: with rules, every observer with an `ok` map shard gets a verify job,
// `c.cpp` too, though it reads no file of the overlay; every shard is bound
// to the run (verify.md §9.3). Rule U (verify.md §5.5): `c.cpp` is
// `unchanged`, after its job ran (no rule matched a key of it).
#[test]
fn s8_2_with_rules_every_ok_observer_gets_a_job() {
    let t = Tree::new("rules");
    let (plan, edits) = mapped(&t);
    let (code, out, err) =
        t.slip(&["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(
        value(&out, "verify:"),
        "verified 2, unchanged 1, mismatch 0, not_parsed 0, unverifiable 0, never_parsed 0, \
         failed 0"
    );
    assert_eq!(value(&out, "identical:"), "unchanged 1, rule matched 0, walks differ 0");
    assert_eq!(verify_jobs(&t, &plan).len(), 3);
    let (overlay, declared) = (id(&out, "overlay"), id(&out, "declared"));
    let store = t.store();
    let plan_id = Digest::from_hex(&plan).unwrap();
    for o in verify_jobs(&t, &plan) {
        let bytes = store.read_shard(&plan_id, Phase::Verify, 1, &o).unwrap().unwrap();
        let b = Shard::from_bytes(&bytes).unwrap().binding.expect("a binding");
        assert_eq!((b.overlay, b.declared, b.pre), (Some(overlay), declared, 1));
    }
    // WP-493. The declared rename maps the two functions to the same
    // key. An unruled post walk would find the pre key missing.
    let (code, out, err) = t.slip(&[
        "units", "--plan", &plan, "--store", "store", "--only", "a.cpp", "--fields", "--name", "f",
    ]);
    assert_eq!(code, Some(0), "{out}{err}");
    let key = out.lines().find(|l| l.contains("\tfunction\t")).unwrap().split('\t').nth(1).unwrap();
    let (code, out, err) = t.slip(&[
        "units", "--plan", &plan, "--store", "store", "--only", "a.cpp", "--fields", "--diff", key,
        "--round", "1",
    ]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(out.lines().nth(1), Some("equal"), "{out}");
}

// §8.2, verify.md §5.5: without rules, only the observers that read a file
// of the overlay get a job; `c.cpp` is `unchanged`, decided by the report
// from its map shard.
#[test]
fn s8_2_without_rules_an_observer_reading_no_overlay_file_is_unchanged() {
    let t = Tree::new("no-rules");
    let (plan, edits) = mapped(&t);
    std::fs::write(t.root.join("none.decl"), Declared::none().to_bytes()).unwrap();
    let (code, out, err) = t.slip(&[
        "check",
        "--plan",
        &plan,
        "--round",
        "1",
        "--edits",
        &edits,
        "--declared",
        "none.decl",
        "--store",
        "store",
    ]);
    // `f`'s key changes and nothing declares it: a and b mismatch.
    assert_eq!(code, Some(1), "{out}{err}");
    assert_eq!(value(&out, "declared").split(": ").nth(1), Some("rules 0, exempt 0"));
    let verify = value(&out, "verify:");
    assert!(verify.contains(", unchanged 1, "), "{verify}");
    assert!(verify.ends_with(", failed 0"), "{verify}");
    let jobs = verify_jobs(&t, &plan);
    assert_eq!(jobs.len(), 2);
    let plan_id = Digest::from_hex(&plan).unwrap();
    let store = t.store();
    // c.cpp's observer is the one with a map shard and no verify shard.
    let c = t.root.join("src/c.cpp");
    let p = slip_model::Plan::from_bytes(&std::fs::read(store.plan_path(&plan_id)).unwrap());
    let c_id = p
        .unwrap()
        .observers
        .iter()
        .find(|o| o.main.path == c.as_os_str().as_encoded_bytes())
        .unwrap()
        .id;
    assert!(!jobs.contains(&c_id));
    assert!(store.read_shard(&plan_id, Phase::Verify, 1, &c_id).unwrap().is_none());
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

fn snapshot(dir: &std::path::Path) -> Vec<(std::path::PathBuf, std::time::SystemTime, Vec<u8>)> {
    use std::fs;
    fn visit(
        p: &std::path::Path,
        entries: &mut Vec<(std::path::PathBuf, std::time::SystemTime, Vec<u8>)>,
    ) {
        let dir = p.is_dir();
        entries.push((
            p.to_owned(),
            fs::metadata(p).unwrap().modified().unwrap(),
            if dir { vec![] } else { fs::read(p).unwrap() },
        ));
        if dir {
            for e in fs::read_dir(p).unwrap() {
                visit(&e.unwrap().path(), entries);
            }
        }
    }
    let mut entries = vec![];
    visit(dir, &mut entries);
    entries.sort();
    entries
}

// WP-493. Only the operand stream changes: the alias's result discards
// its argument. The store has the new header only as an overlay blob.
const BEFORE: &str = "template<class> using Ignore = int;\nusing A = Ignore<char[7]>;\n";
const AFTER: &str = "template<class> using Ignore = int;\nusing A = Ignore<char[9]>;\n";

fn operand_run(t: &Tree) -> (RunRecord, Shard) {
    use slip_exec::store::Object;
    use slip_model::hash::content_digest;
    use slip_model::overlay::{Content, Overlay, OverlayFile};

    t.write("src/h.h", BEFORE);
    t.write("src/b.cpp", "#include \"h.h\"\nA b;\n");
    let (code, out, err) =
        t.slip(&["parse", "--db", "cdb.json", "--store", "store", "--only", "b.cpp"]);
    assert_eq!(code, Some(0), "{out}{err}");
    let plan = id(&out, "plan");
    let store = t.store();
    let blob = store.publish_blob(AFTER.as_bytes()).unwrap();
    let overlay = Overlay {
        edits: Digest([42; 32]),
        files: vec![OverlayFile {
            path: t.root.join("src/h.h").as_os_str().as_encoded_bytes().to_vec(),
            pre: Content { content: content_digest(BEFORE.as_bytes()), size: BEFORE.len() as u64 },
            post: Content { content: blob, size: AFTER.len() as u64 },
            spans: vec![],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let ov = store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
    let (code, out, err) = t.slip(&[
        "verify",
        "--plan",
        &plan.to_string(),
        "--store",
        "store",
        "--round",
        "5",
        "--overlay",
        &ov.to_string(),
        "--only",
        "b.cpp",
    ]);
    assert_eq!(code, Some(1), "{out}{err}");
    let run =
        RunRecord::from_bytes(&store.latest_run(&plan, Phase::Verify).unwrap().unwrap()).unwrap();
    let observer = run.jobs[0].observer;
    let shard =
        Shard::from_bytes(&store.read_shard(&plan, Phase::Verify, 5, &observer).unwrap().unwrap())
            .unwrap();
    (run, shard)
}

fn operand(shard: &Shard) -> &slip_model::verdict::Finding {
    use slip_model::verdict::FindingKind;
    let findings = &shard.verdict.as_ref().unwrap().findings;
    let finding = findings
        .iter()
        .find(|f| f.name == "A::<operands>")
        .unwrap_or_else(|| panic!("{findings:?}"));
    assert_eq!(finding.kind, FindingKind::DerivedChanged);
    finding
}

fn unit_diff(
    t: &Tree,
    run: &RunRecord,
    key: Digest,
    dir: &str,
    obs: Digest,
) -> (Option<i32>, String, String) {
    t.slip(&[
        "units",
        "--plan",
        &run.run.plan.to_string(),
        "--store",
        dir,
        "--round",
        &run.run.round.to_string(),
        "--fields",
        "--diff",
        &key.to_string(),
        "--observer",
        &obs.to_string(),
    ])
}

#[test]
fn wp493_fields_of_the_runs_operand_unit() {
    use slip_model::hash::content_digest;
    use std::fs;

    let t = Tree::new("fields");
    let (run, shard) = operand_run(&t);
    let store = t.store();
    let observer = shard.observer;
    let ov = shard.binding.as_ref().unwrap().overlay.unwrap();
    let blob = content_digest(AFTER.as_bytes());
    let finding = operand(&shard);
    let key = finding.key.unwrap();
    let diff = |dir: &str, obs: Digest| unit_diff(&t, &run, key, dir, obs);
    let original = snapshot(store.root());
    let (code, out, err) = diff("store", observer);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains(&format!("observer\t{observer}\toverlay\t{ov}\tkey\t{key}\n")), "{out}");
    assert!(out.contains("first_difference\t"), "{out}");
    check_streams(&out, finding);
    assert_eq!(diff("missing", observer).0, Some(3));
    assert!(!t.root.join("missing").exists());
    assert_eq!(diff("store", Digest([0; 32])).0, Some(3));
    t.write("src/h.h", AFTER);
    let (code, out, err) = diff("store", observer);
    assert_eq!(code, Some(3), "{out}{err}");
    assert!(out.is_empty(), "{out}{err}");
    assert!(err.contains("pre-image inputs differ") && err.contains("src/h.h"), "{err}");
    assert!(err.contains(&format!("stored {}", content_digest(BEFORE.as_bytes()))), "{err}");
    assert!(err.contains(&format!("replay {blob}")), "{err}");
    t.write("src/h.h", BEFORE);
    assert_eq!(snapshot(store.root()), original);
    fs::write(store.blob_path(&blob), BEFORE).unwrap();
    let (code, out, err) = diff("store", observer);
    assert_eq!(code, Some(3), "{out}{err}");
    assert!(out.is_empty() && err.contains("does not hash to its name"), "{out}{err}");
}

// A valid new map shard can occupy the same slot after verify. Its own
// inputs and TU still replay correctly with the new source.
#[test]
fn wp493_diff_refuses_a_replaced_map_shard() {
    let t = Tree::new("remapped");
    let (run, post) = operand_run(&t);
    let plan = run.run.plan;
    let old = post.verdict.as_ref().unwrap().pre;
    let round = post.binding.as_ref().unwrap().pre;
    t.write("src/h.h", AFTER);
    let (code, out, err) =
        t.slip(&["parse", "--plan", &plan.to_string(), "--store", "store", "--only", "b.cpp"]);
    assert_eq!(code, Some(0), "{out}{err}");
    let bytes = t.store().read_shard(&plan, Phase::Map, round, &post.observer).unwrap().unwrap();
    let new = content_id(&bytes).unwrap();
    assert_ne!(old, new);
    for source in [AFTER, BEFORE] {
        t.write("src/h.h", source);
        let (code, out, err) =
            unit_diff(&t, &run, operand(&post).key.unwrap(), "store", post.observer);
        assert_eq!(code, Some(3), "{out}{err}");
        assert!(out.is_empty(), "{out}{err}");
        assert!(err.contains("map shard id differs"), "{err}");
        assert!(err.contains(&format!("verify recorded {old}, store has {new}")), "{err}");
    }
}

// Keep the input list and every binding valid, but give the verify shard
// the other walk's self-consistent groups and strict TU digest.
#[test]
fn wp493_diff_refuses_a_different_tu_digest() {
    let t = Tree::new("wrong-tu");
    let (mut run, mut post) = operand_run(&t);
    let store = t.store();
    let plan = run.run.plan;
    let round = post.binding.as_ref().unwrap().pre;
    let bytes = store.read_shard(&plan, Phase::Map, round, &post.observer).unwrap().unwrap();
    let replay = post.digests.as_ref().unwrap().tu;
    post.digests = Shard::from_bytes(&bytes).unwrap().digests;
    let stored = post.digests.as_ref().unwrap().tu;
    assert_ne!(stored, replay);
    let id = store
        .publish_shard(&plan, Phase::Verify, post.round, &post.observer, &post.to_bytes())
        .unwrap();
    run.jobs.last_mut().unwrap().shard = Some(id);
    run.run.tool_slip = "earlier-build".to_owned();
    store
        .publish_run(&plan, Phase::Verify, post.round, run.run.started_unix_ns, &run.to_bytes())
        .unwrap();

    let (code, out, err) = unit_diff(&t, &run, operand(&post).key.unwrap(), "store", post.observer);
    assert_eq!(code, Some(3), "{out}{err}");
    assert!(out.is_empty(), "{out}{err}");
    assert!(
        err.contains(&format!("post-image TU digest differs: stored {stored}, replay {replay}")),
        "{err}"
    );
    assert!(
        err.contains(&format!("verify recorded slip earlier-build, kiln {}", run.run.tool_kiln)),
        "{err}"
    );
    assert!(
        err.contains(&format!(
            "Running slip {}, kiln {}",
            env!("CARGO_PKG_VERSION"),
            slip_kiln::kiln_version()
        )),
        "{err}"
    );
}

fn check_streams(out: &str, finding: &slip_model::verdict::Finding) {
    for (side, bound, expected) in [("pre", "[7]", finding.pre), ("post", "[9]", finding.post)] {
        let rows: Vec<_> = out
            .lines()
            .filter(|l| l.starts_with(side))
            .skip(1)
            .map(|l| l.split('\t').collect::<Vec<_>>())
            .collect();
        assert!(
            rows.iter().any(|r| r[3] == "operands"
                && r[4] == "type"
                && r[5].contains("char")
                && r[5].contains(bound)),
            "{out}"
        );
        let mut stream = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.len(), 7);
            assert_eq!(row[1], index.to_string());
            assert_eq!(row[2], stream.len().to_string());
            for offset in (0..row[6].len()).step_by(2) {
                stream.push(u8::from_str_radix(&row[6][offset..offset + 2], 16).unwrap());
            }
        }
        assert_eq!(
            Some(slip_model::hash::tagged_digest("slip.unit.v1", &stream)),
            expected,
            "{out}"
        );
    }
}
