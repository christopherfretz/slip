use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_model::json::{self, Value};
use slip_model::migrate::{BASIS_EXT_DIRECTIVE_FALLBACK, BasisRoot, DirectiveFallback, PinsPart};
use slip_model::{Digest, Phase, Plan, Transform};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, Derived, FoldOptions, FoldOutput, NoFiles, Wraps, fold};

struct Survey<'a> {
    store: &'a Store,
    plan: Digest,
    observers: Vec<Digest>,
}

impl Shards for Survey<'_> {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        self.store
            .read_shard(&self.plan, Phase::Map, 0, &self.observers[index])
            .map_err(|err| err.to_string())
    }

    fn len(&self) -> usize {
        self.observers.len()
    }

    fn observer(&self, index: usize) -> Digest {
        self.observers[index]
    }
}

impl BlobStore for Survey<'_> {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        self.store.read_blob(id).map_err(|err| err.to_string())
    }
}

fn refold(
    survey: &Survey<'_>,
    transform: &Transform,
    basis: &BasisRoot,
    pins: &BTreeSet<Digest>,
) -> FoldOutput {
    let mut options = FoldOptions::new(
        basis.rule.clone(),
        transform.ownership.clone(),
        Wraps::Wired,
        Derived::Unwired,
    );
    options.unlisted_readonly = true;
    options.policy.clone_from(&basis.policy);
    options.pins = pins.iter().copied().collect();
    options.directive_fallback = basis
        .extension(BASIS_EXT_DIRECTIVE_FALLBACK)
        .map(|bytes| DirectiveFallback::from_bytes(bytes).expect("decode directive fallback"))
        .unwrap_or_default();
    fold(survey, survey, &NoFiles, &mut options).expect("fold round-zero survey")
}

use slip_exec::worker::{FRAME_MAX, Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::{Observer, Shard, Status};
use std::{
    env,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    process::{Command, Stdio},
};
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
            "33554432",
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
    assert_eq!(actual.outcome.status, Status::Ok, "{} round {ordinal}", observer.id);
    assert!(actual.inputs == expected.inputs, "input drift: {}", observer.id);
    if ordinal == 1 {
        assert!(actual.edits == expected.edits, "control edits changed: {}", observer.id);
        assert!(actual.pins == expected.pins, "control pins changed: {}", observer.id);
    }
    let edits = actual.edits.unwrap();
    assert!(edits.failure.is_none());
    for c in edits.claims {
        let f = std::str::from_utf8(&edits.files[c.file as usize].path).unwrap();
        if f.ends_with("/Support/YAMLTraits.h") {
            println!(
                "claim\t{ordinal}\t{}\t{}\t{}\t{:?}\t{}\t{:?}",
                observer.id,
                c.lo,
                c.hi,
                c.stance,
                c.reason.name(),
                c.pieces
            );
        }
    }
    println!("checked\t{ordinal}\t{}", observer.id);
}

fn publish(out: &Store, fold: &FoldOutput) -> Digest {
    for (id, b) in &fold.parts_bytes {
        assert_eq!(out.publish_blob(b).unwrap(), *id);
    }
    out.publish_blob(&fold.basis.to_bytes()).unwrap()
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [kept, out, slip] = args.as_slice() else { panic!("KEPT_RUN FRESH_OUT SLIP") };
    let kept = Path::new(kept);
    let out = Path::new(out);
    let slip = Path::new(slip);
    let summary = json::parse(&fs::read(kept.join("summary.json")).unwrap()).unwrap();
    let plan_id = Digest::from_hex(summary.get("plan").and_then(Value::as_str).unwrap()).unwrap();
    assert_eq!(
        plan_id.to_string(),
        "4ffa1621c31940b70c1a7c83ae60226f1a49cbc03df9a07f090b94308856f112"
    );
    let store = Store::open(&kept.join("migrate-store"), Access::Shared).unwrap();
    let plan_bytes = store.read_plan(&plan_id).unwrap().unwrap();
    let plan = Plan::from_bytes(&plan_bytes).unwrap();
    assert!(plan.closed_world && plan.observers.len() == 297);
    let scratch = Store::open(&out.join("scratch"), Access::Shared).unwrap();
    assert_eq!(scratch.publish_plan(&plan_bytes).unwrap(), plan_id);
    let survey = Survey {
        store: &store,
        plan: plan_id,
        observers: plan.observers.iter().map(|o| o.id).collect(),
    };
    let tr_id =
        Digest::from_hex("760be03d7d69dc8829b64c830992f0d510d07d2d75f11fda5532141fedd2a0fd")
            .unwrap();
    let rel = format!("transforms/{tr_id}.trfm");
    let tr_bytes = fs::read(store.root().join(&rel)).unwrap();
    let transform = Transform::from_bytes(&tr_bytes).unwrap();
    fs::create_dir_all(scratch.root().join("transforms")).unwrap();
    fs::write(scratch.root().join(rel), tr_bytes).unwrap();
    let basis = |n| {
        BasisRoot::from_bytes(&fs::read(store.root().join(format!("basis.{n}"))).unwrap()).unwrap()
    };
    let baseline = basis(1);
    let second = basis(2);
    let pins: BTreeSet<_> = PinsPart::from_bytes(&store.read_blob(&second.pins).unwrap().unwrap())
        .unwrap()
        .pins
        .into_iter()
        .collect();
    assert_eq!(pins.len(), 365);
    let removed: BTreeSet<_> =
        include_str!("roots.txt").lines().map(|s| Digest::from_hex(s).unwrap()).collect();
    assert!(removed.len() == 12 && removed.is_subset(&pins));
    let rounds = summary.get("rounds").and_then(Value::as_array).unwrap();
    let check = |i: usize, original: &BasisRoot, fold: &FoldOutput| {
        assert_eq!(original.root_digest(), fold.root_digest);
        let id = publish(&scratch, fold);
        assert_eq!(id.to_string(), rounds[i].get("basis_id").and_then(Value::as_str).unwrap());
        println!("basis\t{}\t{id}\t{}", i + 1, fold.mover_units.len());
        id
    };
    let first_id = check(0, &baseline, &refold(&survey, &transform, &baseline, &BTreeSet::new()));
    let control = refold(&survey, &transform, &second, &pins);
    check(1, &second, &control);
    let attempt =
        refold(&survey, &transform, &second, &pins.difference(&removed).copied().collect());
    let revised = publish(&scratch, &attempt);
    let before: BTreeSet<_> = control.mover_units.into_iter().collect();
    let after: BTreeSet<_> = attempt.mover_units.into_iter().collect();
    println!(
        "projected\t{revised}\t{}\t{}\t{}",
        after.len(),
        after.difference(&before).count(),
        before.difference(&after).count()
    );
    for k in after.difference(&before) {
        println!("gained\t{k}\t{}", removed.contains(k))
    }
    for k in before.difference(&after) {
        println!("lost\t{k}")
    }
    let mut readers = Vec::new();
    for observer in &plan.observers {
        let path = std::str::from_utf8(&observer.main.path).unwrap();
        if ![
            "/unittests/Support/YAMLIOTest.cpp",
            "/lib/Support/AMDGPUMetadata.cpp",
            "/lib/Support/Statistic.cpp",
            "/lib/Support/Timer.cpp",
            "/lib/Support/YAMLTraits.cpp",
        ]
        .iter()
        .any(|f| path.ends_with(f))
        {
            continue;
        }
        let original = Shard::from_bytes(
            &survey.store.read_shard(&plan_id, Phase::Map, 1, &observer.id).unwrap().unwrap(),
        )
        .unwrap();
        let files = original.made_by.as_ref().unwrap().files;
        assert_eq!(
            scratch.publish_blob(&store.read_blob(&files).unwrap().unwrap()).unwrap(),
            files
        );
        assert_eq!(original.edits.as_ref().unwrap().transform, tr_id);
        println!("reader\t{}\t{}", observer.id, path.rsplit('/').next().unwrap());
        readers.push((observer, files, original));
    }
    assert_eq!(readers.len(), 5);
    for (r, id) in [(1, first_id), (2, revised)] {
        for (observer, files, expected) in &readers {
            replay(
                slip,
                scratch.root(),
                plan_id,
                &["llvm", "mason"],
                tr_id,
                *files,
                out,
                r,
                observer,
                id,
                expected,
            );
        }
    }
}
