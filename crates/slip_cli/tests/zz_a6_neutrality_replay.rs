//! Read the two never-entered-header gates in the exact retained command.
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::{env, fs};

use slip_exec::store::{Access, Store};
use slip_kiln::kiln::pp::{IncKind, IncOutcome, SkippedIncOperandKind, SkippedIncResolution};
use slip_kiln::kiln::source::Loc;
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Digest, Phase, Plan, Shard, Status, json};

#[test]
fn report_neutrality_refusals() {
    let root = PathBuf::from(env::var_os("SLIP_REPLAY_WP217").expect("retained run"));
    let prefix = env::var("SLIP_REPLAY_WP217_OBSERVER").unwrap_or_else(|_| "343e7f57".into());
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let plan_id = Digest::from_hex(summary.get("plan").unwrap().as_str().unwrap()).unwrap();
    let store = Store::open(&root.join("migrate-store"), Access::Shared).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let observers: Vec<_> =
        plan.observers.iter().filter(|o| o.id.to_string().starts_with(&prefix)).collect();
    let [observer] = observers.as_slice() else { panic!("one matching observer for {prefix}") };
    let original = store.read_shard(&plan_id, Phase::Map, 1, &observer.id).unwrap().unwrap();
    let original = Shard::from_bytes(&original).unwrap();
    let mut observer = (*observer).clone();
    if env::var_os("SLIP_REPLAY_WP217_RESOLVE_SKIPPED").is_some() {
        observer.command.argv.insert(1, b"-fkiln-pp-record-resolve-skipped".to_vec());
    }
    let mut options = ParseOptions::default();
    options.lookups = true;
    options.written = true;
    options.pp_record = true;
    options.odr_uses = true;
    println!("observer\t{}\t{}", observer.id, String::from_utf8_lossy(&observer.main.path));
    let start = std::time::Instant::now();
    let (replay, elapsed) = parse_observer_with(&observer, Phase::Map, 1, options, |unit| {
        let elapsed = start.elapsed();
        inspect(unit);
        elapsed
    })
    .unwrap();
    assert_eq!(original.inputs, replay.inputs, "the original inputs and resources must match");
    assert_eq!(replay.outcome.status, Status::Ok);
    println!("front_end_ns\t{}", elapsed.unwrap().as_nanos());
}

fn inspect(unit: &Unit<'_>) {
    let sm = unit.sm();
    let pp = unit.pp_record().unwrap();
    let location = |loc: Loc| sm.offset_of(loc).map(|(file, offset)| (sm.file_name(file), offset));
    let mut entered: BTreeSet<_> = pp.main_file().into_iter().collect();
    entered.extend(pp.prefix_main_files());
    let mut live = BTreeSet::new();
    for inc in pp.incs() {
        if let (Some(file), IncOutcome::Entered { .. }) = (inc.file, inc.outcome) {
            entered.insert(file);
        }
        if !matches!(inc.kind, IncKind::CommandLine | IncKind::HeaderImport) && inc.hash.is_file() {
            live.extend(location(inc.hash));
        }
    }
    for inc in pp.incs() {
        let missing = match inc.outcome {
            IncOutcome::Entered { .. } | IncOutcome::Embedded => false,
            IncOutcome::SkippedOnce | IncOutcome::SkippedGuard { .. } => {
                !inc.file.is_some_and(|file| entered.contains(&file))
            }
            _ => true,
        };
        if inc.kind != IncKind::Embed && missing {
            println!(
                "live-never-entered\t{:?}\t{}\t{:?}\t{:?}",
                location(inc.hash),
                inc.written,
                inc.outcome,
                inc.file.map(|file| sm.file_name(file))
            );
        }
    }
    for inc in pp.skipped_inclusions() {
        let entered_here = inc.operand_kind == SkippedIncOperandKind::HeaderName
            && matches!(inc.resolution, SkippedIncResolution::Found(file) if entered.contains(&file));
        let at = location(inc.hash);
        if inc.kind != IncKind::Embed
            && !entered_here
            && inc.hash.is_file()
            && at.is_some_and(|pos| live.contains(&pos))
        {
            println!(
                "skipped-live-elsewhere\t{at:?}\t{}\t{:?}\t{:?}",
                inc.written, inc.operand_kind, inc.resolution,
            );
        }
    }
    for name in
        ["Owner", "Pointer", "gsl", "nodiscard", "visibility", "UINT64_MAX", "__UINT64_MAX__"]
    {
        let answer = unit.external_macro_neutrality_with_a6(name);
        println!("neutrality\t{name}\t{:?}", answer.verdict);
        let symbols = unit.ast().symbols();
        for def in pp.defs().iter().filter(|def| symbols.as_str(def.def.name()) == name) {
            let text = sm.offset_of(def.hash).and_then(|(file, lo)| {
                let (end_file, hi) = sm.offset_of(def.end)?;
                (file == end_file).then(|| sm.text(file).get(lo as usize..hi as usize)).flatten()
            });
            println!("definition\t{name}\t{:?}\t{:?}\t{text:?}", def.source, location(def.hash));
        }
    }
}
