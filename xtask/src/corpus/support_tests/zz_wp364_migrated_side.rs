//! Review probe: the migrated side of `corpus support-tests` (copy, apply
//! a real `final.patch`, configure, `make -k`, run, compare) with a patch
//! the curve's own `corpus migrate llvm --keep` wrote. The real run of the
//! package never reached this half: its plan was refused.
//!
//! Needs the corpus. `ZZ_WP364_PATCH=<final.patch> ZZ_WP364_WORK=<abs dir>
//! cargo test -p xtask zz_wp364 -- --ignored --nocapture`

use super::*;

#[test]
#[ignore = "builds LLVM SupportTests twice; needs ZZ_WP364_PATCH and ZZ_WP364_WORK"]
fn zz_wp364_migrated_side_with_a_curve_patch() {
    let patch = PathBuf::from(std::env::var_os("ZZ_WP364_PATCH").expect("ZZ_WP364_PATCH"));
    let work = PathBuf::from(std::env::var_os("ZZ_WP364_WORK").expect("ZZ_WP364_WORK"));
    let repo = crate::repo_root();
    let corpora = rows::load(&repo).unwrap();
    let c = rows::find(&corpora, CORPUS).unwrap();
    let root = corpus::corpus_root(&repo, std::env::var_os("SLIP_CORPUS_DIR").as_deref()).unwrap();
    let shared = Layout::new(&root, &c.name);
    let path = std::env::var_os("PATH").unwrap();
    let tools = Tools::find(c, Some(&path)).unwrap();
    let jobs = Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref()).unwrap();
    eprintln!("jobs: {}", jobs.progress());
    fs::create_dir_all(&work).unwrap();
    let run = Run {
        corpus: c,
        shared,
        tools,
        jobs,
        path,
        work: work.clone(),
        test_timeout: Duration::from_mins(30),
    };
    let base = Side { name: "baseline", dir: work.join("baseline") };
    let migr = Side { name: "migrated", dir: work.join("migrated") };
    run.prepare(&base, None).unwrap();
    let closure = run.configure(&base).unwrap();
    eprintln!("closure: {} targets, {} units", closure.targets.len(), closure.units.len());
    let mut log: Vec<u8> = Vec::new();
    let (bb, bruns) = baseline(&run, &base, &closure, &mut log).unwrap();
    eprintln!("{}", String::from_utf8_lossy(&log));
    eprintln!("baseline build: {:?}", built_json(&bb));
    // The patch's run may still be going: wait for its summary (written last).
    let ready = patch.with_file_name("summary.json");
    let waited = Instant::now();
    while !ready.exists() {
        assert!(waited.elapsed() < Duration::from_hours(3), "no {}", ready.display());
        std::thread::sleep(Duration::from_secs(30));
    }
    eprintln!("patch: {} bytes", fs::metadata(&patch).map_or(0, |m| m.len()));
    run.prepare(&migr, Some(&patch)).unwrap();
    let mclosure = run.configure(&migr).unwrap();
    eprintln!(
        "migrated closure same: {}",
        mclosure.units == closure.units && mclosure.targets == closure.targets
    );
    let mb = run.build(&migr, &closure.units).unwrap();
    eprintln!("migrated build ok {} failures {}", mb.ok, mb.failures.len());
    let mut no_unit = 0;
    let mut no_error = 0;
    for (f, unit) in &mb.failures {
        no_unit += usize::from(unit.is_none());
        no_error += usize::from(f.first_error.is_none());
        eprintln!("FAIL {} | {:?} | {:?}", f.target, unit, f.first_error);
    }
    eprintln!("failures without a unit: {no_unit}; without an error line: {no_error}");
    let mrun = if mb.ok { Some(run.run_tests(&migr, &mclosure.binary, 1).unwrap()) } else { None };
    let empty = BTreeMap::new();
    let first = bruns.first().and_then(|r| r.tests.as_ref()).unwrap_or(&empty);
    let second = bruns.get(1).and_then(|r| r.tests.as_ref()).unwrap_or(&empty);
    let mtests = mrun.as_ref().and_then(|r| r.tests.as_ref()).unwrap_or(&empty);
    let cmp = compare(first, second, mtests);
    let failures: Vec<(String, Option<String>)> = mb
        .failures
        .iter()
        .map(|(f, unit)| (unit.clone().unwrap_or_else(|| f.target.clone()), f.first_error.clone()))
        .collect();
    let ran = mrun.as_ref().is_some_and(|r| r.tests.is_some());
    eprintln!("status: {}", run_status(true, true, &cmp, &failures, ran));
    eprintln!("SUMMARY {}", summary_line(&cmp, &failures, &mb.not_compiled, ran));
    fs::write(work.join("zz-summary.txt"), summary_line(&cmp, &failures, &mb.not_compiled, ran))
        .unwrap();
    reap_side(&run.tools.chmod, &base).unwrap();
    reap_side(&run.tools.chmod, &migr).unwrap();
}
