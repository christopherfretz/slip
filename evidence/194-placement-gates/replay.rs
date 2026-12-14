use std::{
    collections::BTreeSet,
    env, fs,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
};

use slip_exec::worker::{FRAME_MAX, Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::{Digest, FileRef, Phase, Plan, Shard, Status};

struct Replay {
    observer: slip_model::Observer,
    files: Digest,
    inputs: Vec<FileRef>,
    round: u64,
    basis: Digest,
}

fn normalized_inputs(inputs: &[FileRef]) -> BTreeSet<(&[u8], u64, Digest)> {
    inputs
        .iter()
        .map(|file| {
            let path = match std::str::from_utf8(&file.path)
                .ok()
                .and_then(|path| path.rsplit_once("/kiln/resource/"))
            {
                Some((_, resource_path)) => resource_path.as_bytes(),
                None => &file.path,
            };
            (path, file.size, file.content)
        })
        .collect()
}

fn run(slip: &Path, store: &Path, plan: Digest, transform: Digest, out: &Path, task: Replay) {
    let observer = task.observer.id;
    let round = u64::MAX - 100 + task.round;
    let scratch = out.join(format!("round-{}", task.round));
    let trace_path = scratch.join(format!("{observer}.trace"));
    let trace = fs::File::create(&trace_path).expect("scratch trace");
    let job = Job {
        store: store.as_os_str().as_bytes().to_vec(),
        plan,
        phase: Phase::Map,
        round,
        observer: task.observer,
        transform: None,
        post: None,
        files: Some(task.files),
    };
    let mut child = Command::new(slip)
        .env("SLIP_HARNESS", "1")
        .env("SLIP_PROBE_WP194_CUTS", "1")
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
            &task.basis.to_string(),
            "--migrate-transform",
            &transform.to_string(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(trace))
        .spawn()
        .expect("worker");
    write_frame(&mut child.stdin.take().unwrap(), &ToWorker::Job(Box::new(job)).encode()).unwrap();
    let mut output = child.stdout.take().unwrap();
    let ready = read_frame(&mut output, FRAME_MAX).unwrap().expect("worker ready");
    assert!(matches!(ToCoordinator::decode(&ready).unwrap(), ToCoordinator::Ready { .. }));
    let result = read_frame(&mut output, FRAME_MAX).unwrap().expect("worker result");
    let result = ToCoordinator::decode(&result).expect("valid response");
    assert!(child.wait().unwrap().success(), "round {} {observer}", task.round);
    assert!(matches!(result, ToCoordinator::Done { .. }), "{result:?}");
    let shard_path = store
        .join("shards")
        .join(plan.to_string())
        .join(format!("map.{round}"))
        .join(format!("{observer}.shard"));
    let result = Shard::from_bytes(&fs::read(shard_path).expect("read replay shard")).unwrap();
    assert_eq!(result.outcome.status, Status::Ok, "{observer}: {:?}", result.outcome);
    let inputs = result.inputs.expect("recorded replay inputs");
    let expected = normalized_inputs(&task.inputs);
    let actual = normalized_inputs(&inputs);
    assert!(
        actual == expected,
        "round {} {observer} changed inputs (expected-only {}, replay-only {}), inspect local shards",
        task.round,
        expected.difference(&actual).count(),
        actual.difference(&expected).count(),
    );
    println!("checked\t{}\t{observer}", task.round);
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [slip, store, plan, transform, out] = args.as_slice() else {
        panic!("usage: replay SLIP COPY_OF_STORE PLAN TRANSFORM OUTPUT_DIR");
    };
    let store = fs::canonicalize(store).expect("replay store");
    let plan_id = Digest::from_hex(plan).expect("plan id");
    let transform = Digest::from_hex(transform).expect("transform id");
    let plan = Plan::from_bytes(
        &fs::read(store.join("plans").join(format!("{plan_id}.plan"))).expect("kept plan"),
    )
    .expect("decode plan");
    let out = Path::new(out);
    let cases = include_str!("observers.tsv");
    for line in cases.lines() {
        let (round, observer) = line.split_once('\t').expect("case columns");
        let round: u64 = round.parse().expect("case round");
        let id = Digest::from_hex(observer).expect("observer ID");
        let observer = plan.observers.iter().find(|observer| observer.id == id)
            .expect("original observer").clone();
        let shard = Shard::from_bytes(
            &fs::read(store.join("shards").join(plan_id.to_string()).join("map.0")
                .join(format!("{id}.shard"))).expect("original survey shard"),
        ).expect("decode survey shard");
        assert_eq!(shard.outcome.status, Status::Ok);
        let task = Replay {
            observer,
            files: shard.made_by.expect("survey files").files,
            inputs: shard.inputs.expect("survey inputs"),
            round,
            basis: slip_model::hash::content_digest(
                &fs::read(store.join(format!("basis.{round}"))).expect("recorded basis"),
            ),
        };
        fs::create_dir_all(out.join(format!("round-{round}"))).expect("scratch trace directory");
        run(Path::new(slip), &store, plan_id, transform, out, task);
    }
}
