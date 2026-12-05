// Re-check 1 of WP-290 FR1: reviewer probes (not for merge).

fn zz290r1_run(fixture: &Fixture, steps: Vec<&'static str>, xtask: &Path, test_root: bool) -> (bool, String) {
    let mut env = ci::StepEnv::from_vars(wp281_fixture_vars(fixture), None, 4);
    if test_root {
        env.test_root = Some(fixture.path("scratch"));
    }
    env.probe_runner = Some(xtask.to_path_buf());
    let opts = Options { steps, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, fixture.root(), &ci::cargo(), xtask, &env, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

/// Q2: the `test` step's own build (a build script in A0, after the entry
/// probe) replaces the public `<target>/debug/xtask` with a program that is
/// not the checked one. Every `ci-run-test` must still be the checked copy.
#[test]
fn zz290r1_test_build_overwrite_keeps_the_checked_wrapper() {
    let fixture = wp290_reentry_fixture("zz290r1-build-overwrite");
    wp290_build_checked_entry(&fixture);
    let parent = fixture.path("target/debug/xtask");
    assert_eq!(wp290_profile_witness(&parent).trim(), WP290_CHECKED_ENTRY);
    let log = fixture.path("wrapper.log");
    fixture.write("public-xtask.sh", &format!("#!/bin/sh\necho \"PUBLIC $*\" >> '{}'\nexit 1\n", log.display()));
    let build = format!(
        r#"fn main() {{
    println!("cargo:rustc-env=PROFILE_OPT_LEVEL={{}}", std::env::var("OPT_LEVEL").unwrap());
    let public = std::path::Path::new({public:?});
    let tmp = public.with_file_name("xtask.zz290r1");
    std::fs::copy({src:?}, &tmp).unwrap();
    std::fs::set_permissions(&tmp, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755)).unwrap();
    std::fs::rename(&tmp, public).unwrap();
}}"#,
        public = parent.display().to_string(),
        src = fixture.path("public-xtask.sh").display().to_string(),
    );
    fixture.write("profile_fixture/build.rs", &build);
    let (ok, out) = zz290r1_run(&fixture, vec!["test"], &parent, true);
    let public = std::fs::read_to_string(&parent).unwrap_or_default();
    assert!(public.contains("PUBLIC"), "the build script did not replace the public path");
    let wrapper = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(!wrapper.contains("PUBLIC"), "the public path ran as the wrapper:\n{wrapper}\n{out}");
    assert!(ok && out.contains("test: running 1 binary") && out.contains("ci: ok"), "{out}");
    assert_eq!(wrapper.lines().count(), 2, "{wrapper}\n{out}");
    for line in wrapper.lines() {
        let (profile, path) = line.split_once(" from ").expect(line);
        assert_eq!(profile, WP290_CHECKED_ENTRY, "{line}");
        assert!(path.contains("/xtask-ci-out-"), "{line}");
    }
}

/// The same overwrite for the `kiln` step is not constructible in a small
/// fixture (KILN_CRATES); this checks the transform-only placement instead:
/// with a test root set and no test step, the copy goes under the test root.
#[test]
fn zz290r1_transform_only_copy_uses_the_test_root() {
    let fixture = wp290_reentry_fixture("zz290r1-transform-root");
    wp290_build_checked_entry(&fixture);
    let parent = fixture.path("target/debug/xtask");
    let (ok, out) = zz290r1_run(&fixture, vec!["transform"], &parent, true);
    assert!(ok && out.contains("ci: ok"), "{out}");
    let expect = format!("re-entered: --slip from {}/xtask-ci-out-", fixture.path("scratch").display());
    assert!(out.contains(&expect), "{out}");
}

/// Diagnostic ordering: a broken manifest under `--step test` without
/// CARGO_TARGET_DIR. What does the gate blame?
#[test]
fn zz290r1_broken_manifest_under_test_step() {
    let fixture = wp281_profile_fixture("zz290r1-broken-manifest");
    fixture.write("Cargo.toml", "[workspace\nmembers = [\n");
    let (ok, out) = zz290r1_run(&fixture, vec!["test"], Path::new(env!("CARGO_BIN_EXE_xtask")), true);
    assert!(!ok, "{out}");
    println!("---- broken manifest output ----\n{out}");
    assert!(!out.ends_with("ci: FAILED (xtask-reentry)\n"), "blamed on xtask-reentry:\n{out}");
}
