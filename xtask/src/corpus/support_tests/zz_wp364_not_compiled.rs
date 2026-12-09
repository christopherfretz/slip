//! Review probe (round 2): `not_compiled` on a real baseline build of
//! LLVM SupportTests. A clean build must list no unit; before the build
//! every closure unit is listed; with one object removed, exactly its unit
//! is listed. Also checks that every closure unit has a database entry.
//!
//! Needs the corpus. `ZZ_WP364_WORK=<abs dir>
//! cargo test -p xtask --lib zz_wp364_not_compiled -- --ignored --nocapture`

use super::*;

#[test]
#[ignore = "configures and builds LLVM SupportTests; needs ZZ_WP364_WORK"]
fn zz_wp364_not_compiled_on_a_real_build() {
    let work = PathBuf::from(std::env::var_os("ZZ_WP364_WORK").expect("ZZ_WP364_WORK"));
    let repo = crate::repo_root();
    let corpora = rows::load(&repo).unwrap();
    let c = rows::find(&corpora, CORPUS).unwrap();
    let root = corpus::corpus_root(&repo, std::env::var_os("SLIP_CORPUS_DIR").as_deref()).unwrap();
    let shared = Layout::new(&root, &c.name);
    let path = std::env::var_os("PATH").unwrap();
    let tools = Tools::find(c, Some(&path)).unwrap();
    let jobs = Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref()).unwrap();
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
    run.prepare(&base, None).unwrap();
    let closure = run.configure(&base).unwrap();
    let layout = base.layout();
    let objects = object_sources(&layout).unwrap();
    let no_entry = not_compiled(&objects, &closure.units, |_| true);
    let mut report = format!(
        "closure: {} targets, {} units; database objects under the source root: {}\n\
         closure units with no database entry: {} {:?}\n",
        closure.targets.len(),
        closure.units.len(),
        objects.len(),
        no_entry.len(),
        no_entry
    );
    let before =
        not_compiled(&objects, &closure.units, |o| object_path(&layout.build, o).is_file());
    report.push_str(&format!("not compiled before the build: {}\n", before.len()));
    let built = run.build(&base, &closure.units).unwrap();
    report.push_str(&format!(
        "build ok {} failures {} not_compiled {} {:?}\n",
        built.ok,
        built.failures.len(),
        built.not_compiled.len(),
        built.not_compiled
    ));
    let (gone_obj, gone_unit) = objects
        .iter()
        .find(|(_, u)| u.starts_with("llvm/unittests/Support/"))
        .map(|(o, u)| (o.clone(), u.clone()))
        .unwrap();
    fs::remove_file(object_path(&layout.build, &gone_obj)).unwrap();
    let after = not_compiled(&objects, &closure.units, |o| object_path(&layout.build, o).is_file());
    report.push_str(&format!("after removing {gone_obj}: {after:?}\n"));
    eprint!("{report}");
    fs::write(work.join("zz-not-compiled.txt"), &report).unwrap();
    reap_side(&run.tools.chmod, &base).unwrap();
    assert!(no_entry.is_empty());
    assert_eq!(before.len(), closure.units.len());
    assert!(built.ok);
    assert!(built.not_compiled.is_empty());
    assert_eq!(after, vec![gone_unit]);
}
