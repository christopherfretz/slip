//! Review probes for the rename coverage check (`spec/harness.md` §6.5):
//! the reasons the new `not_a_compile` allowance must not admit, and a
//! `not_a_compile` entry whose file lies outside `src/` (a link step or a
//! generated assembly file in the build tree).

use super::*;

// Every exclusion reason other than `not_a_compile` still stops coverage
// when unlisted. Today only unsupported_language, unsupported_compiler and
// malformed_entry are pinned by the WP-538 tests (unsupported_flag by the
// older `s6_5_coverage_excluded`); missing_file is pinned by none.
#[test]
fn zz_review376_every_other_reason_stops_coverage() {
    for (file, reason, name) in [
        ("gen.cpp", PlanReason::MissingFile, "missing_file"),
        ("odd.cpp", PlanReason::UnsupportedFlag, "unsupported_flag"),
    ] {
        let (ok, out, detail) =
            coverage_fixture(&format!("zz376-{name}"), &[(file, reason)], false, "");
        assert!(!ok, "{name}: {out}");
        assert!(out.contains(&format!("  excluded {file}: {name}\n")), "{out}");
        assert_eq!(detail, "1 database entry excluded beyond the expected 0, 0 not_a_compile");
        assert_eq!(checks(&out)[1], "check state: not run (an earlier check failed)");
    }
}

// A `not_a_compile` entry whose file is outside `src/` passes, is listed by
// its full path and is counted.
#[test]
fn zz_review376_not_a_compile_outside_src_passes_listed() {
    let f = Fixture::empty("zz376-outside");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let st = Store::open(&f.path("store"), Access::Exclusive).unwrap();
    let o = one_observer(&src, "a.cpp", 1);
    let obj = f.path("build/lib/fast.S");
    let excluded = vec![Excluded {
        configuration: 0,
        entry: 7,
        file: obj.display().to_string().into_bytes(),
        reason: PlanReason::NotACompile,
        detail: "input is not a source file".into(),
    }];
    let plan = st.publish_plan(&hand_plan(vec![o.clone()], excluded).to_bytes()).unwrap();
    let sh = ok_shard(o.id, 0).to_bytes();
    let sid = id(&sh);
    st.publish_shard(&plan, Phase::Map, 1, &o.id, &sh).unwrap();
    let job = Job {
        observer: o.id,
        attempt: 1,
        end: End::Completed,
        shard: Some(sid),
        verify: None,
        queued_ns: 0,
        wall_ns: 1,
        cpu_ns: 1,
        peak_rss: 1,
        estimate: 1,
    };
    let run_path = st
        .publish_run(&plan, Phase::Map, 1, STARTED, &hand_run(plan, vec![job]).to_bytes())
        .unwrap();
    drop(st);
    let loaded = xtask::perf::load(&run_path).unwrap();
    let (outcome, lines) = rename::check_coverage(&loaded, &src, &[], &[]);
    assert_eq!(outcome, rename::Outcome::Ok("1 of 1 observer ok, 1 not_a_compile".into()));
    assert_eq!(lines, [format!("  excluded {}: not_a_compile", obj.display())]);
}
