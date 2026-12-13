use std::collections::{BTreeMap, BTreeSet};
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
    assert_eq!(args.len(), 5, "usage: replay STORE ROUND PLAN TRANSFORM SCAN.tsv");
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
    let fallback = basis
        .extensions
        .iter()
        .find(|row| row.kind == BASIS_EXT_DIRECTIVE_FALLBACK)
        .map(|row| DirectiveFallback::from_bytes(&row.payload).expect("decode directive fallback"))
        .unwrap_or_default();
    let run = |allowed| {
        let mut options = FoldOptions::new(
            basis.rule.clone(),
            transform.ownership.clone(),
            Wraps::Wired,
            Derived::Unwired,
        );
        options.unlisted_readonly = true;
        options.policy.clone_from(&basis.policy);
        options.pins.clone_from(&pins);
        options.directive_fallback.clone_from(&fallback);
        options.ordinary_pair_replay = allowed;
        fold(&survey, &blobs, &NoFiles, &mut options)
    };
    let baseline = run(None).expect("reproduce final fold");
    let exact = "44ed1f88c2ffbafeed24a8d17f36343355974ba2142ac7322fcc4e2475872fe1";
    assert_eq!(basis.root_digest().to_string(), exact);
    assert_eq!(baseline.root_digest, basis.root_digest(), "baseline fold changed");
    assert_eq!(pins.len(), 270);
    assert_eq!(baseline.stayer_units.len(), 1493);
    let old_stayers: BTreeSet<_> = baseline.stayer_units.into_iter().collect();
    let old_movers: BTreeSet<_> = baseline.mover_units.into_iter().collect();
    println!("baseline\t{exact}\t{}\t{}\t{}", old_movers.len(), old_stayers.len(), pins.len());

    let input = fs::read_to_string(&args[4]).expect("read selection scan");
    let mut proofs = BTreeMap::<_, (bool, bool)>::new();
    let mut readers = BTreeSet::new();
    let mut complete = false;
    for line in input.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["s6_pair", a, b, selected, arity] => {
                let (a, b) = (Digest::from_hex(a).unwrap(), Digest::from_hex(b).unwrap());
                assert!(a < b);
                let proof = proofs.entry((a, b)).or_default();
                proof.0 |= selected.parse::<bool>().unwrap();
                proof.1 |= arity.parse::<bool>().unwrap();
            }
            ["checked_observer", reader] => {
                assert!(readers.insert(Digest::from_hex(reader).unwrap()));
            }
            ["scan_complete", digest, "151"] => {
                assert_eq!(*digest, exact);
                complete = true;
            }
            _ => {}
        }
    }
    assert!(complete);
    assert_eq!(readers, basis.observers.iter().copied().collect());
    assert_eq!(proofs.len(), 4345);
    assert!(proofs.values().all(|&(selected, arity)| !selected || arity));

    for (variant, arity_only) in [("selection", false), ("arity", true)] {
        let allowed: BTreeSet<_> = proofs
            .iter()
            .filter_map(|(&pair, &(selected, arity))| {
                (if arity_only { arity } else { selected }).then_some(pair)
            })
            .collect();
        println!("retained_pairs\t{variant}\t{}\t{}", allowed.len(), proofs.len());
        for &(a, b) in &allowed {
            println!("edge_kept\t{variant}\t{a}\t{b}");
        }
        let answer = match run(Some(allowed)) {
            Ok(answer) => answer,
            Err(error) => {
                println!("fold_error\t{variant}\t{error}");
                continue;
            }
        };
        let movers: BTreeSet<_> = answer.mover_units.into_iter().collect();
        let stayers: BTreeSet<_> = answer.stayer_units.into_iter().collect();
        println!(
            "result\t{variant}\t{}\t{}\t{}\t{}\t{}",
            answer.root_digest,
            movers.len(),
            stayers.len(),
            movers.intersection(&old_stayers).count(),
            old_movers.difference(&movers).count()
        );
        for key in movers.intersection(&old_stayers) {
            println!("new_move\t{variant}\t{key}");
        }
        for why in answer.stay_why.iter().filter(|why| stayers.contains(&why.key)) {
            println!("remaining\t{variant}\t{}\t{:?}\t{}", why.key, why.rule, why.arm);
        }
    }
}
