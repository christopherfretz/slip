use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_exec::store::{Access, Store};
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

struct Blobs<'a>(&'a Store);

impl BlobStore for Blobs<'_> {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        self.0.read_blob(id).map_err(|err| err.to_string())
    }
}

fn read_round(store: &Store, round: u64) -> (BasisRoot, BTreeSet<Digest>) {
    let ledger = fs::read_to_string(store.root().join(format!("frozen-explain.{round}")))
        .expect("read frozen observers");
    assert!(
        ledger.lines().all(|line| line.starts_with("totals\t")),
        "this replay requires no frozen observers in round {round}"
    );
    let bytes = fs::read(store.root().join(format!("basis.{round}"))).expect("read round basis");
    let basis = BasisRoot::from_bytes(&bytes).expect("decode round basis");
    let pins = store.read_blob(&basis.pins).expect("read pin blob").expect("pin blob present");
    let pins = PinsPart::from_bytes(&pins).expect("decode pin blob").pins.into_iter().collect();
    (basis, pins)
}

fn replay(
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
    fold(survey, &Blobs(survey.store), &NoFiles, &mut options).expect("fold")
}

fn read_other_pins(store: &Store, round: u64) -> BTreeSet<Digest> {
    let ledger = fs::read_to_string(store.root().join(format!("pins-explain.{round}")))
        .expect("read pin explanations");
    ledger
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            if fields.next() != Some("pin") {
                return None;
            }
            let key =
                Digest::from_hex(fields.next().expect("ledger pin key")).expect("valid pin key");
            let classes = fields
                .nth(1)
                .expect("ledger pin classes")
                .strip_prefix("classes=")
                .expect("pin classes column");
            classes.split(',').any(|class| class != "macro_body").then_some(key)
        })
        .collect()
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [store_path, plan_hex, last_round, transform_path] = args.as_slice() else {
        panic!("usage: replay MIGRATE_STORE PLAN_ID FINAL_ROUND TRANSFORM.trfm");
    };
    let last = last_round.parse::<u64>().expect("numeric final round");
    let store = Store::open(Path::new(store_path), Access::Shared).expect("open store");
    let plan_id = Digest::from_hex(plan_hex).expect("valid plan id");
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).expect("read plan"))
        .expect("decode plan");
    assert!(plan.closed_world, "use the retained closed-world target");
    let transform = Transform::from_bytes(&fs::read(transform_path).expect("read transform"))
        .expect("decode transform");

    let rounds: Vec<_> = (1..=last).map(|round| read_round(&store, round)).collect();
    let (final_basis, final_pins) = rounds.last().expect("at least one planning round");
    let observers: Vec<_> = plan.observers.iter().map(|observer| observer.id).collect();
    let observer_set: BTreeSet<_> = observers.iter().copied().collect();
    for (basis, _) in &rounds {
        assert_eq!(basis.observers.iter().copied().collect::<BTreeSet<_>>(), observer_set);
    }
    let survey = Survey { store: &store, plan: plan_id, observers };

    let mut rename = BTreeSet::new();
    let mut other = BTreeSet::new();
    for (i, rounds) in rounds.windows(2).enumerate() {
        let [(basis, before), (_, after)] = rounds else { unreachable!("round pair") };
        assert!(before.is_subset(after), "pins must accumulate");
        let newly_adopted: BTreeSet<_> = after.difference(before).copied().collect();
        if newly_adopted.is_empty() {
            continue;
        }
        let round = i as u64 + 1;
        let output = replay(&survey, &transform, basis, before);
        assert_eq!(output.root_digest, basis.root_digest(), "control round {round}");
        let mut by_cause = BTreeMap::new();
        for (&cause, keys) in &output.macro_block_pins {
            let adopted: BTreeSet<_> = keys.intersection(&newly_adopted).copied().collect();
            if adopted.is_empty() {
                continue;
            }
            by_cause.insert(cause, adopted.len());
            if cause == "rename_projection" {
                for note in &output.notes {
                    if note.contains("kiln/token-uses:rename_projection") {
                        println!("opening\t{round}\t{note}");
                    }
                }
                for key in &adopted {
                    println!("adopted\t{round}\t{key}");
                }
                rename.extend(adopted);
            } else {
                other.extend(adopted);
            }
        }
        other.extend(read_other_pins(&store, round).intersection(after).copied());
        println!("round\t{round}\t{}\t{by_cause:?}", newly_adopted.len());
    }

    let control = replay(&survey, &transform, final_basis, final_pins);
    assert_eq!(control.root_digest, final_basis.root_digest(), "control final basis");
    println!(
        "control\t{}\t{}\t{}\t{}",
        control.root_digest,
        control.mover_units.len(),
        control.stayer_units.len(),
        final_pins.len()
    );
    let original_movers: BTreeSet<_> = control.mover_units.into_iter().collect();
    let names: BTreeMap<_, _> = control
        .stay_why
        .iter()
        .map(|why| (why.key, (why.name.as_str(), why.arm.as_str())))
        .collect();
    for key in &rename {
        let (name, reason) = names.get(key).copied().unwrap_or_default();
        println!("root\t{key}\t{name}\t{reason}\t{}", other.contains(key));
    }

    let exclusive: BTreeSet<_> = rename.difference(&other).copied().collect();
    for (label, removed) in [("all", &rename), ("without_known_other_claim", &exclusive)] {
        let pins = final_pins.difference(removed).copied().collect();
        let output = replay(&survey, &transform, final_basis, &pins);
        let movers: BTreeSet<_> = output.mover_units.into_iter().collect();
        let gain: BTreeSet<_> = movers.difference(&original_movers).copied().collect();
        let lost = original_movers.difference(&movers).count();
        let direct = gain.intersection(removed).count();
        println!(
            "result\t{label}\t{}\t{}\t{}\t{lost}\t{direct}\t{}",
            removed.len(),
            movers.len(),
            gain.len(),
            gain.len() - direct
        );
        for key in gain {
            let (name, reason) = names.get(&key).copied().unwrap_or_default();
            println!("released\t{label}\t{key}\t{name}\t{reason}");
        }
    }
}
