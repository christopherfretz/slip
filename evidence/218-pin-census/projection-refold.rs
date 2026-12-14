//! Refold SupportTests after removing the lookup-only pins covered by the replay.
use std::collections::{BTreeMap, BTreeSet};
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

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [kept, roster, expected_keys] = args.as_slice() else {
        panic!("usage: projection-refold KEPT_RUN REMOVED_KEYS KEY_COUNT");
    };
    let expected_keys: usize = expected_keys.to_str().expect("key count").parse().expect("count");
    let kept = Path::new(kept);
    let summary = json::parse(&fs::read(kept.join("summary.json")).expect("read summary"))
        .expect("decode summary");
    let store = Store::open(&kept.join("migrate-store"), Access::Shared).expect("open store");
    let plan_id = Digest::from_hex(summary.get("plan").and_then(Value::as_str).expect("plan ID"))
        .expect("decode plan ID");
    assert_eq!(
        plan_id.to_string(),
        "46eb92331bc1c27375366ca91476662dadc812a7e24b7350d3b4120c38ac7b07",
        "use the exact -206 SupportTests control",
    );
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).expect("read plan").expect("plan"))
        .expect("decode plan");
    assert!(plan.closed_world, "expected the closed-world target");
    let round = summary.get("rounds_run").and_then(Value::as_u64).expect("round count");
    let frozen = fs::read_to_string(store.root().join(format!("frozen-explain.{round}")))
        .expect("read frozen observers");
    assert!(frozen.lines().all(|line| line.starts_with("totals\t")), "unexpected freeze");
    let basis = BasisRoot::from_bytes(
        &fs::read(store.root().join(format!("basis.{round}"))).expect("read final basis"),
    )
    .expect("decode basis");
    let transform_files: Vec<_> = fs::read_dir(store.root().join("transforms"))
        .expect("read transform directory")
        .map(|entry| entry.expect("transform entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "trfm"))
        .collect();
    let [transform] = transform_files.as_slice() else { panic!("expected one transform") };
    let transform = Transform::from_bytes(&fs::read(transform).expect("read transform"))
        .expect("decode transform");
    let pins: BTreeSet<_> = PinsPart::from_bytes(
        &store.read_blob(&basis.pins).expect("read final pins").expect("pin blob"),
    )
    .expect("decode pins")
    .pins
    .into_iter()
    .collect();
    let survey = Survey {
        store: &store,
        plan: plan_id,
        observers: plan.observers.iter().map(|observer| observer.id).collect(),
    };
    let control = refold(&survey, &transform, &basis, &pins);
    assert_eq!(control.root_digest, basis.root_digest(), "control final basis");
    let expected: BTreeSet<_> = summary
        .get("sides")
        .and_then(|sides| sides.get("movers"))
        .and_then(Value::as_array)
        .expect("summary mover list")
        .iter()
        .map(|key| Digest::from_hex(key.as_str().expect("mover key string")).expect("mover key"))
        .collect();
    let original: BTreeSet<_> = control.mover_units.iter().copied().collect();
    assert_eq!(original, expected, "control mover identities");
    assert_eq!(original.len(), 1592, "control mover count");
    let removed: BTreeSet<_> = fs::read_to_string(roster)
        .expect("covered lookup-only pins")
        .lines()
        .map(|line| Digest::from_hex(line).expect("covered pin key"))
        .collect();
    assert_eq!(removed.len(), expected_keys, "covered pin population");
    assert!(removed.is_subset(&pins), "every removed key must be pinned");
    let remaining = pins.difference(&removed).copied().collect();
    let attempt = refold(&survey, &transform, &basis, &remaining);
    let projected: BTreeSet<_> = attempt.mover_units.into_iter().collect();
    let names: BTreeMap<_, _> = control.stay_why.iter().map(|why| (why.key, &why.name)).collect();
    let gained: BTreeSet<_> = projected.difference(&original).copied().collect();
    let direct = gained.intersection(&removed).count();
    let lost = original.difference(&projected).count();
    println!("control\t{}\t{}", original.len(), control.root_digest);
    println!("projected\t{}\t{lost}\t{direct}\t{}", projected.len(), gained.len() - direct);
    for key in gained {
        let kind = if removed.contains(&key) { "direct" } else { "downstream" };
        let name = names.get(&key).map_or("", |name| name.as_str());
        println!("gained\t{key}\t{kind}\t{name}");
    }
    for key in original.difference(&projected) {
        let why = attempt.stay_why.iter().find(|why| why.key == *key);
        println!("lost\t{key}\t{why:?}");
    }
}
