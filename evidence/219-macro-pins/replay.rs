use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_model::edits::{PinSite, Place, Reason};
use slip_model::editset::{Cause, EditSet};
use slip_model::hash::content_digest;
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

fn ledger_classes(store: &Store, round: u64) -> BTreeMap<Digest, BTreeSet<String>> {
    let ledger = fs::read_to_string(store.root().join(format!("pins-explain.{round}")))
        .expect("read pin explanations");
    ledger
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            if fields.next() != Some("pin") {
                return None;
            }
            let key = Digest::from_hex(fields.next().expect("ledger key")).expect("key");
            let classes = fields
                .nth(1)
                .expect("ledger classes")
                .strip_prefix("classes=")
                .expect("class prefix")
                .split(',')
                .map(str::to_owned)
                .collect();
            Some((key, classes))
        })
        .collect()
}

fn json_u64(value: &Value, field: &str) -> u64 {
    value.get(field).and_then(Value::as_u64).expect(field)
}

fn json_text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).expect(field)
}

fn site_path(path: &[u8]) -> String {
    let name = String::from_utf8_lossy(path);
    if let Some((_, relative)) = name.split_once("/llvm/src/llvm/") {
        return format!("$LLVM/{relative}");
    }
    name.into_owned()
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let (kept_path, partition) = match args.as_slice() {
        [kept] => (kept, None),
        [kept, partition] => (kept, Some(partition)),
        _ => panic!("usage: replay KEPT_RUN [GROUPS.tsv]"),
    };
    let kept = Path::new(kept_path);
    let summary = json::parse(&fs::read(kept.join("summary.json")).expect("summary"))
        .expect("decode summary");
    let store = Store::open(&kept.join("migrate-store"), Access::Shared).expect("open store");
    let plan_id = Digest::from_hex(json_text(&summary, "plan")).expect("valid plan id");
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).expect("read plan"))
        .expect("decode plan");
    assert!(plan.closed_world, "use the retained closed-world target");
    let transforms = fs::read_dir(store.root().join("transforms")).expect("read transforms");
    let candidates: Vec<_> = transforms
        .map(|entry| entry.expect("transform entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "trfm"))
        .collect();
    let [transform_path] = candidates.as_slice() else { panic!("expected one transform") };
    let transform = Transform::from_bytes(&fs::read(transform_path).expect("read transform"))
        .expect("decode transform");

    let last = json_u64(&summary, "rounds_run");
    let rounds: Vec<_> = (1..=last).map(|round| read_round(&store, round)).collect();
    let details = summary.get("rounds").and_then(Value::as_array).expect("round summaries");
    assert_eq!(rounds.len(), details.len());
    let (final_basis, final_pins) = rounds.last().expect("at least one planning round");
    let observers: Vec<_> = plan.observers.iter().map(|observer| observer.id).collect();
    let observer_set: BTreeSet<_> = observers.iter().copied().collect();
    for ((basis, _), detail) in rounds.iter().zip(details) {
        assert_eq!(basis.observers.iter().copied().collect::<BTreeSet<_>>(), observer_set);
        assert_eq!(content_digest(&basis.to_bytes()).to_string(), json_text(detail, "basis_id"));
    }
    let survey = Survey { store: &store, plan: plan_id, observers };
    let mut cohort = BTreeMap::<Digest, (u64, BTreeSet<&str>)>::new();
    let mut other = BTreeMap::<Digest, BTreeSet<String>>::new();
    for (i, pair) in rounds.windows(2).enumerate() {
        let [(basis, before), (_, after)] = pair else { unreachable!("round pair") };
        assert!(before.is_subset(after), "pins must accumulate");
        let newly_adopted: BTreeSet<_> = after.difference(before).copied().collect();
        let detail = &details[i];
        let round = i as u64 + 1;
        assert_eq!(json_u64(detail, "round"), round);
        assert_eq!(json_u64(detail, "pins_added") as usize, newly_adopted.len());
        let classes = ledger_classes(&store, round);
        for (key, labels) in &classes {
            if after.contains(key) {
                other
                    .entry(*key)
                    .or_default()
                    .extend(labels.iter().filter(|label| label.as_str() != "macro_body").cloned());
            }
        }
        if newly_adopted.is_empty() {
            continue;
        }
        let output = replay(&survey, &transform, basis, before);
        assert_eq!(output.root_digest, basis.root_digest(), "control round {round}");
        let mut witnesses = BTreeMap::<Digest, BTreeSet<&str>>::new();
        for (&cause, keys) in &output.macro_block_pins {
            let adopted: BTreeSet<_> = keys.intersection(&newly_adopted).copied().collect();
            if !adopted.is_empty() {
                println!("cause\t{round}\t{cause}\t{}", adopted.len());
            }
            for key in adopted {
                witnesses.entry(key).or_default().insert(cause);
            }
        }

        let edit_id = json_text(detail, "edit_set_id");
        let path = store.root().join("edits").join(format!("{edit_id}.edts"));
        let edits =
            EditSet::from_bytes(&fs::read(path).expect("read edit set")).expect("decode edit set");
        let mut admitted_claim_keys = BTreeSet::new();
        for refusal in &edits.refusals {
            if refusal.cause != Cause::SiteRefused || refusal.reason != Reason::MacroBody {
                continue;
            }
            let file = refusal.file.expect("macro refusal file");
            let keys = edits
                .pins_of(PinSite::Range(Place { file, lo: refusal.lo, hi: refusal.hi }))
                .unwrap_or_default();
            let file = &edits.files[file as usize];
            let path = site_path(&file.path);
            let (name, invocation) =
                refusal.macro_site.as_ref().map_or((String::new(), 0), |site| {
                    (String::from_utf8_lossy(&site.name).into_owned(), site.name_start)
                });
            let readers =
                refusal.first.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
            for key in keys.iter().filter(|key| newly_adopted.contains(key)) {
                if classes.get(key).is_some_and(|classes| classes.contains("macro_body")) {
                    admitted_claim_keys.insert(*key);
                    println!(
                        "site\t{round}\t{key}\t{path}\t{}\t{}\t{name}\t{invocation}\t{}\t{readers}\t{}",
                        refusal.lo,
                        refusal.hi,
                        refusal.observers,
                        refusal.display.as_deref().unwrap_or("")
                    );
                }
            }
        }
        let expected_claim_keys: BTreeSet<_> = classes
            .iter()
            .filter(|(key, classes)| newly_adopted.contains(key) && classes.contains("macro_body"))
            .map(|(key, _)| *key)
            .collect();
        assert_eq!(
            admitted_claim_keys, expected_claim_keys,
            "macro claim membership round {round}"
        );

        for (file, part) in &output.file_parts {
            for block in &part.blocks {
                for refusal in &block.refusals {
                    if refusal.kind != slip_model::migrate::BlockRefusalKind::MacroBody {
                        continue;
                    }
                    let shape = if refusal.lo == block.open_offset { "opening" } else { "member" };
                    for key in refusal.pins.iter().filter(|key| newly_adopted.contains(key)) {
                        println!(
                            "block\t{round}\t{key}\t{shape}\t{}\t{}\t{}",
                            site_path(file),
                            refusal.lo,
                            refusal.hi
                        );
                    }
                }
            }
        }
        for key in admitted_claim_keys {
            if !witnesses.contains_key(&key) {
                witnesses.insert(key, BTreeSet::from(["map_macro_body"]));
            }
        }
        for (key, causes) in witnesses {
            assert!(cohort.insert(key, (round, causes)).is_none(), "multiple first adoptions");
        }
        println!("round\t{round}\t{}\t{}", newly_adopted.len(), expected_claim_keys.len());
    }

    let control = replay(&survey, &transform, final_basis, final_pins);
    assert_eq!(control.root_digest, final_basis.root_digest(), "control final basis");
    let original_movers: BTreeSet<_> = control.mover_units.into_iter().collect();
    let side_lists = summary.get("sides").expect("summary side lists");
    let summary_movers: BTreeSet<_> = side_lists
        .get("movers")
        .and_then(Value::as_array)
        .expect("summary movers")
        .iter()
        .map(|key| Digest::from_hex(key.as_str().expect("mover key string")).expect("mover key"))
        .collect();
    assert_eq!(original_movers, summary_movers, "final mover keys");
    println!(
        "control\t{}\t{}\t{}\t{}",
        control.root_digest,
        original_movers.len(),
        control.stayer_units.len(),
        final_pins.len()
    );
    let names: BTreeMap<_, _> = control
        .stay_why
        .iter()
        .map(|why| (why.key, (why.name.as_str(), why.arm.as_str())))
        .collect();
    let mut groups = BTreeMap::<String, BTreeSet<Digest>>::new();
    for (key, (round, causes)) in &cohort {
        assert!(final_pins.contains(key), "adopted pin must survive");
        let (name, arm) = names.get(key).copied().unwrap_or_default();
        let cause = causes.iter().copied().collect::<Vec<_>>().join("+");
        let extra = other
            .get(key)
            .map(|labels| labels.iter().map(String::as_str).collect::<Vec<_>>().join("+"))
            .unwrap_or_default();
        println!("root\t{key}\t{round}\t{cause}\t{extra}\t{arm}\t{name}");
        groups.entry(cause).or_default().insert(*key);
    }
    if let Some(path) = partition {
        let mut assigned = BTreeSet::new();
        for row in fs::read_to_string(path).expect("read shape partition").lines() {
            let (key, group) = row.split_once('\t').expect("partition key and group");
            let key = Digest::from_hex(key).expect("partition key");
            assert!(cohort.contains_key(&key), "partition includes a non-cohort key");
            assert!(assigned.insert(key), "a key has two groups");
            assert!(group.starts_with("shape-"), "shape group identifier");
            groups.entry(group.into()).or_default().insert(key);
        }
        assert_eq!(assigned.len(), cohort.len(), "partition must cover every key");
    }
    groups.insert("all_macro".into(), cohort.keys().copied().collect());
    groups.insert(
        "all_exclusive_macro".into(),
        cohort
            .keys()
            .filter(|key| other.get(key).is_none_or(BTreeSet::is_empty))
            .copied()
            .collect(),
    );
    for (label, removed) in groups {
        let pins = final_pins.difference(&removed).copied().collect();
        let output = replay(&survey, &transform, final_basis, &pins);
        let movers: BTreeSet<_> = output.mover_units.into_iter().collect();
        let gain: BTreeSet<_> = movers.difference(&original_movers).copied().collect();
        let lost = original_movers.difference(&movers).count();
        let direct = gain.intersection(&removed).count();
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
