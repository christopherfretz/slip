//! Review probe (WP-482): the discover passes' placement evidence at the
//! head equals the evidence main's code path produced for the same unit.
//!
//! "main" below is a verbatim replica of the discover-mode work main ran
//! (main's parse options, the full digest + facts closure for the survey,
//! `plan_unit_with_census` for round >= 1), followed by `pass.evidence`.
//! The head side calls the head's own worker functions. Both publish to
//! their own directory and the published files are compared byte for byte.
//!
//! Inputs, from the environment (the test is a no-op without them):
//! `ZZ_STORE`  a kept `slip migrate run` store (observers, basis.N);
//! `ZZ_OWNED`, `ZZ_READONLY` colon-separated ownership paths;
//! `ZZ_FROM`, `ZZ_TO` the rule; `ZZ_LIMIT` how many observers; `ZZ_THREADS`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use slip_digest::map::with_input;
use slip_digest::ReadOnlyFiles;
use slip_model::keys::RuleTable;
use slip_exec::store::{Access, Store};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::migrate::{BasisRoot, MigrateRule};
use slip_model::transform::Ownership;
use slip_model::{Digest, Observer, Phase, Plan, Status};

use crate::migrate_run::placement::Pass;

fn list(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            out.insert(
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap_or_default(),
            );
        }
    }
    out
}

fn classify<'u>(unit: &'u slip_kiln::Unit<'_>) -> impl Fn(slip_kiln::kiln::source::FileId) -> Vec<u8> + 'u {
    move |file| {
        if let Some(real) = unit.real_path(file) {
            return real.to_vec();
        }
        let name = unit.sm().file_name(file);
        if name.starts_with('<') {
            return name.as_bytes().to_vec();
        }
        Vec::new()
    }
}

/// Main's round-0 survey in discover mode (9de50d5ac `map_shard_survey`):
/// main's options, the whole walk, then the evidence; errors of the walk
/// are dropped in discover mode, exactly as main returned before reading them.
fn main_survey_discover(
    observer: &Observer,
    round: u64,
    rule: &MigrateRule,
    ownership: &Ownership,
    dir: &Path,
    pass: &Pass,
) -> Result<Status, String> {
    let identity = |path: &[u8]| path.to_vec();
    let options = pass.options();
    let checks = pass.policy();
    let mut parse = ParseOptions::default();
    parse.placement = Some(&options);
    parse.resolve_skipped_includes = true;
    parse.placement_checks = checks.as_ref();
    parse.lookups = true;
    parse.written = true;
    parse.pp_record = true;
    parse.odr_uses = true;
    let (shard, ran) = parse_observer_with(observer, Phase::Map, round, parse, |unit| {
        let _walked = (unit.errors() == 0).then(|| {
            with_input(unit, &identity, |input| {
                let rules = RuleTable::new(vec![rule.to_key_rule()])
                    .map_err(|e| format!("rule table: {e}"))?;
                let cp = classify(unit);
                let ro = ReadOnlyFiles::new(Some(ownership), input.sm, &cp);
                let options = slip_refactor::relocate::digest_options(&rules, &ro);
                let digest_out = slip_digest::digest(input, &options);
                let _facts = slip_refactor::relocate::extract_facts_from_digest(
                    unit,
                    &digest_out,
                    rule,
                    ownership,
                    &cp,
                )?;
                Ok::<_, String>(())
            })
        });
        pass.evidence(unit)
    })?;
    if shard.outcome.status == Status::Ok
        && let Some(evidence) = ran
    {
        evidence.publish(dir, &observer.id)?;
    }
    Ok(shard.outcome.status)
}

/// Main's round >= 1 plan map in discover mode (9de50d5ac
/// `map_shard_migrate_plan`): main's options, `plan_unit_with_census` (the
/// facts were skipped when discovering), then the evidence.
#[allow(clippy::too_many_arguments)]
fn main_round_discover(
    observer: &Observer,
    round: u64,
    negatives: bool,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    store: &Store,
    dir: &Path,
    pass: &Pass,
) -> Result<Status, String> {
    let identity = |path: &[u8]| path.to_vec();
    let placement_options = pass.options();
    let placement_checks = pass.policy();
    let mut parse = ParseOptions::default();
    parse.placement = Some(&placement_options);
    parse.resolve_skipped_includes = true;
    parse.placement_checks = placement_checks.as_ref();
    parse.lookups = negatives;
    parse.written = true;
    parse.pp_record = true;
    parse.odr_uses = true;
    let loader = super::StoreBasisLoader(store);
    let (shard, ran) = parse_observer_with(observer, Phase::Map, round, parse, |unit| {
        let walked = (unit.errors() == 0).then(|| {
            with_input(unit, &identity, |_input| {
                let cp = classify(unit);
                slip_refactor::relocate::harness::plan_unit_with_census(
                    unit,
                    rule,
                    ownership,
                    Digest([0; 32]),
                    basis_root,
                    &loader,
                    &cp,
                    false,
                    false,
                )
                .map(drop)
            })?
        });
        (walked, pass.evidence(unit))
    })?;
    if let Some((walked, evidence)) = ran {
        if let Some(res) = walked {
            res?;
        }
        if shard.outcome.status == Status::Ok {
            evidence.publish(dir, &observer.id)?;
        }
    }
    Ok(shard.outcome.status)
}

fn paths(var: &str) -> Vec<Vec<u8>> {
    std::env::var(var)
        .unwrap_or_default()
        .split(':')
        .filter(|s| !s.is_empty())
        .map(|s| s.as_bytes().to_vec())
        .collect()
}

#[derive(Default)]
struct Tally {
    units: u64,
    same: u64,
    differ: Vec<String>,
    errors: Vec<String>,
    nonempty_main: u64,
}

#[test]
#[allow(clippy::too_many_lines)]
fn zz_review320_discover_evidence_equals_main() {
    let Ok(store_dir) = std::env::var("ZZ_STORE") else {
        eprintln!("ZZ_STORE unset: skipped");
        return;
    };
    assert_eq!(std::env::var("SLIP_HARNESS").as_deref(), Ok("1"), "run with SLIP_HARNESS=1");
    let store_dir = PathBuf::from(store_dir);
    let out_root = PathBuf::from(std::env::var("ZZ_OUT").expect("ZZ_OUT"));
    let rule = MigrateRule::parse(
        &std::env::var("ZZ_FROM").unwrap_or_else(|_| "llvm".into()),
        &std::env::var("ZZ_TO").unwrap_or_else(|_| "mason".into()),
    )
    .unwrap();
    let ownership =
        Ownership { owned: paths("ZZ_OWNED"), readonly: paths("ZZ_READONLY"), rebuilt: paths("ZZ_REBUILT") };
    let limit: usize = std::env::var("ZZ_LIMIT").ok().and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let threads: usize = std::env::var("ZZ_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let mode = std::env::var("ZZ_MODE").unwrap_or_else(|_| "survey".into());

    let store0 = Store::open(&store_dir, Access::Shared).unwrap();
    let store = &store0;
    let plan_id = Digest::from_hex(&std::env::var("ZZ_PLAN").expect("ZZ_PLAN")).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let only = std::env::var("ZZ_ONLY").unwrap_or_default();
    let observers: Vec<Observer> = plan
        .observers
        .iter()
        .filter(|o| only.is_empty() || only.split(':').any(|s| o.main.path.windows(s.len()).any(|w| w == s.as_bytes())))
        .take(limit)
        .cloned()
        .collect();
    drop(store0);
    let basis_root = (mode == "round").then(|| {
        BasisRoot::from_bytes(&std::fs::read(store_dir.join("basis.1")).expect("basis.1")).unwrap()
    });
    let names: BTreeSet<String> = std::env::var("ZZ_NAMES")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let passes = [Pass::Discover, Pass::Rediscover(names)];

    let next = std::sync::atomic::AtomicUsize::new(0);
    let tally = std::sync::Mutex::new(Tally::default());
    std::thread::scope(|s| {
        for t in 0..threads {
            let (observers, next, tally, out_root, rule, ownership, basis_root, passes, mode, store_dir) =
                (&observers, &next, &tally, &out_root, &rule, &ownership, &basis_root, &passes, &mode, &store_dir);
            s.spawn(move || {
                let store_own = Store::open(store_dir, Access::Shared).unwrap();
                let store = &store_own;
                let scratch = out_root.join(format!("t{t}"));
                std::fs::create_dir_all(&scratch).unwrap();
                let tstore = Store::open(&scratch.join("store"), Access::Exclusive).unwrap();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(o) = observers.get(i) else { break };
                    for (pi, pass) in passes.iter().enumerate() {
                        let hd = scratch.join(format!("h{i}-{pi}"));
                        let md = scratch.join(format!("m{i}-{pi}"));
                        std::fs::create_dir_all(&hd).unwrap();
                        std::fs::create_dir_all(&md).unwrap();
                        let round = (1u64 << 62) | if pi == 0 { 0 } else { 2 };
                        let (head, main) = if mode == "round" {
                            let br = basis_root.as_ref().unwrap();
                            let loader = super::StoreBasisLoader(store);
                            let h = super::map_migrate_plan_discover(
                                o, round, rule, ownership, br, &loader, Some(&hd), pass,
                            )
                            .map(|s| s.outcome.status);
                            let m = main_round_discover(o, round, false, rule, ownership, br, store, &md, pass);
                            (h, m)
                        } else {
                            let mut published = HashSet::new();
                            let h = super::map_shard_survey(
                                o,
                                round,
                                false,
                                rule,
                                (Digest([5; 32]), ownership),
                                Some((hd.as_path(), pass)),
                                &tstore,
                                &mut published,
                            )
                            .map(|s| s.outcome.status);
                            let m = main_survey_discover(o, round, rule, ownership, &md, pass);
                            (h, m)
                        };
                        let path = String::from_utf8_lossy(&o.main.path).into_owned();
                        let (hl, ml) = (list(&hd), list(&md));
                        let mut tl = tally.lock().unwrap();
                        tl.units += 1;
                        if ml.values().any(|b| b.len() > 80) {
                            tl.nonempty_main += 1;
                        }
                        match (&head, &main) {
                            (Ok(a), Ok(b)) if a == b && hl == ml => tl.same += 1,
                            (Ok(_), Ok(_)) => tl.differ.push(format!(
                                "{path} pass{pi}: head {:?} files {:?} / main {:?} files {:?}",
                                head,
                                hl.iter().map(|(k, v)| (k.clone(), v.len(), slip_model::hash::content_digest(v))).collect::<Vec<_>>(),
                                main,
                                ml.iter().map(|(k, v)| (k.clone(), v.len(), slip_model::hash::content_digest(v))).collect::<Vec<_>>(),
                            )),
                            _ => tl.errors.push(format!("{path} pass{pi}: head {head:?} main {main:?}")),
                        }
                        drop(tl);
                        let _ = std::fs::remove_dir_all(&hd);
                        let _ = std::fs::remove_dir_all(&md);
                    }
                }
            });
        }
    });
    let t = tally.into_inner().unwrap();
    eprintln!(
        "ZZ mode={mode} pass-units={} same={} differ={} errors={} main-evidence-nonempty={}",
        t.units,
        t.same,
        t.differ.len(),
        t.errors.len(),
        t.nonempty_main
    );
    for d in &t.differ {
        eprintln!("DIFF {d}");
    }
    for e in &t.errors {
        eprintln!("ERR {e}");
    }
    assert!(t.differ.is_empty() && t.errors.is_empty());
}
