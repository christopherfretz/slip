use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use slip_exec::store::{Access, Store};
use slip_model::migrate::{BASIS_EXT_DIRECTIVE_FALLBACK, BasisRoot, DirectiveFallback, PinsPart};
use slip_model::transform::Transform;
use slip_model::{Digest, Phase, Plan};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, Derived, FoldOptions, NoFiles, Wraps, fold};

struct Survey<'a> {
    store: &'a Store,
    plan: Digest,
    observers: Vec<Digest>,
}

impl Shards for Survey<'_> {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        self.store
            .read_shard(&self.plan, Phase::Map, 0, &self.observers[index])
            .map_err(|error| error.to_string())
    }

    fn len(&self) -> usize {
        self.observers.len()
    }

    fn observer(&self, index: usize) -> Digest {
        self.observers[index]
    }
}

struct Blobs<'a>(&'a Store);

impl BlobStore for Blobs<'_> {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        self.0.read_blob(id).map_err(|error| error.to_string())
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 2, "usage: replay STORE JOBS");
    let store = Store::open(Path::new(&args[0]), Access::Shared).expect("open store");
    let round = 5;
    let jobs = args[1].parse::<usize>().expect("numeric parallelism");
    assert!(jobs > 0);
    let frozen = fs::read_to_string(store.root().join(format!("frozen-explain.{round}")))
        .expect("read frozen-observer ledger");
    assert!(
        frozen.lines().all(|line| line.starts_with("totals\t")),
        "this replay requires no frozen observers"
    );
    let basis = BasisRoot::from_bytes(
        &fs::read(store.root().join(format!("basis.{round}"))).expect("read final basis"),
    )
    .expect("decode final basis");
    let plan_id =
        Digest::from_hex("9a90fb6a32769efc6e6c60532f35a1aba2ad380f104f2eaf1d7d09adf64d61fb")
            .unwrap();
    let transform_id =
        Digest::from_hex("89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461")
            .unwrap();
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).expect("read plan"))
        .expect("decode plan");
    let transform_path = store.root().join("transforms").join(format!("{transform_id}.trfm"));
    let transform = Transform::from_bytes(&fs::read(transform_path).expect("read transform"))
        .expect("decode transform");
    let observers = plan
        .observers
        .iter()
        .map(|observer| observer.id)
        .filter(|id| basis.observers.binary_search(id).is_ok())
        .collect();
    let survey = Survey { store: &store, plan: plan_id, observers };
    assert_eq!(survey.len(), basis.observers.len());
    let blobs = Blobs(&store);
    let pins = PinsPart::from_bytes(
        &store.read_blob(&basis.pins).expect("read pin part").expect("pin part present"),
    )
    .expect("decode pin part")
    .pins;
    assert_eq!(pins.len(), 271);
    let fallback = basis
        .extensions
        .iter()
        .find(|row| row.kind == BASIS_EXT_DIRECTIVE_FALLBACK)
        .map(|row| DirectiveFallback::from_bytes(&row.payload).expect("decode directive fallback"))
        .unwrap_or_default();
    let run = |pins: &[Digest]| {
        let mut options = FoldOptions::new(
            basis.rule.clone(),
            transform.ownership.clone(),
            Wraps::Wired,
            Derived::Unwired,
        );
        options.unlisted_readonly = true;
        options.policy.clone_from(&basis.policy);
        options.pins = pins.to_vec();
        options.directive_fallback.clone_from(&fallback);
        fold(&survey, &blobs, &NoFiles, &mut options)
    };
    let baseline = run(&pins).expect("reproduce final fold");
    assert_eq!(baseline.root_digest, basis.root_digest(), "baseline must match the recorded basis");
    assert_eq!(
        baseline.root_digest,
        Digest::from_hex("6159585627c7bdda82779bd39f63d2edc58f9baed5d6eea08ba198692defbf7d")
            .unwrap()
    );
    assert_eq!(baseline.stayer_units.len(), 1494);
    assert_eq!(baseline.mover_units.len(), 1343);
    eprintln!(
        "baseline {} {} stayers {} owned",
        baseline.root_digest,
        baseline.stay_why.len(),
        baseline.stayer_units.len()
    );
    let owned_stayers: BTreeSet<_> = baseline.stayer_units.into_iter().collect();
    let empty = run(&[]).expect("fold with no refusal pins");
    let released_without_pins: BTreeSet<_> =
        empty.mover_units.into_iter().filter(|key| owned_stayers.contains(key)).collect();
    for key in &released_without_pins {
        println!("no_pins\t-\t{key}");
    }
    let index = AtomicUsize::new(0);
    let results = std::thread::scope(|scope| {
        let mut runners = Vec::new();
        for _ in 0..jobs {
            let (index, run, pins, released) = (&index, &run, &pins, &released_without_pins);
            runners.push(scope.spawn(move || {
                let mut results = Vec::new();
                while let Some(&root) = pins.get(index.fetch_add(1, Ordering::Relaxed)) {
                    let only = run(&[root]).unwrap_or_else(|error| panic!("pin {root}: {error}"));
                    let still_stays = only.stayer_units.into_iter().collect::<BTreeSet<_>>();
                    let held = released.intersection(&still_stays).copied().collect::<Vec<_>>();
                    eprintln!("finished {root} holding {} owned units", held.len());
                    results.push((root, held));
                }
                results
            }));
        }
        runners
            .into_iter()
            .flat_map(|runner| runner.join().expect("singleton fold"))
            .collect::<std::collections::BTreeMap<_, _>>()
    });
    assert_eq!(results.len(), pins.len());
    for (root, held) in results {
        println!("root\t{root}\t{}", held.len());
        for key in held {
            println!("alone\t{root}\t{key}");
        }
    }
}
