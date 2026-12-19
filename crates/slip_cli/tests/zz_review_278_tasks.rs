//! Review probes (zz): WP-092 tests 5, 6 (rule 7) and 8 at the map task,
//! with a script request built by hand (as `tasks.rs` s8_1 does), so no
//! command-line option is needed for the budget or the id.

#![allow(dead_code, unused_imports)]

mod common;
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slip_cli::worker::MapTask;
use slip_exec::store::{Access, Object, Store};
use slip_exec::worker::{Job, Task};
use slip_model::edits::FailureKind;
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Command, Configuration, Digest, FileRef, Language, Observer, Origin, Phase, Plan, Shard, Status};

fn bytes(p: &Path) -> Vec<u8> {
    p.as_os_str().as_bytes().to_vec()
}

fn example(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource/examples").join(file).canonicalize().unwrap()
}

struct Tree {
    base: case_scratch::Scratch,
    subject: PathBuf,
    store: Store,
    plan_id: Digest,
    observer: Observer,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let scratch = case_scratch::Scratch::from_root(common::work_root, &format!("zz278-{name}")).unwrap();
        let base = scratch.canonicalized().unwrap();
        let subject = base.join("s");
        std::fs::create_dir_all(&subject).unwrap();
        std::fs::write(subject.join("lib.h"), "#pragma once\nnamespace lib {\nint foo(int a, int b);\nint bar(int a, int b);\ninline int twice(int x) { return foo(x, 2 * x); }\n}\n").unwrap();
        std::fs::write(subject.join("a.cpp"), "#include \"lib.h\"\nint ua() { return lib::foo(1, 2); }\n").unwrap();
        let store = Store::open(&base.join("store"), Access::Shared).unwrap();
        let path = bytes(&subject.join("a.cpp"));
        let command = Command {
            directory: bytes(&subject),
            argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
            env: Vec::new(),
        };
        let observer = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef { path, size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let plan = Plan {
            closed_world: false,
            tool_slip: "s".into(),
            tool_kiln: "k".into(),
            configurations: vec![Configuration {
                name: "default".into(),
                database: FileRef { path: b"/cdb.json".to_vec(), size: 1, content: Digest([1; 32]) },
            }],
            observers: vec![observer.clone()],
            excluded: vec![],
        };
        let plan_id = store.publish_plan(&plan.to_bytes()).unwrap();
        Tree { base, subject, store, plan_id, observer }
    }

    fn script(&self, file: &Path, id: Digest, steps: u64) -> Digest {
        let t = Transform {
            kind: TransformKind::Script,
            ownership: Ownership { owned: vec![bytes(&self.subject)], readonly: vec![], rebuilt: Vec::new() },
            indivisible: false,
            rename: None,
            script: Some(Script { id, file: bytes(file), options: Vec::new(), steps, bytes: 256 << 20, depth: 4096 }),
        };
        self.store.publish_object(Object::Transform, &t.to_bytes()).unwrap()
    }

    fn map(&self, transform: Option<Digest>) -> Result<Shard, String> {
        let job = Job {
            store: bytes(self.store.root()),
            plan: self.plan_id,
            phase: Phase::Map,
            round: 1,
            observer: self.observer.clone(),
            transform,
            post: None,
            files: None,
        };
        let shard = MapTask::new().run(&job)?;
        shard.validate().unwrap();
        Ok(shard)
    }
}

/// The TransformId of `file`, compiled here as a worker would.
fn transform_id(file: &Path) -> Digest {
    use slip_script::driver;
    let resource = slip_script::resource::resource_dir(Path::new(""), None);
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(driver::STACK + (1 << 20))
            .spawn_scoped(s, || {
                driver::with_transform(&resource, &[], file, driver::STACK, |l| l.map(|l| l.id()).map_err(|e| e.to_string()))
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap()
    })
}

/// WP-092 test 8 / rule 1: the worker compiles another TransformId than
/// the request names: the job fails and the message names both ids.
#[test]
fn zz_review_278_wp092_test8_transform_id_differs() {
    let t = Tree::new("t8");
    let swap = example("swap_arguments.cpp");
    let real = transform_id(&swap);
    let wrong = Digest([0x5c; 32]);
    let id = t.script(&swap, wrong, 1 << 32);
    let e = t.map(Some(id)).unwrap_err();
    assert!(e.contains("TransformId"), "{e}");
    assert!(e.contains(&real.to_string()) && e.contains(&wrong.to_string()), "{e}");
}

/// WP-092 test 5: a step budget of 1000 and a transform that loops:
/// step_budget in the shard, no claims; wall time bounded.
#[test]
fn zz_review_278_wp092_test5_step_budget_1000() {
    let t = Tree::new("t5");
    let lp = t.base.join("loop.cpp");
    std::fs::write(&lp, "#include <slip/meta.h>\nconsteval void transform() {\n  unsigned long n = 0;\n  for (;;) ++n;\n}\n").unwrap();
    let id = t.script(&lp, transform_id(&lp), 1000);
    let started = Instant::now();
    let shard = t.map(Some(id)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(60), "{:?}", started.elapsed());
    assert_eq!(shard.outcome.status, Status::Ok);
    let edits = shard.edits.expect("edits");
    assert_eq!(edits.failure.as_ref().map(|f| f.kind), Some(FailureKind::StepBudget), "{edits:?}");
    assert!(edits.claims.is_empty());
}

/// WP-092 rule 7 / test 6: the digests of the shard do not depend on the
/// transform: the same observer mapped with swap_arguments (which edits
/// it) and with no transform has byte-equal digests and names.
#[test]
fn zz_review_278_wp092_test6_digests_without_the_transform() {
    let t = Tree::new("t6");
    let swap = example("swap_arguments.cpp");
    let id = t.script(&swap, transform_id(&swap), 1 << 32);
    let with = t.map(Some(id)).unwrap();
    assert!(!with.edits.as_ref().unwrap().claims.is_empty(), "the transform edits");
    let without = t.map(None).unwrap();
    assert_eq!(with.outcome.status, Status::Ok);
    assert_eq!(without.outcome.status, Status::Ok);
    assert_eq!(with.digests, without.digests);
    assert_eq!(with.names, without.names);
}
