use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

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
    assert_eq!(
        args.len(),
        5,
        "usage: replay STORE ROUND PLAN TRANSFORM ROOTS.txt"
    );
    let store = Store::open(Path::new(&args[0]), Access::Shared).expect("open store");
    let round: u64 = args[1].parse().expect("numeric final round");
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
    let plan_id = Digest::from_hex(&args[2]).expect("plan digest");
    let transform_id = Digest::from_hex(&args[3]).expect("transform digest");
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).expect("read plan"))
        .expect("decode plan");
    let transform_path = store
        .root()
        .join("transforms")
        .join(format!("{transform_id}.trfm"));
    let transform = Transform::from_bytes(&fs::read(transform_path).expect("read transform"))
        .expect("decode transform");
    let observers = plan
        .observers
        .iter()
        .map(|observer| observer.id)
        .filter(|id| basis.observers.binary_search(id).is_ok())
        .collect();
    let survey = Survey {
        store: &store,
        plan: plan_id,
        observers,
    };
    assert_eq!(survey.len(), basis.observers.len());
    let blobs = Blobs(&store);
    let pins = PinsPart::from_bytes(
        &store
            .read_blob(&basis.pins)
            .expect("read pin part")
            .expect("pin part present"),
    )
    .expect("decode pin part")
    .pins;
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
    assert_eq!(
        baseline.root_digest,
        basis.root_digest(),
        "baseline must match the recorded basis"
    );
    eprintln!(
        "baseline {} {} stayers {} owned",
        baseline.root_digest,
        baseline.stay_why.len(),
        baseline.stayer_units.len()
    );
    let owned_stayers: BTreeSet<_> = baseline.stayer_units.into_iter().collect();
    let empty = run(&[]).expect("fold with no refusal pins");
    let released_without_pins: BTreeSet<_> = empty
        .mover_units
        .into_iter()
        .filter(|key| owned_stayers.contains(key))
        .collect();
    for key in &released_without_pins {
        println!("no_pins\t-\t{key}");
    }
    let requested = fs::read_to_string(&args[4]).expect("read requested pin keys");
    for line in requested.lines().filter(|line| !line.trim().is_empty()) {
        let mut fields = line.split_whitespace();
        let label = fields.next().unwrap();
        let group: BTreeSet<_> = if let Some(key) = Digest::from_hex(label) {
            assert!(
                fields.next().is_none(),
                "single-root row contains extra fields"
            );
            BTreeSet::from([key])
        } else {
            fields
                .map(|text| Digest::from_hex(text).expect("requested pin digest"))
                .collect()
        };
        assert!(!group.is_empty(), "empty pin group {label}");
        assert!(
            group.iter().all(|pin| pins.binary_search(pin).is_ok()),
            "a pin in {label} is absent from the final basis"
        );
        let others: Vec<_> = pins
            .iter()
            .copied()
            .filter(|key| !group.contains(key))
            .collect();
        let removed = match run(&others) {
            Ok(value) => value,
            Err(error) => {
                println!("without_error\t{label}\t{error}");
                continue;
            }
        };
        let released: BTreeSet<_> = removed
            .mover_units
            .into_iter()
            .filter(|key| owned_stayers.contains(key))
            .collect();
        for key in &released {
            println!("without\t{label}\t{key}");
        }
        let group: Vec<_> = group.into_iter().collect();
        let only = match run(&group) {
            Ok(value) => value,
            Err(error) => {
                println!("alone_error\t{label}\t{error}");
                continue;
            }
        };
        let still_stays = only.stayer_units.into_iter().collect::<BTreeSet<_>>();
        for key in released_without_pins.intersection(&still_stays) {
            println!("alone\t{label}\t{key}");
        }
        eprintln!(
            "finished {label} {} newly moving owned units",
            released.len()
        );
    }
}
