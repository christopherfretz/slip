use slip_exec::worker::{
    FRAME_MAX, Job, Post, PostImage, ToCoordinator, ToWorker, read_frame, write_frame,
};
use slip_model::{Digest, Phase, Plan, Shard, declared::Declared, overlay::Overlay};
use std::{
    collections::{BTreeMap, BTreeSet},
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

fn differences<K: Ord, V: PartialEq>(
    label: &str,
    old: BTreeMap<K, V>,
    new: BTreeMap<K, V>,
    mut show: impl FnMut(&K, Option<&V>, Option<&V>),
) {
    let mut changes = 0;
    for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        let a = old.get(key);
        let b = new.get(key);
        if a != b {
            changes += 1;
            if changes <= 16 {
                show(key, a, b);
            }
        }
    }
    eprintln!("{label}: {} original, {} replay, {changes} differing", old.len(), new.len());
}

fn inputs(shard: &Shard) -> BTreeMap<&[u8], (u64, Digest)> {
    shard.inputs.iter().flatten().map(|f| (f.path.as_slice(), (f.size, f.content))).collect()
}

fn group_sums(
    shard: &Shard,
) -> BTreeMap<(slip_model::digests::GroupClass, &[u8]), (u64, u64, Digest)> {
    shard
        .digests
        .iter()
        .flat_map(|d| &d.groups)
        .map(|g| ((g.class, g.file.as_slice()), (g.count, g.indeterminate, g.digest)))
        .collect()
}

fn diagnose(old: &Shard, new: &Shard) {
    differences("inputs", inputs(old), inputs(new), |path, a, b| {
        eprintln!("input {:?}: original={a:?}, replay={b:?}", String::from_utf8_lossy(path));
    });
    differences("group sums", group_sums(old), group_sums(new), |(class, path), a, b| {
        eprintln!(
            "group {class:?} {:?}: original={a:?}, replay={b:?}",
            String::from_utf8_lossy(path)
        );
    });
    eprintln!("verdict: original={:?}, replay={:?}", verdict_head(old), verdict_head(new));
}

fn verdict_head(shard: &Shard) -> Option<(Digest, Digest, u64, &str)> {
    shard.verdict.as_ref().map(|v| (v.pre, v.rules, v.total, v.reason.as_str()))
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
        let old_tu = old.digests.as_ref().map(|d| d.tu);
        let new_tu = new.digests.as_ref().map(|d| d.tu);
        if new.outcome != old.outcome || new.inputs != old.inputs || new_tu != old_tu {
            eprintln!("observer {observer}: original TU={old_tu:?}, replay TU={new_tu:?}");
            diagnose(&old, &new);
        }
        assert_eq!(new.outcome, old.outcome, "{observer} outcome changed");
        assert!(new.inputs == old.inputs, "{observer} input paths or bytes changed");
        assert_eq!(new_tu, old_tu, "{observer} TU digest changed");
        assert_eq!(new.binding, old.binding, "{observer} image binding changed");
        let new = new.verdict.unwrap();
        let old = old.verdict.unwrap();
        assert_eq!(
            (new.pre, new.rules, new.total, &new.reason),
            (old.pre, old.rules, old.total, &old.reason)
        );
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
