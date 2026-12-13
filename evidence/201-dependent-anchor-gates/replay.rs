use std::{
    collections::{BTreeSet, VecDeque},
    env, fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

use slip_exec::worker::{FRAME_MAX, Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::{Digest, FileRef, Phase, Plan, Shard, Status};

struct Round {
    number: u64,
    basis: Digest,
    sites: BTreeSet<(String, u32, u32)>,
}

struct Replay {
    observer: slip_model::Observer,
    files: Digest,
    inputs: Vec<FileRef>,
    round: u64,
    basis: Digest,
    watched: String,
}

fn corpus_path(path: &[u8]) -> Option<&str> {
    std::str::from_utf8(path).ok()?.rsplit_once("/src/llvm/").map(|(_, suffix)| suffix)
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
        .env("SLIP_PROBE_DEPENDENT_SITES", task.watched)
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
            "--migrate-judge-sites",
            "--migrate-sites-dir",
        ])
        .arg(&scratch)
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
    let [slip, store, plan, transform, pins, out, jobs] = args.as_slice() else {
        panic!("usage: replay SLIP COPY_OF_STORE PLAN TRANSFORM PINS_TSV OUTPUT_DIR JOBS");
    };
    let store = fs::canonicalize(store).expect("replay store");
    let plan_id = Digest::from_hex(plan).expect("plan id");
    let transform = Digest::from_hex(transform).expect("transform id");
    let plan =
        Plan::from_bytes(&fs::read(store.join("plans").join(format!("{plan_id}.plan"))).unwrap())
            .unwrap();
    let out = PathBuf::from(out);
    let mut rounds = (1..=1)
        .map(|number| {
            let basis = fs::read(store.join(format!("basis.{number}"))).expect("kept basis");
            fs::create_dir_all(out.join(format!("round-{number}")))
                .expect("scratch trace directory");
            Round {
                number,
                basis: slip_model::hash::content_digest(&basis),
                sites: BTreeSet::new(),
            }
        })
        .collect::<Vec<_>>();
    for row in fs::read_to_string(pins).unwrap().lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [round, _, _, _, path, lo, hi, _] = fields.as_slice() else {
            panic!("bad pin TSV row")
        };
        let round = round.parse::<usize>().unwrap() - 1;
        rounds[round].sites.insert((path.to_string(), lo.parse().unwrap(), hi.parse().unwrap()));
    }
    let shard_dir = store.join("shards").join(plan_id.to_string()).join("map.0");
    let mut queue = VecDeque::new();
    let mut covered = BTreeSet::new();
    for observer in plan.observers {
        let shard =
            Shard::from_bytes(&fs::read(shard_dir.join(format!("{}.shard", observer.id))).unwrap())
                .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "survey observer {}", observer.id);
        let files = shard
            .made_by
            .map(|made| made.files)
            .or_else(|| shard.owned_lists.map(|lists| lists.files))
            .expect("survey files");
        let inputs = shard.inputs.expect("survey inputs");
        let paths =
            inputs.iter().filter_map(|input| corpus_path(&input.path)).collect::<BTreeSet<_>>();
        for round in &rounds {
            let mut watched = String::new();
            for (path, lo, hi) in &round.sites {
                if paths.contains(path.as_str()) {
                    covered.insert((round.number, path, lo, hi));
                    use std::fmt::Write;
                    writeln!(&mut watched, "{path}\t{lo}\t{hi}").unwrap();
                }
            }
            if !watched.is_empty() {
                queue.push_back(Replay {
                    observer: observer.clone(),
                    files,
                    inputs: inputs.clone(),
                    round: round.number,
                    basis: round.basis,
                    watched,
                });
            }
        }
    }
    assert_eq!(covered.len(), rounds.iter().map(|round| round.sites.len()).sum::<usize>());
    if let Ok(observer) = env::var("SLIP_PROBE_DEPENDENT_OBSERVER") {
        let observer = Digest::from_hex(&observer).expect("observer id");
        queue.retain(|task| task.observer.id == observer);
        assert_eq!(queue.len(), 1, "observer must read at least one watched site");
    }
    println!("planned\t{}\t{}", queue.len(), covered.len());
    let queue = Mutex::new(queue);
    let jobs = jobs.parse::<usize>().expect("worker count");
    assert!(jobs > 0);
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            let (queue, store, out) = (&queue, &store, &out);
            scope.spawn(move || {
                loop {
                    let next = queue.lock().unwrap().pop_front();
                    let Some(task) = next else { break };
                    run(Path::new(slip), store, plan_id, transform, out, task);
                }
            });
        }
    });
}
