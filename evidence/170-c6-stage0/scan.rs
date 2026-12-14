use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_digest::{Detail, Input, ReadOnlyFiles, Relax, RelaxScope, RelaxTables};
use slip_exec::store::{Access, Store};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::migrate::{BasisRoot, FACT_KIND_ORDINARY_LOOKUP, FactBlob};
use slip_model::transform::Transform;
use slip_model::{
    Digest, Phase, Plan, Shard, Status,
    declared::Declared,
    keys::{KeyKind, RuleTable},
};

pub const PLAN: &str = "84754e0851be40b60377566ced860e26cbc0076e61534a1bad85ba1e56136c98";
pub const TRANSFORM: &str = "89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461";
const DECLARED: &str = "866ec7de8abf00aea1cdeca166aeca5a4ac1bb970a78cc87b87551a029e8de5b";

fn kind35<'a>(blobs: impl Iterator<Item = &'a FactBlob>) -> BTreeMap<Vec<u8>, BTreeSet<Vec<u8>>> {
    let mut rows = BTreeMap::<_, BTreeSet<_>>::new();
    for blob in blobs {
        for row in blob.rows.iter().filter(|row| row.kind == FACT_KIND_ORDINARY_LOOKUP) {
            rows.entry(blob.file.clone()).or_default().insert(row.payload.clone());
        }
    }
    rows
}

fn main() {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [store, declared, rest @ ..] = args.as_slice() else {
        panic!("usage: scan MIGRATE_STORE VERIFY_DECLARED [OBSERVER]");
    };
    let one = match rest {
        [] => None,
        [id] => Some(Digest::from_hex(id.to_str().unwrap()).unwrap()),
        _ => panic!("at most one observer"),
    };
    let store = Store::open(Path::new(store), Access::Shared).unwrap();
    let basis = BasisRoot::from_bytes(&fs::read(store.root().join("basis.7")).unwrap()).unwrap();
    let plan_id = Digest::from_hex(PLAN).unwrap();
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).unwrap()).unwrap();
    assert!(plan.closed_world && plan.observers.len() == 151 && basis.observers.len() == 151);
    let transform = Transform::from_bytes(
        &fs::read(store.root().join("transforms").join(format!("{TRANSFORM}.trfm"))).unwrap(),
    )
    .unwrap();
    let (declared, decl_id) = Declared::from_bytes_with_id(&fs::read(declared).unwrap()).unwrap();
    assert_eq!(decl_id.to_string(), DECLARED);
    let scope = RelaxScope {
        used_ns_rules: declared
            .rules()
            .rules()
            .iter()
            .filter(|r| r.kind == KeyKind::Namespace)
            .cloned()
            .collect(),
        ..RelaxScope::default()
    };
    assert!(!scope.used_ns_rules.is_empty());
    let mut checked_count = 0;
    for obs in &plan.observers {
        if one.is_some_and(|id| id != obs.id) {
            continue;
        }
        let stored = Shard::from_bytes(
            &store.read_shard(&plan_id, Phase::Map, 0, &obs.id).unwrap().unwrap(),
        )
        .unwrap();
        assert_eq!(stored.outcome.status, Status::Ok, "stored survey for {}", obs.id);
        let facts = stored.facts.expect("recorded survey facts");
        let original = facts
            .blobs
            .into_iter()
            .map(|id| FactBlob::from_bytes(&store.read_blob(&id).unwrap().unwrap()).unwrap())
            .collect::<Vec<_>>();
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        options.lookups = true;
        options.odr_uses = true;
        let (parsed, checked) = parse_observer_with(obs, Phase::Map, 0, options, |unit| {
            let path = |file| {
                if let Some(real) = unit.real_path(file) {
                    return real.to_vec();
                }
                let name = unit.sm().file_name(file);
                if name.starts_with('<') { name.as_bytes().to_vec() } else { Vec::new() }
            };
            let input = Input {
                ast: unit.ast(),
                sm: unit.sm(),
                subject_path: &path,
                inclusions: unit.inclusions(),
            };
            let files = ReadOnlyFiles::new(declared.files(), input.sm, &path);
            let empty = RuleTable::empty();
            let mut opts = slip_refactor::relocate::digest_options(&empty, &files);
            opts.detail = Detail::All;
            let admitted = slip_digest::probe_admitted(|| {
                slip_digest::digest_relaxed(
                    &input,
                    &opts,
                    &[],
                    Relax::for_pre(RelaxTables::from_unit(unit), &scope, &[])
                        .with_main(unit.private_main_file()),
                );
            });
            let own_files = ReadOnlyFiles::new(Some(&transform.ownership), input.sm, &path);
            let survey_rules = RuleTable::new(vec![basis.rule.to_key_rule()]).unwrap();
            let survey = slip_digest::digest(
                &input,
                &slip_refactor::relocate::digest_options(&survey_rules, &own_files),
            );
            let reports = slip_refactor::relocate::probe_ordinary(admitted, || {
                let fresh = slip_refactor::relocate::extract_facts_from_digest_with_selection(
                    unit,
                    &survey,
                    &basis.rule,
                    &transform.ownership,
                    &path,
                    true,
                )
                .expect("extract original survey");
                assert_eq!(
                    kind35(original.iter()),
                    kind35(fresh.blobs.values().map(|(blob, _)| blob)),
                    "kind-35 survey changed for {}",
                    obs.id
                );
            });
            reports
        })
        .unwrap();
        assert_eq!(parsed.outcome.status, Status::Ok, "reparse for {}", obs.id);
        if stored.inputs != parsed.inputs {
            let old = stored.inputs.unwrap_or_default().into_iter().collect::<BTreeSet<_>>();
            let new = parsed.inputs.unwrap_or_default().into_iter().collect::<BTreeSet<_>>();
            for row in old.difference(&new).take(20) {
                eprintln!("original only {row:?}");
            }
            for row in new.difference(&old).take(20) {
                eprintln!("replay only {row:?}");
            }
            panic!("input identities differed for {}", obs.id);
        }
        for row in checked.expect("checked survey") {
            if let Some(site) = row.strip_prefix("witness\t") {
                println!("witness\t{}\t{site}", obs.id);
            } else {
                println!("row\t{}\t{row}", obs.id);
            }
        }
        println!("checked\t{}", obs.id);
        checked_count += 1;
    }
    assert_eq!(checked_count, if one.is_some() { 1 } else { plan.observers.len() });
    println!("complete\t{}\t{checked_count}", basis.root_digest());
}
