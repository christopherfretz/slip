use std::{
    env, fs,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    process::{Command, Stdio},
};

use slip_exec::worker::{FRAME_MAX, Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::{Digest, Observer, Phase, Plan, Shard};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [slip, store, plan, basis, transform, out] = args.as_slice() else {
        panic!("usage: replay SLIP COPY_OF_STORE PLAN_ID BASIS_FILE TRANSFORM_ID OUTPUT_DIR");
    };
    let store = fs::canonicalize(store).expect("replay store");
    let basis = slip_model::hash::content_digest(&fs::read(basis).expect("kept basis"));
    let plan_id = Digest::from_hex(plan).expect("plan id");
    let plan =
        Plan::from_bytes(&fs::read(store.join("plans").join(format!("{plan_id}.plan"))).unwrap())
            .expect("kept plan");
    assert!(plan.closed_world, "expected the closed-world SupportTests plan");
    let out = PathBuf::from(out);
    fs::create_dir_all(&out).expect("scratch sites directory");
    let mut readers = 0;
    for observer in plan.observers {
        let path = store
            .join("shards")
            .join(plan_id.to_string())
            .join("map.0")
            .join(format!("{}.shard", observer.id));
        let shard = Shard::from_bytes(&fs::read(path).unwrap()).expect("kept survey shard");
        if !shard.inputs.as_ref().is_some_and(|files| {
            files.iter().any(|file| {
                [
                    b"/Demangle/ItaniumDemangle.h".as_slice(),
                    b"/Demangle/StringViewExtras.h",
                    b"/Demangle/Utility.h",
                ]
                .iter()
                .any(|suffix| file.path.ends_with(suffix))
            })
        }) {
            continue;
        }
        readers += 1;
        let files = shard
            .made_by
            .map(|m| m.files)
            .or_else(|| shard.owned_lists.map(|l| l.files))
            .expect("survey ownership provenance");
        replay_reader(slip, &store, plan_id, basis, transform, &out, observer, files);
    }
    println!("readers={readers}");
    assert!(readers > 0);
}

fn replay_reader(
    slip: &str,
    store: &std::path::Path,
    plan_id: Digest,
    basis: Digest,
    transform: &str,
    out: &std::path::Path,
    observer: Observer,
    files: Digest,
) {
    let observer_id = observer.id;
    eprintln!("demangle-reader {observer_id}");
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
        .env("SLIP_DEMANGLE_CUT_TRACE", "1")
        .args([
            "__worker",
            "--worker-jobs",
            "1",
            "--worker-stack",
            "33554432",
            "--survey-from",
            "llvm",
            "--survey-to",
            "mason",
            "--migrate-basis",
            &basis.to_string(),
            "--migrate-transform",
            transform,
            "--closed-world",
            "--migrate-sites-dir",
        ])
        .arg(out)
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
