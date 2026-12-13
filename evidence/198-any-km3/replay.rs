use std::{
    env, fs,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    process::{Command, Stdio},
};

use slip_exec::worker::{FRAME_MAX, Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::{Digest, Phase, Plan, RunRecord, Shard};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let [flag, store, plan, survey @ ..] = args.as_slice()
        && flag == "--list"
    {
        assert!(survey.len() <= 1, "usage: replay --list STORE PLAN [SURVEY_RUN]");
        list_readers(store, plan, survey.first().map(String::as_str));
        return;
    }
    let [slip, store, plan, basis, transform, observer, from, to, out] = args.as_slice() else {
        panic!(
            "usage: replay SLIP COPY_OF_STORE PLAN_ID BASIS_FILE TRANSFORM_ID OBSERVER_ID FROM TO OUTPUT_DIR"
        );
    };
    let store = fs::canonicalize(store).expect("replay store");
    let basis = slip_model::hash::content_digest(&fs::read(basis).expect("kept basis"));
    let plan_id = Digest::from_hex(plan).expect("plan id");
    let plan =
        Plan::from_bytes(&fs::read(store.join("plans").join(format!("{plan_id}.plan"))).unwrap())
            .expect("kept plan");
    let observer_id = Digest::from_hex(observer).expect("observer id");
    let observer =
        plan.observers.into_iter().find(|o| o.id == observer_id).expect("observer in plan");
    let shard = store
        .join("shards")
        .join(plan_id.to_string())
        .join("map.0")
        .join(format!("{observer_id}.shard"));
    let shard = Shard::from_bytes(&fs::read(shard).unwrap()).expect("kept survey shard");
    let files = shard
        .made_by
        .map(|m| m.files)
        .or_else(|| shard.owned_lists.map(|l| l.files))
        .expect("survey ownership provenance");
    let out = PathBuf::from(out);
    fs::create_dir_all(&out).expect("scratch sites directory");
    let job = Job {
        store: store.as_os_str().as_bytes().to_vec(),
        plan: plan_id,
        phase: Phase::Map,
        round: u64::MAX - 1,
        observer,
        transform: None,
        post: None,
        files: Some(files),
    };
    let mut child = Command::new(slip)
        .env("SLIP_HARNESS", "1")
        .env("SLIP_M4_ANY_TRACE", "1")
        .args([
            "__worker",
            "--worker-jobs",
            "1",
            "--worker-stack",
            "33554432",
            "--survey-from",
            from,
            "--survey-to",
            to,
            "--migrate-basis",
            &basis.to_string(),
            "--migrate-transform",
            transform,
            "--migrate-judge-sites",
            "--migrate-sites-dir",
        ])
        .arg(&out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("worker");
    write_frame(&mut child.stdin.take().unwrap(), &ToWorker::Job(Box::new(job)).encode()).unwrap();
    let mut output = child.stdout.take().unwrap();
    let ready = read_frame(&mut output, FRAME_MAX).unwrap().expect("worker ready");
    assert!(matches!(ToCoordinator::decode(&ready).unwrap(), ToCoordinator::Ready { .. }));
    let result = read_frame(&mut output, FRAME_MAX).unwrap().expect("worker result");
    let result = ToCoordinator::decode(&result).expect("valid response");
    assert!(child.wait().unwrap().success());
    let ToCoordinator::Done { shard, .. } = result else { panic!("{result:?}") };
    println!("observer={observer_id} shard={shard}");
}

/// The survey records every physical input, including a header that emits no
/// applicable AST row. Require a complete census before skipping an observer.
fn list_readers(store: &str, plan: &str, survey_run: Option<&str>) {
    let store = std::path::Path::new(store);
    let plan_id = Digest::from_hex(plan).expect("plan id");
    let plan = Plan::from_bytes(
        &fs::read(store.join("plans").join(format!("{plan_id}.plan"))).expect("plan bytes"),
    )
    .expect("kept plan");
    let survey = store.join("shards").join(plan_id.to_string()).join("map.0");
    let mut selected = survey_run.map(|path| {
        let run =
            RunRecord::from_bytes(&fs::read(path).expect("survey run bytes")).expect("survey run");
        assert_eq!((run.run.plan, run.run.phase, run.run.round), (plan_id, Phase::Map, 0));
        run.jobs.into_iter().map(|job| job.observer).collect::<std::collections::BTreeSet<_>>()
    });
    let mut missing = 0;
    for observer in plan.observers {
        if selected.as_mut().is_some_and(|ids| !ids.remove(&observer.id)) {
            continue;
        }
        let file = survey.join(format!("{}.shard", observer.id));
        let input = fs::read(file)
            .ok()
            .and_then(|bytes| Shard::from_bytes(&bytes).ok())
            .and_then(|shard| shard.inputs);
        let Some(files) = input else {
            if missing < 8 {
                eprintln!("missing inputs for {}", observer.id);
            }
            missing += 1;
            continue;
        };
        if files.iter().any(|file| file.path.ends_with(b"/llvm/ADT/BitmaskEnum.h")) {
            let basename = observer.main.path.rsplit(|&byte| byte == b'/').next().unwrap();
            println!("{} {}", observer.id, String::from_utf8_lossy(basename));
        }
    }
    assert!(selected.is_none_or(|ids| ids.is_empty()), "survey observer missing from plan");
    assert_eq!(missing, 0, "incomplete survey input census");
}
