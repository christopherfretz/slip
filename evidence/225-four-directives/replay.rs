use slip_exec::store::{Access, Store};
use slip_exec::worker::{FRAME_MAX, Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::json::{self, Value};
use slip_model::migrate::BasisRoot;
use slip_model::{Digest, Phase, Plan};
use slip_model::{Observer, Shard, Status};
use std::{
    env,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    process::{Command, Stdio},
};
use std::{fs, path::Path};
fn store_file(store: &Path, plan: Digest, round: u64, observer: Digest) -> PathBuf {
    store
        .join("shards")
        .join(plan.to_string())
        .join(format!("map.{round}"))
        .join(format!("{observer}.shard"))
}

fn replay(
    slip: &Path,
    store: &Path,
    plan: Digest,
    roots: &[&str; 2],
    transform: Digest,
    files: Digest,
    out: &Path,
    ordinal: u64,
    observer: &Observer,
    basis: Digest,
    expected: &Shard,
) {
    let replay_round = u64::MAX - 100 + ordinal;
    let scratch = out.join(format!("round-{ordinal}"));
    fs::create_dir_all(&scratch).unwrap();
    let log = fs::File::create(scratch.join(format!("{}.trace", observer.id))).unwrap();
    let job = Job {
        store: store.as_os_str().as_bytes().to_vec(),
        plan,
        phase: Phase::Map,
        round: replay_round,
        observer: observer.clone(),
        transform: None,
        post: None,
        files: Some(files),
    };
    let mut child = Command::new(slip)
        .env("SLIP_HARNESS", "1")
        .args([
            "__worker",
            "--worker-jobs",
            "1",
            "--worker-stack",
            "268435456",
            "--survey-from",
            roots[0],
            "--survey-to",
            roots[1],
            "--migrate-basis",
            &basis.to_string(),
            "--migrate-transform",
            &transform.to_string(),
            "--migrate-sites-dir",
            scratch.to_str().unwrap(),
            "--migrate-judge-sites",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .spawn()
        .unwrap();
    write_frame(&mut child.stdin.take().unwrap(), &ToWorker::Job(Box::new(job)).encode()).unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let ready = read_frame(&mut stdout, FRAME_MAX).unwrap().unwrap();
    assert!(matches!(ToCoordinator::decode(&ready).unwrap(), ToCoordinator::Ready { .. }));
    let result = read_frame(&mut stdout, FRAME_MAX).unwrap().unwrap();
    assert!(child.wait().unwrap().success());
    let result = ToCoordinator::decode(&result).unwrap();
    assert!(matches!(result, ToCoordinator::Done { .. }), "round {ordinal}: {result:?}");

    let actual =
        Shard::from_bytes(&fs::read(store_file(store, plan, replay_round, observer.id)).unwrap())
            .unwrap();
    assert_eq!(
        actual.outcome.status,
        Status::Ok,
        "{} round {ordinal} {}",
        observer.id,
        actual.outcome.message
    );
    assert!(actual.inputs == expected.inputs, "input drift: {}", observer.id);
    {
        assert!(actual.edits == expected.edits, "control edits changed: {}", observer.id);
        assert!(actual.pins == expected.pins, "control pins changed: {}", observer.id);
    }
    println!("checked\t{ordinal}\t{}", observer.id);
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [kept, out, slip] = args.as_slice() else { panic!("KEPT_RUN FRESH_OUT SLIP") };
    let kept = Path::new(kept);
    let out = Path::new(out);
    let summary = json::parse(&fs::read(kept.join("summary.json")).unwrap()).unwrap();
    let plan_id = Digest::from_hex(summary.get("plan").and_then(Value::as_str).unwrap()).unwrap();
    let (last, n, files): (u64, usize, &[&str]) = match plan_id.to_string().as_str() {
        "2cdb5baef67e42a3ee69d6e5200dddfe024bd06ea0f986cf9c26c537506348c5" => {
            (4, 151, &["/lib/Support/FileOutputBuffer.cpp"])
        }
        "4ffa1621c31940b70c1a7c83ae60226f1a49cbc03df9a07f090b94308856f112" => (
            8,
            297,
            &[
                "/lib/Demangle/ItaniumDemangle.cpp",
                "/unittests/Support/ProcessTest.cpp",
                "/unittests/Support/ProgramTest.cpp",
            ],
        ),
        _ if env::var_os("SLIP_DIRECTIVE_SMOKE").is_some() => (2, 1, &["/t.cc"]),
        _ => panic!("unexpected plan {plan_id}"),
    };
    let rounds = summary.get("rounds").and_then(Value::as_array).unwrap();
    assert_eq!(rounds.len(), last as usize);
    let store = Store::open(&kept.join("migrate-store"), Access::Shared).unwrap();
    let plan_bytes = store.read_plan(&plan_id).unwrap().unwrap();
    let plan = Plan::from_bytes(&plan_bytes).unwrap();
    assert!(plan.closed_world && plan.observers.len() == n);
    let scratch = Store::open(&out.join("scratch"), Access::Shared).unwrap();
    assert_eq!(scratch.publish_plan(&plan_bytes).unwrap(), plan_id);
    let root_bytes = fs::read(store.root().join(format!("basis.{last}"))).unwrap();
    let basis = BasisRoot::from_bytes(&root_bytes).unwrap();
    let id = scratch.publish_blob(&root_bytes).unwrap();
    assert_eq!(
        id.to_string(),
        rounds.last().unwrap().get("basis_id").and_then(Value::as_str).unwrap()
    );
    let copy_blob = |key: Digest| {
        let bytes = store.read_blob(&key).unwrap().expect("missing basis or files blob");
        assert_eq!(scratch.publish_blob(&bytes).unwrap(), key);
    };
    for key in [basis.stay_set, basis.residents, basis.pins]
        .into_iter()
        .chain(basis.files.iter().map(|f| f.part))
    {
        copy_blob(key);
    }
    let roots = [
        summary.get("from").and_then(Value::as_str).unwrap(),
        summary.get("to").and_then(Value::as_str).unwrap(),
    ];
    fs::create_dir_all(scratch.root().join("transforms")).unwrap();
    let mut seen = 0;
    for observer in &plan.observers {
        let path = std::str::from_utf8(&observer.main.path).unwrap();
        if !files.iter().any(|f| path.ends_with(f)) {
            continue;
        }
        let original = Shard::from_bytes(
            &store
                .read_shard(&plan_id, Phase::Map, last, &observer.id)
                .unwrap()
                .expect("missing final shard"),
        )
        .unwrap();
        let files_id = original.made_by.as_ref().unwrap().files;
        copy_blob(files_id);
        let tr_id = original.edits.as_ref().unwrap().transform;
        let rel = format!("transforms/{tr_id}.trfm");
        fs::copy(store.root().join(&rel), scratch.root().join(rel)).unwrap();
        println!("reader\t{}\t{}\t{id}", observer.id, path.rsplit('/').next().unwrap());
        replay(
            Path::new(slip),
            scratch.root(),
            plan_id,
            &roots,
            tr_id,
            files_id,
            out,
            last,
            observer,
            id,
            &original,
        );
        seen += 1;
    }
    assert_eq!(seen, files.len());
}
