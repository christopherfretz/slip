use slip_exec::worker::{
    FRAME_MAX, Job, Post, PostImage, ToCoordinator, ToWorker, read_frame, write_frame,
};
use slip_model::{Digest, Phase, Plan, Shard, declared::Declared, overlay::Overlay};
use std::{
    collections::BTreeSet,
    env, fs,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
};

fn object(store: &Path, dir: &str) -> Vec<u8> {
    let entries = fs::read_dir(store.join(dir))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1);
    fs::read(&entries[0]).unwrap()
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let [slip, store, original, readers, output] = args.as_slice() else {
        panic!("usage: replay SLIP VERIFY_STORE ORIGINAL_ROUND OBSERVERS OUTPUT_DIR");
    };
    let store = fs::canonicalize(store).unwrap();
    let out = Path::new(output);
    fs::create_dir_all(out).unwrap();
    let (plan, plan_id) = Plan::from_bytes_with_id(&object(&store, "plans")).unwrap();
    let (_, declared) = Declared::from_bytes_with_id(&object(&store, "declared")).unwrap();
    let (_, overlay) = Overlay::from_bytes_with_id(&object(&store, "overlays")).unwrap();
    let observers = fs::read_to_string(readers)
        .unwrap()
        .lines()
        .map(|line| Digest::from_hex(line).unwrap())
        .collect::<BTreeSet<_>>();
    assert!(plan.closed_world);
    let base = store.join("shards").join(plan_id.to_string());
    let original = base.join(format!("verify.{original}"));
    let selected =
        plan.observers.into_iter().filter(|obs| observers.contains(&obs.id)).collect::<Vec<_>>();
    assert!(!selected.is_empty());
    assert_eq!(selected.len(), observers.len());
    for obs in selected {
        let observer = obs.id;
        let file = format!("{observer}.shard");
        let old = Shard::from_bytes(&fs::read(original.join(&file)).unwrap()).unwrap();
        let round = u64::MAX - 200;
        let mut worker = Command::new(slip)
            .env("SLIP_HARNESS", "1")
            .env("SLIP_PROBE_C6_DIGEST", "1")
            .args([
                "__worker",
                "--worker-jobs",
                "1",
                "--worker-stack",
                "33554432",
                "--findings",
                "100000",
                "--locate",
                "16",
                "--closed-world",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(out.join(format!("{observer}.trace"))).unwrap())
            .spawn()
            .unwrap();
        let job = Job {
            store: store.as_os_str().as_bytes().to_vec(),
            plan: plan_id,
            observer: obs,
            phase: Phase::Verify,
            round,
            transform: None,
            files: None,
            post: Some(Post { pre: 0, declared, image: PostImage::Overlay(overlay) }),
        };
        write_frame(&mut worker.stdin.take().unwrap(), &ToWorker::Job(Box::new(job)).encode())
            .unwrap();
        let mut stdout = worker.stdout.take().unwrap();
        let mut next = || {
            ToCoordinator::decode(&read_frame(&mut stdout, FRAME_MAX).unwrap().unwrap()).unwrap()
        };
        assert!(matches!(next(), ToCoordinator::Ready { .. }));
        let result = next();
        assert!(matches!(result, ToCoordinator::Done { .. }), "{result:?}");
        assert!(worker.wait().unwrap().success());
        let new =
            Shard::from_bytes(&fs::read(base.join(format!("verify.{round}")).join(file)).unwrap())
                .unwrap();
        assert_eq!(new.outcome, old.outcome);
        assert_eq!(new.digests.as_ref().map(|d| d.tu), old.digests.as_ref().map(|d| d.tu));
        let new = new.verdict.unwrap();
        let old = old.verdict.unwrap();
        assert_eq!((new.pre, new.rules, new.total), (old.pre, old.rules, old.total));
        let identity = |shard: &slip_model::verdict::Verdict| {
            shard
                .findings
                .iter()
                .map(|f| (format!("{:?}", f.kind), f.key, f.pre, f.post))
                .collect::<Vec<_>>()
        };
        assert_eq!(identity(&new), identity(&old), "{observer} digest rows changed");
        println!("checked\t{observer}\t{}", old.total);
    }
}
