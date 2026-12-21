//! `cargo xtask ci` host toolchain, preflight, and oracle identity tests
//! (WP-257, WP-278). Split from `xtask/tests/ci.rs` so `--step test` runs
//! toolchain/preflight checks in parallel with the rest of `ci` (WP-278 item 6).

#![cfg(unix)]

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::{
    FakeHost, fake_search_json, find_on_path_var, gate_lookup_var, host_kiln_clangxx,
    host_slip_exe, host_slip_toolchain_json, json_escape, make_fake_llvm_prefix, prepend_gate_path,
    real_host_step_env, replace_fixture_script, repo_root, run_preflight_cached_kiln,
    run_preflight_real_slip, run_real_preflight, run_steps_cached_kiln, run_steps_real_slip,
    write_fake_cargo, write_script,
};
use common::Fixture;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::ci::{self, Options};
use xtask::test_runner;

/// Flipped WP-246 FR3 H4 pin (`docs/wp/WP-257.md`, kills M1 & M2):
/// with a fake LLVM 22 prefix (matching `zz_review-246c-libcxx.sh`) first on
/// `PATH`, `ci::run --step preflight` queries the real `slip toolchain --json`,
/// records Kiln's LLVM 22 selection on the `host:` line, and FAILS preflight
/// naming BOTH Kiln's LLVM 22 selection and the `clang++-19` oracle's LLVM 19
/// selection (and both libc++ include bases).
#[test]
fn wp246_residue_host_libcxx_is_probed() {
    let f = Fixture::empty("wp257-fake-llvm22");
    let fake_llvm22 = make_fake_llvm_prefix(&f, "llvm-22", 22, "22.1.0");
    let fake_libcxx = fake_llvm22.join("include/c++/v1");

    let mut step_env = real_host_step_env();
    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let combined_path = std::env::join_paths(
        std::iter::once(fake_llvm22.join("bin")).chain(std::env::split_paths(&sys_path)),
    )
    .unwrap();
    step_env.set_gate_var("PATH", combined_path);

    let (ok, text) = run_preflight_real_slip(&f, &step_env);
    assert!(!ok, "fake LLVM 22 prefix on PATH MUST fail preflight:\n{text}");
    assert!(text.contains("preflight: FAILED\n"), "{text}");
    assert!(text.contains("ci: FAILED (preflight)\n"), "{text}");

    // `host:` line records Kiln's actual LLVM 22 selection, NOT a fixed `/usr/lib/llvm-19` path.
    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();
    assert_eq!(
        parsed.get("kiln.llvm_dir").map(String::as_str),
        Some(fake_llvm22.to_str().unwrap()),
        "{first}"
    );
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some("22"), "{first}");
    assert_eq!(
        parsed.get("kiln.libcxx").map(String::as_str),
        Some(fake_libcxx.to_str().unwrap()),
        "{first}"
    );
    assert_eq!(
        parsed.get("kiln.clangxx").map(String::as_str),
        Some(fake_llvm22.join("bin/clang++").to_str().unwrap()),
        "{first}"
    );

    // Failure names BOTH Kiln's LLVM 22 selection AND the clang++-19 oracle's
    // LLVM 19 selection, and tells the user what to do (N-4).
    assert!(
        text.contains("LLVM 22")
            && text.contains(&fake_llvm22.display().to_string())
            && text.contains("LLVM 19")
            && text.contains("clang++-19")
            && text.contains("put LLVM 19's bin directory first on PATH"),
        "preflight must name both LLVM selections and remediation:\n{text}"
    );
    assert!(
        text.contains(&fake_libcxx.display().to_string()),
        "preflight must name Kiln's libc++ include base:\n{text}"
    );

    // Pure major-only variant (kills M2 even when libc++ include base and
    // identity match): FakeHost where search lists, identity, and gcc match
    // the oracle, ONLY `llvm_major` is 22 instead of 19 -> MUST STILL FAIL!
    let host_m2 = FakeHost::complete("wp257-major-only-mismatch");
    let fake_llvm22_dir = host_m2.f.path("fake_llvm_22");
    std::fs::create_dir_all(&fake_llvm22_dir).unwrap();
    let fake_llvm22_dir = fake_llvm22_dir.canonicalize().unwrap();
    host_m2.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":22,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&fake_llvm22_dir.to_string_lossy()),
        json_escape(&host_m2.clangxx_path.to_string_lossy()),
        json_escape(&host_m2.libcxx_dir.to_string_lossy()),
        json_escape(&host_m2.libcxx_dir.to_string_lossy()),
        json_escape(&host_m2.gcc_dir.to_string_lossy()),
        json_escape(&host_m2.libstdcxx_dir.to_string_lossy()),
        json_escape(&host_m2.resource_dir.to_string_lossy()),
        host_m2.default_search_json(),
    ));
    let env_m2 = host_m2.step_env();
    let info_m2 =
        ci::probe_host_with_cargo(host_m2.f.root(), host_m2.fake_cargo.as_os_str(), &env_m2);
    let failures_m2 = ci::check_preflight(&info_m2, &env_m2);
    assert!(
        failures_m2.iter().any(|m| {
            m.contains("LLVM 22")
                && m.contains(&fake_llvm22_dir.display().to_string())
                && m.contains("LLVM 19")
        }),
        "major-only mismatch must fail preflight naming both LLVM selections: {failures_m2:?}"
    );
}

/// WP-257: with no fake prefix, `ci::run --step preflight` passes and every
/// `kiln.*` field parsed from the `host:` line equals what `slip toolchain --json`
/// prints verbatim in the same gate environment.
#[test]
fn wp257_host_line_matches_slip_toolchain_verbatim() {
    let step_env = real_host_step_env();
    let cargo = step_env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        &cargo,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        &step_env,
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(ok, "clean host preflight must pass:\n{text}");
    assert!(text.contains("preflight: ok ("), "{text}");
    assert!(text.contains("ci: ok\n"), "{text}");

    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();

    // Compare verbatim against direct `slip toolchain --json` in the same gate env.
    let tc = ci::parse_kiln_toolchain_json(host_slip_toolchain_json().as_bytes())
        .expect("parse direct JSON");

    assert_eq!(parsed.get("kiln").map(String::as_str), Some(tc.kiln_pin.as_str()));
    let expected_compat = tc.clang_compat.to_string();
    assert_eq!(parsed.get("kiln.clang_compat").map(String::as_str), Some(expected_compat.as_str()));
    assert_eq!(
        parsed.get("kiln.llvm_dir").map(String::as_str),
        Some(tc.llvm_dir.as_deref().and_then(Path::to_str).unwrap_or("none"))
    );
    let expected_major = tc.llvm_major.map_or_else(|| "none".to_owned(), |m| m.to_string());
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some(expected_major.as_str()));
    assert_eq!(
        parsed.get("kiln.libcxx").map(String::as_str),
        Some(tc.libcxx_include_base.as_deref().and_then(Path::to_str).unwrap_or("none"))
    );
    assert_eq!(
        parsed.get("kiln.gcc").map(String::as_str),
        Some(tc.gcc.as_ref().and_then(|g| g.path.to_str()).unwrap_or("none"))
    );
    assert_eq!(parsed.get("kiln.resource_dir").map(String::as_str), tc.resource_dir.to_str());
    assert_eq!(
        parsed.get("kiln.clangxx").map(String::as_str),
        Some(tc.clangxx.as_deref().and_then(Path::to_str).unwrap_or("none"))
    );
    assert!(
        tc.llvm_dir.is_some() && tc.llvm_major == Some(19) && tc.clangxx.is_some(),
        "real host must select LLVM 19 with clang++: {tc:?}"
    );
}

/// WP-257 variant (same major 19, DIFFERENT libc++ include base; kills M3):
/// a fake LLVM 19 prefix first on `PATH` with its own `include/c++/v1` gives
/// `llvm_major = 19` (matching `clang++-19`), yet preflight MUST STILL FAIL
/// because Kiln's `-stdlib=libc++` search list differs from `clang++-19`'s
/// (and identity also fires unless `bin/clang++` links to the real driver).
#[test]
fn wp257_fake_llvm19_different_libcxx_base_fails_preflight() {
    let f = Fixture::empty("wp257-fake-llvm19-libcxx");
    let fake_llvm19 = make_fake_llvm_prefix(&f, "llvm-19-alt", 19, "19.1.7");
    let fake_libcxx = fake_llvm19.join("include/c++/v1");

    let mut step_env = real_host_step_env();
    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let combined_path = std::env::join_paths(
        std::iter::once(fake_llvm19.join("bin")).chain(std::env::split_paths(&sys_path)),
    )
    .unwrap();
    step_env.set_gate_var("PATH", combined_path);

    let (ok, text) = run_preflight_real_slip(&f, &step_env);
    assert!(!ok, "different libc++ include base under major 19 MUST fail preflight:\n{text}");
    assert!(text.contains("preflight: FAILED\n"), "{text}");

    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some("19"), "{first}");
    assert_eq!(
        parsed.get("kiln.libcxx").map(String::as_str),
        Some(fake_libcxx.to_str().unwrap()),
        "{first}"
    );
    assert_eq!(
        parsed.get("kiln.clangxx").map(String::as_str),
        Some(fake_llvm19.join("bin/clang++").to_str().unwrap()),
        "{first}"
    );

    // Must NOT complain about LLVM major mismatch (both are 19), MUST report
    // both the identity mismatch and the `-stdlib=libc++` search-list mismatch.
    assert!(!text.contains("selected LLVM 19") || !text.contains("expected 19"), "{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln -stdlib=libc++ search list")
            && text.contains(&fake_libcxx.display().to_string())
            && text.contains("/include/c++/v1"),
        "preflight must report identity and -stdlib=libc++ search list mismatch:\n{text}"
    );
}

/// WP-257 variant (`KILN_RESOURCE_DIR`):
/// - When exported in the caller's environment, `StepEnv::from_vars` strips it
///   (noting it in `ci: note:`), so it does NOT alter `kiln.resource_dir` on
///   the `host:` line.
/// - When passed directly to `slip toolchain --json`, a valid resource dir IS
///   reflected verbatim in `resource_dir`, while an empty dir fails closed.
#[test]
fn wp257_kiln_resource_dir_stripped_in_gate_but_reflected_directly() {
    let f = Fixture::empty("wp257-res-dir");
    let real_tc = ci::parse_kiln_toolchain_json(host_slip_toolchain_json().as_bytes())
        .expect("host toolchain json");
    let custom_res = f.path("custom-kiln-res");
    std::fs::create_dir_all(&custom_res).unwrap();
    for entry in std::fs::read_dir(&real_tc.resource_dir).unwrap() {
        let entry = entry.unwrap();
        std::os::unix::fs::symlink(entry.path(), custom_res.join(entry.file_name())).unwrap();
    }
    let custom_res = custom_res.canonicalize().unwrap();

    // 1. Caller exports `KILN_RESOURCE_DIR` -> gate strips it & notes it.
    let mut caller_vars: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(k, _)| {
            k != std::ffi::OsStr::new("SLIP_BLESS")
                && k != std::ffi::OsStr::new("SLIP_CI_REQUIRE_NO_SKIPS")
                && k != std::ffi::OsStr::new("KILN_RESOURCE_DIR")
        })
        .collect();
    caller_vars.push((OsString::from("KILN_RESOURCE_DIR"), custom_res.as_os_str().to_os_string()));
    let gate_env = ci::StepEnv::from_vars(caller_vars, None, 4);
    assert!(
        gate_env.dropped_slip_kiln_vars.contains(&"KILN_RESOURCE_DIR".to_owned()),
        "KILN_RESOURCE_DIR must be dropped: {:?}",
        gate_env.dropped_slip_kiln_vars
    );

    let (ok, text) = run_preflight_real_slip(&f, &gate_env);
    assert!(ok, "gate preflight with caller KILN_RESOURCE_DIR must still pass:\n{text}");
    assert!(
        text.contains("ci: note: not in the gate environment:")
            && text.contains("KILN_RESOURCE_DIR"),
        "{text}"
    );
    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();
    assert_ne!(
        parsed.get("kiln.resource_dir").map(String::as_str),
        Some(custom_res.to_str().unwrap()),
        "caller KILN_RESOURCE_DIR must not leak into gate's kiln.resource_dir: {first}"
    );

    // 2. Passed directly to `slip toolchain --json` -> reflected verbatim.
    let direct = test_runner::command_with_env(host_slip_exe(), &gate_env.gate_env)
        .env("KILN_RESOURCE_DIR", &custom_res)
        .args(["toolchain", "--json"])
        .current_dir(repo_root())
        .output()
        .expect("run slip toolchain --json with KILN_RESOURCE_DIR");
    assert!(direct.status.success(), "{direct:?}");
    let tc = ci::parse_kiln_toolchain_json(&direct.stdout).expect("parse JSON");
    assert_eq!(tc.resource_dir, custom_res);
}

/// WP-257 variant (GCC / libstdc++):
/// - `KILN_DEFAULT_GCC` exported in caller env is stripped by gate env and noted.
/// - Missing `gcc`, empty `libstdcxx_include_dirs`, or GCC mismatch between
///   Kiln and `clang++-19` all fail preflight (never silent `ok`).
#[test]
fn wp257_gcc_and_libstdcxx_variants() {
    // 1. Caller-exported `KILN_DEFAULT_GCC` is stripped and noted.
    let env_gcc = ci::StepEnv::from_vars(
        [(OsString::from("KILN_DEFAULT_GCC"), OsString::from("/opt/gcc-16/bin/g++"))],
        None,
        4,
    );
    assert!(env_gcc.dropped_slip_kiln_vars.contains(&"KILN_DEFAULT_GCC".to_owned()));

    // 2. GCC present, but `libstdcxx_include_dirs` is empty -> preflight fails.
    let host_empty_stdcxx = FakeHost::complete("wp257-empty-libstdcxx");
    host_empty_stdcxx.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":[],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host_empty_stdcxx.llvm_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.clangxx_path.to_string_lossy()),
        json_escape(&host_empty_stdcxx.libcxx_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.libcxx_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.gcc_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.resource_dir.to_string_lossy()),
        host_empty_stdcxx.default_search_json(),
    ));
    let env1 = host_empty_stdcxx.step_env();
    let info1 = ci::probe_host_with_cargo(
        host_empty_stdcxx.f.root(),
        host_empty_stdcxx.fake_cargo.as_os_str(),
        &env1,
    );
    let f1 = ci::check_preflight(&info1, &env1);
    assert!(
        f1.iter().any(|m| m.contains("no libstdc++")),
        "empty libstdcxx_include_dirs must fail preflight: {f1:?}"
    );

    // 3. Kiln selects a DIFFERENT GCC installation than `clang++-19` -> preflight fails naming both.
    let host_mismatch = FakeHost::complete("wp257-gcc-mismatch");
    let other_gcc = host_mismatch.f.path("fake_gcc/aarch64-linux-gnu/13");
    std::fs::create_dir_all(&other_gcc).unwrap();
    let other_gcc = other_gcc.canonicalize().unwrap();
    host_mismatch.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"13"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host_mismatch.llvm_dir.to_string_lossy()),
        json_escape(&host_mismatch.clangxx_path.to_string_lossy()),
        json_escape(&host_mismatch.libcxx_dir.to_string_lossy()),
        json_escape(&host_mismatch.libcxx_dir.to_string_lossy()),
        json_escape(&other_gcc.to_string_lossy()),
        json_escape(&host_mismatch.libstdcxx_dir.to_string_lossy()),
        json_escape(&host_mismatch.resource_dir.to_string_lossy()),
        host_mismatch.default_search_json(),
    ));
    let env2 = host_mismatch.step_env();
    let info2 = ci::probe_host_with_cargo(
        host_mismatch.f.root(),
        host_mismatch.fake_cargo.as_os_str(),
        &env2,
    );
    let f2 = ci::check_preflight(&info2, &env2);
    assert!(
        f2.iter().any(|m| {
            m.contains("Kiln GCC installation")
                && m.contains(&other_gcc.display().to_string())
                && m.contains(&host_mismatch.gcc_dir.display().to_string())
        }),
        "GCC installation mismatch must fail preflight naming both: {f2:?}"
    );
}

/// WP-257 fail-closed test (kills M4): `slip toolchain --json` non-zero exit,
/// invalid JSON, non-object JSON, missing required fields, inconsistent
/// `llvm_dir`/`llvm_major` or `libcxx_include_base`/`libcxx_include_dirs`,
/// empty `resource_dir`, or `NotQueried` all fail preflight closed.
#[test]
fn wp257_slip_toolchain_failures_fail_closed() {
    // 1. Direct JSON parser rejects every malformed shape.
    for (tag, bad_json) in [
        ("empty", ""),
        ("invalid-json", "{bad"),
        ("array", "[]"),
        (
            "missing-kiln-pin",
            r#"{"target":"x86_64-unknown-linux-gnu","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "bad-kiln-pin",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"nothex!","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "zero-clang-compat",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":0,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "missing-clangxx",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "missing-libcxx",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":19,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "libcxx-base-without-dirs",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":"/usr/include/c++/v1","libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "missing-search",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res"}"#,
        ),
        (
            "missing-resource-dir",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":19,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"search":[]}"#,
        ),
        (
            "empty-resource-dir",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":19,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"","search":[]}"#,
        ),
        (
            "dir-without-major",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":null,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "major-without-dir",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":19,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
    ] {
        assert!(
            ci::parse_kiln_toolchain_json(bad_json.as_bytes()).is_err(),
            "{tag}: malformed JSON must fail closed"
        );
    }

    // 2, 3, 5, 6. Non-zero `slip toolchain`, malformed JSON, non-zero
    //             `cargo build -p slip_cli`, and missing `slip` bin artifact
    //             all fail preflight closed.
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    for (tag, extra_cfg, expect) in [
        ("exit1", "slip_toolchain_exit=1", "failed to query Kiln toolchain"),
        ("badjson", "slip_toolchain_stdout=not json at all\\n", "malformed toolchain JSON"),
        ("build-exit1", "slip_build_exit=1", "failed to query Kiln toolchain"),
        (
            "no-slip-bin",
            r#"slip_build_stdout={"reason":"build-finished","success":true}\n"#,
            "reported no `slip` executable",
        ),
    ] {
        let host = FakeHost::complete(&format!("wp257-tc-{tag}"));
        let cargo = write_fake_cargo(
            &host.f,
            &format!("bad_cargo_{tag}"),
            &format!("real_xtask={}\n{extra_cfg}\n", env!("CARGO_BIN_EXE_xtask")),
        );
        let env = host.step_env();
        let mut out = Vec::new();
        let ok = ci::run(
            &opts,
            host.f.root(),
            cargo.as_os_str(),
            Path::new("/nonexistent/xtask"),
            &env,
            &mut out,
        );
        let text = String::from_utf8(out).unwrap();
        assert!(!ok, "{tag}: must fail preflight closed:\n{text}");
        assert!(text.contains(expect), "{tag}: expected `{expect}` in:\n{text}");
        assert!(text.contains("kiln.llvm_dir=missing"), "{tag}: {text}");
    }

    // 4. `NotQueried` passed directly to `check_preflight` fails closed.
    let host_nq = FakeHost::complete("wp257-tc-notqueried");
    let env_nq = host_nq.step_env();
    let info_not_queried = ci::probe_host(host_nq.f.root(), &env_nq);
    let failures_nq = ci::check_preflight(&info_not_queried, &env_nq);
    assert!(
        failures_nq.iter().any(|m| m.contains("was not queried")),
        "NotQueried must fail preflight closed: {failures_nq:?}"
    );
}

/// WP-257 FR1 V-1 (probe R1, kills MR1): the `transform` / `clang-lint` oracle
/// runs `clang++-19` with no `-stdlib=` flag, so it uses clang's default C++
/// library; Kiln's default is libstdc++. A `clang++-19` wrapper that injects
/// `-stdlib=libc++` MUST fail preflight with BOTH the identity message AND the
/// default search-list difference naming both C++ include directory lists.
#[test]
fn wp257_oracle_default_stdlib_differs_from_kiln_fails_preflight() {
    let f = Fixture::empty("wp257-v1-default-stdlib");
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -stdlib=libc++ \"$@\"\n", real.display()),
    );
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight_cached_kiln(&f, &env);
    assert!(
        !ok,
        "oracle clang++-19 defaulting to libc++ while Kiln defaults to libstdc++ MUST fail:\n{text}"
    );
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln default search list")
            && text.contains("differs from clang oracle")
            && text.contains("/include/c++/v1")
            && text.contains("/include/c++/"),
        "preflight must report identity and both default search lists:\n{text}"
    );
}

/// WP-257 FR1 V-2 (probe R2, kills M8): when Kiln selects a GCC installation
/// and the `clang++-19` oracle reports none (`--gcc-toolchain=<empty dir>`),
/// preflight MUST fail closed with BOTH the identity message AND the GCC
/// mismatch message naming both sides.
#[test]
fn wp257_oracle_without_gcc_fails_preflight() {
    let f = Fixture::empty("wp257-v2-no-gcc");
    let nogcc = f.path("nogcc");
    std::fs::create_dir_all(&nogcc).unwrap();
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' --gcc-toolchain='{}' \"$@\"\n", real.display(), nogcc.display()),
    );
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight_cached_kiln(&f, &env);
    assert!(
        !ok,
        "Kiln having a GCC installation while oracle reports none MUST fail preflight:\n{text}"
    );
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln selected GCC installation")
            && text.contains("reported no GCC installation"),
        "preflight must report identity and GCC mismatch:\n{text}"
    );
}

/// WP-257 FR1 MF-1 (probe R3, kills M9): `slip toolchain --json` MUST run the
/// exact `slip` executable `transform` builds (from `cargo build -p slip_cli
/// --message-format=json-render-diagnostics` via `slip_from_cargo_messages`),
/// spawned directly in `gate_env` with NO `cargo run` and NO target runner.
///
/// 1. With fake LLVM 22 first on `PATH` and `CARGO_TARGET_<triple>_RUNNER`
///    exporting `KILN_LLVM_DIR=<real-llvm-19>`, `host:` MUST still report the
///    LLVM 22 that the directly-spawned `transform` `slip` selects and
///    preflight MUST fail naming both LLVM 22 and LLVM 19.
/// 2. When cargo reports `slip` at a custom artifact path (e.g.
///    `build.target-dir` / `build.target`), `probe_host_with_cargo` runs that
///    exact reported executable directly (not `$CARGO_TARGET_DIR/debug/slip`
///    and never through any configured target runner).
#[test]
fn wp257_host_line_names_what_the_transform_slip_selects() {
    // 1. Real host + fake LLVM 22 on PATH + runner pinning KILN_LLVM_DIR=real LLVM 19.
    let f = Fixture::empty("wp257-mf1-runner");
    let mut env = real_host_step_env();
    let path = gate_lookup_var(&env, "PATH").unwrap();
    let real_clang = std::fs::canonicalize(find_on_path_var(&path, "clang++-19")).unwrap();
    // `/usr/lib/llvm-19/bin/clang` -> `/usr/lib/llvm-19`.
    let real_llvm = real_clang.parent().and_then(Path::parent).unwrap().to_path_buf();

    let prefix = make_fake_llvm_prefix(&f, "llvm-22", 22, "22.1.0");
    prepend_gate_path(&mut env, &prefix.join("bin"));

    let runner = write_script(
        &f,
        "runner.sh",
        &format!("KILN_LLVM_DIR='{}'; export KILN_LLVM_DIR; exec \"$@\"\n", real_llvm.display()),
    );
    let triple = test_runner::target_triple_with_env(&env.gate_env).expect("triple");
    env.set_gate_var(test_runner::runner_env_var(&triple), runner.as_os_str());

    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "runner pinning KILN_LLVM_DIR=19 must not hide LLVM 22 from preflight:\n{text}");
    assert!(
        text.contains("LLVM 22") && text.contains("LLVM 19"),
        "preflight must report LLVM 22 vs LLVM 19:\n{text}"
    );
    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("host line").into_iter().collect();

    // Spawn the built `slip` directly in `env.gate_env` and compare against `host:`.
    let direct = test_runner::command_with_env(host_slip_exe(), &env.gate_env)
        .args(["toolchain", "--json"])
        .current_dir(repo_root())
        .output()
        .expect("run slip directly");
    assert!(direct.status.success(), "{direct:?}");
    let tc = ci::parse_kiln_toolchain_json(&direct.stdout).expect("json");
    assert_eq!(tc.llvm_dir.as_deref(), Some(prefix.as_path()), "direct slip sees fake LLVM 22");
    assert_eq!(
        parsed.get("kiln.llvm_dir").map(PathBuf::from).as_deref(),
        tc.llvm_dir.as_deref(),
        "host: line must name the LLVM the directly-spawned transform slip selects:\n{text}"
    );
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some("22"), "{text}");

    // 2. Custom artifact path reported by Cargo JSON (never derived from target dir)
    //    and a poisoning runner that must NEVER execute.
    let f2 = Fixture::empty("wp257-mf1-custom-artifact");
    let runner_marker = f2.path("runner-must-not-run");
    let poison_runner = write_script(
        &f2,
        "poison-runner.sh",
        &format!("echo ran > '{}'; exit 99\n", runner_marker.display()),
    );
    let custom_slip = write_script(
        &f2,
        "custom-target/nested/slip",
        r#"cat <<'EOF'
{"target":"x86_64-unknown-linux-gnu","kiln_pin":"abcdef012","clang_compat":22,"llvm_dir":"/opt/custom-llvm-19","llvm_major":19,"clangxx":"/opt/custom-llvm-19/bin/clang++","libcxx_include_base":"/opt/custom-llvm-19/include/c++/v1","libcxx_include_dirs":["/opt/custom-llvm-19/include/c++/v1"],"gcc":{"path":"/opt/gcc/14","triple":"x86_64-linux-gnu","version":"14"},"libstdcxx_include_dirs":["/opt/gcc/14/include"],"resource_dir":"/opt/custom-res","search":[]}
EOF
"#,
    );
    let fake_cargo =
        write_fake_cargo(&f2, "cargo", &format!("slip_bin={}\n", custom_slip.display()));
    let mut env2 = real_host_step_env();
    env2.set_gate_var(test_runner::runner_env_var(&triple), poison_runner.as_os_str());
    let info2 = ci::probe_host_with_cargo(f2.root(), fake_cargo.as_os_str(), &env2);
    assert!(
        !runner_marker.exists(),
        "target runner must NEVER execute for `slip toolchain --json`"
    );
    assert_eq!(
        info2.slip_exe.as_deref(),
        Some(custom_slip.as_path()),
        "HostInfo::slip_exe must record the exact executable reported by cargo"
    );
    let line2 = ci::format_host_line(&info2);
    let fields2: BTreeMap<String, String> =
        ci::parse_host_line(&line2).expect("host line").into_iter().collect();
    assert_eq!(fields2.get("kiln").map(String::as_str), Some("abcdef012"), "{line2}");
    assert_eq!(
        fields2.get("kiln.llvm_dir").map(String::as_str),
        Some("/opt/custom-llvm-19"),
        "{line2}"
    );
}

/// WP-257 FR1 SF-1 (probe R5, kills M6): `slip toolchain --json` printing valid
/// JSON on stdout AND exiting non-zero (e.g. exit 3) MUST fail preflight
/// closed, pinning the exit-status check independently of JSON parsing.
#[test]
fn wp257_valid_json_with_nonzero_exit_fails_preflight() {
    let f = Fixture::empty("wp257-sf1-json-nonzero");
    let env = real_host_step_env();
    let tc_file = f.path("tc.json");
    std::fs::write(&tc_file, host_slip_toolchain_json()).unwrap();
    let fake = write_fake_cargo(
        &f,
        "cargo",
        &format!("slip_toolchain_json={}\nslip_toolchain_exit=3\n", tc_file.display()),
    );
    let info = ci::probe_host_with_cargo(repo_root(), fake.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(
        failures.iter().any(|m| m.contains("failed to query Kiln toolchain")),
        "valid JSON with non-zero exit must fail preflight closed: {failures:?} / {info:?}"
    );
}

/// WP-257 FR1 confirmation (probe R4): a versioned `llvm-config-22` symlink
/// alone on `PATH` (Debian/apt.llvm.org naming) fails preflight naming both
/// LLVM selections and remediation guidance.
#[test]
fn wp257_versioned_llvm_config_22_fails_preflight() {
    let f = Fixture::empty("wp257-r4-llvm-config-22");
    let prefix = f.path("llvm-22");
    std::fs::create_dir_all(prefix.join("lib/clang/22")).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), "// fake\n").unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc", "clang++"] {
        let _ = write_script(&f, &format!("llvm-22/bin/{tool}"), "exit 0\n");
    }
    let _ = write_script(
        &f,
        "llvm-22/bin/llvm-config-22",
        &format!(
            "case \"$1\" in --version) echo 22.1.0;; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    let shim = f.path("shim");
    std::fs::create_dir_all(&shim).unwrap();
    std::os::unix::fs::symlink(prefix.join("bin/llvm-config-22"), shim.join("llvm-config-22"))
        .unwrap();
    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &shim);
    let (ok, text) = run_preflight_real_slip(&f, &env);
    assert!(!ok, "{text}");
    assert!(
        text.contains("LLVM 22")
            && text.contains("LLVM 19")
            && text.contains(&prefix.display().to_string())
            && text.contains("put LLVM 19's bin directory first on PATH"),
        "{text}"
    );
}

/// WP-257 FR1 N-2: preflight compares the WHOLE ordered `-stdlib=libc++`
/// directory list (including per-target `<base>/<triple>/c++/v1` dirs holding
/// `__config_site`), not just the last `c++/v1` base directory.
#[test]
fn wp257_per_target_libcxx_dir_mismatch_fails_preflight() {
    let host = FakeHost::complete("wp257-n2-per-target");
    let per_target = host.llvm_dir.join("include/aarch64-unknown-linux-gnu/c++/v1");
    std::fs::create_dir_all(&per_target).unwrap();
    let per_target = per_target.canonicalize().unwrap();
    // Kiln reports `[per_target, base]` in its `-stdlib=libc++` search list
    // while FakeHost's `clang++-19` reports only `[base]` -> same `libcxx_include_base`
    // and identity satisfied, different full list -> FAIL!
    let search_json = fake_search_json(
        &[host.libstdcxx_dir.as_path()],
        &[per_target.as_path(), host.libcxx_dir.as_path()],
        &[host.kiln_builtin_22.as_path(), host.kiln_builtin.as_path()],
        &[host.sys_dir.as_path()],
    );
    host.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}","{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host.llvm_dir.to_string_lossy()),
        json_escape(&host.clangxx_path.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&per_target.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.gcc_dir.to_string_lossy()),
        json_escape(&host.libstdcxx_dir.to_string_lossy()),
        json_escape(&host.resource_dir.to_string_lossy()),
        search_json,
    ));
    let env = host.step_env();
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(
        failures.iter().any(|m| {
            m.contains("Kiln -stdlib=libc++ search list")
                && m.contains(&per_target.display().to_string())
                && m.contains(&host.libcxx_dir.display().to_string())
        }),
        "per-target libc++ dir mismatch must fail preflight naming both lists: {failures:?}"
    );
}

/// WP-257 FR1 small items (`kiln=` from built `slip` + N-7 `kiln.clang_compat`):
/// when `slip toolchain --json` runs, `host:` takes `kiln=` and
/// `kiln.clang_compat=` directly from the built `slip`, ignoring both
/// `SLIP_KILN_PIN` and `kiln/.git/HEAD`.
#[test]
fn wp257_kiln_pin_and_clang_compat_come_from_built_slip() {
    let host = FakeHost::complete("wp257-kiln-pin-from-slip");
    // Put a DIFFERENT pin in `kiln/.git/HEAD` and in `SLIP_KILN_PIN`.
    host.f.write("kiln/.git/HEAD", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n");
    let mut env = host.step_env();
    env.set_gate_var("SLIP_KILN_PIN", "bbbbbbbbb");
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let line = ci::format_host_line(&info);
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(&line).expect("parse host line").into_iter().collect();
    assert_eq!(parsed.get("kiln").map(String::as_str), Some("7445c40de"), "{line}");
    assert_eq!(parsed.get("kiln.clang_compat").map(String::as_str), Some("22"), "{line}");
}

/// WP-257 FR1 bug-class variant probes across all 3 bug classes:
/// 1. Clang config file (`--config clang++.cfg`) setting `-stdlib=libc++` or `-isystem`.
/// 2. `CLANG_DEFAULT_CXX_STDLIB`-style wrapper defaulting to libc++ ONLY when no
///    `-stdlib=` flag is passed (explicit `-stdlib=libc++` and `-nostdinc++` unchanged).
/// 3. `CPLUS_INCLUDE_PATH`: stripped when exported in caller env (preflight passes),
///    caught fail-closed when injected inside a `clang++-19` wrapper.
/// 4. `[env]` in cargo config (`KILN_LLVM_DIR`, `KILN_DEFAULT_GCC`) caught by
///    `cargo-env` on `--step preflight`.
/// 5. `--sysroot=<empty>` in a `clang++-19` wrapper fails preflight.
#[test]
#[allow(clippy::too_many_lines, reason = "covers all 5 FR1 bug-class variant axes in one matrix")]
fn wp257_bug_class_variant_probes() {
    let real_clang = host_kiln_clangxx();

    // 1a. `--config` file setting `-stdlib=libc++` -> fails preflight (identity + default list).
    {
        let f = Fixture::empty("wp257-var-cfg-libcxx");
        let cfg = f.path("clang++.cfg");
        std::fs::write(&cfg, "-stdlib=libc++\n").unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!("exec '{}' --config '{}' \"$@\"\n", real_clang.display(), cfg.display()),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&f, &env);
        assert!(!ok, "--config -stdlib=libc++ must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 1b. `--config` file injecting `-isystem <extra>` -> fails closed (identity + list).
    {
        let f = Fixture::empty("wp257-var-cfg-isystem");
        let extra = f.path("extra_inc");
        std::fs::create_dir_all(&extra).unwrap();
        let cfg = f.path("clang++.cfg");
        std::fs::write(&cfg, format!("-isystem {}\n", extra.display())).unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!("exec '{}' --config '{}' \"$@\"\n", real_clang.display(), cfg.display()),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&f, &env);
        assert!(!ok, "--config -isystem must fail preflight closed:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 2. `CLANG_DEFAULT_CXX_STDLIB=libc++`-style wrapper (only injects `-stdlib=libc++`
    //    when no `-stdlib=` and no `-nostdinc++` is on the command line) -> fails (identity + list).
    {
        let f = Fixture::empty("wp257-var-default-stdlib-only");
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!(
                "has_flag=0\n\
                 for a in \"$@\"; do\n\
                   case \"$a\" in -stdlib=*|-nostdinc++) has_flag=1 ;; esac\n\
                 done\n\
                 if [ \"$has_flag\" = 0 ]; then\n\
                   exec '{}' -stdlib=libc++ \"$@\"\n\
                 fi\n\
                 exec '{}' \"$@\"\n",
                real_clang.display(),
                real_clang.display(),
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&f, &env);
        assert!(!ok, "default-only libc++ override must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 3a. `CPLUS_INCLUDE_PATH` in caller env -> stripped by gate env, preflight passes.
    {
        let f = Fixture::empty("wp257-var-cplus-caller");
        let extra = f.path("caller_inc");
        std::fs::create_dir_all(&extra).unwrap();
        let mut caller_vars: Vec<(OsString, OsString)> = std::env::vars_os()
            .filter(|(k, _)| {
                k != std::ffi::OsStr::new("SLIP_BLESS")
                    && k != std::ffi::OsStr::new("SLIP_CI_REQUIRE_NO_SKIPS")
                    && k != std::ffi::OsStr::new("CPLUS_INCLUDE_PATH")
            })
            .collect();
        caller_vars.push((OsString::from("CPLUS_INCLUDE_PATH"), extra.as_os_str().to_os_string()));
        let env = ci::StepEnv::from_vars(caller_vars, None, 4);
        let (ok, text) = run_preflight_real_slip(&f, &env);
        assert!(ok, "caller CPLUS_INCLUDE_PATH must be stripped by gate env:\n{text}");
    }

    // 3b. `CPLUS_INCLUDE_PATH` injected inside wrapper `clang++-19` -> fails closed (identity + list)!
    {
        let f = Fixture::empty("wp257-var-cplus-wrapper");
        let extra = f.path("wrapper_inc");
        std::fs::create_dir_all(&extra).unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!(
                "CPLUS_INCLUDE_PATH='{}' exec '{}' \"$@\"\n",
                extra.display(),
                real_clang.display()
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&f, &env);
        assert!(!ok, "wrapper-injected CPLUS_INCLUDE_PATH must fail preflight closed:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 4. `[env]` in cargo config (`KILN_LLVM_DIR`, `KILN_DEFAULT_GCC`) on
    //    `--step preflight` -> rejected by `cargo-env` before preflight runs.
    //    Uses a tiny isolated offline workspace with its own target directory so
    //    varying `[env]` never dirties the workspace's `CARGO_TARGET_DIR`.
    {
        let f = Fixture::empty("wp257-var-cargo-env");
        let repo = f.path("repo");
        let target_dir = f.path("target");
        let cargo_home = f.path("cargo_home");
        std::fs::create_dir_all(repo.join("xtask/src")).unwrap();
        std::fs::create_dir_all(&target_dir).unwrap();
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::write(
            repo.join("Cargo.toml"),
            "[workspace]\nmembers = [\"xtask\"]\nresolver = \"2\"\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("xtask/Cargo.toml"),
            "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        let real_xtask = env!("CARGO_BIN_EXE_xtask").replace('\\', "\\\\").replace('"', "\\\"");
        std::fs::write(
            repo.join("xtask/src/main.rs"),
            format!(
                "fn main() {{\n\
                     let status = std::process::Command::new(\"{real_xtask}\")\n\
                         .args(std::env::args_os().skip(1))\n\
                         .status()\n\
                         .expect(\"spawn real xtask\");\n\
                     std::process::exit(status.code().unwrap_or(1));\n\
                 }}\n"
            ),
        )
        .unwrap();
        for (var_name, var_val) in
            [("KILN_LLVM_DIR", "/opt/evil-llvm"), ("KILN_DEFAULT_GCC", "/opt/evil-gcc")]
        {
            std::fs::write(
                cargo_home.join("config.toml"),
                format!("[env]\n{var_name} = {{ value = \"{var_val}\", force = true }}\n"),
            )
            .unwrap();
            let mut env = real_host_step_env();
            env.set_gate_var("CARGO_HOME", cargo_home.as_os_str());
            env.set_gate_var("CARGO_TARGET_DIR", target_dir.as_os_str());
            env.cargo_target_dir = Some(target_dir.clone());
            let cargo = env.cargo();
            let opts =
                Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
            let mut out = Vec::new();
            let ok = ci::run(
                &opts,
                &repo,
                &cargo,
                Path::new(env!("CARGO_BIN_EXE_xtask")),
                &env,
                &mut out,
            );
            let text = String::from_utf8(out).unwrap();
            assert!(!ok, "[env] {var_name} must fail on --step preflight:\n{text}");
            assert!(
                text.contains(&format!("ci: cargo adds {var_name} "))
                    && text.contains("ci: FAILED (cargo-env)\n")
                    && !text.contains("==> preflight"),
                "{var_name}: expected cargo-env failure before preflight:\n{text}"
            );
        }
    }

    // 5. `--sysroot=<empty>` in wrapper `clang++-19` -> fails preflight (identity + list + GCC).
    {
        let f = Fixture::empty("wp257-var-sysroot");
        let empty_sysroot = f.path("empty_sysroot");
        std::fs::create_dir_all(&empty_sysroot).unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!(
                "exec '{}' --sysroot='{}' \"$@\"\n",
                real_clang.display(),
                empty_sysroot.display()
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&f, &env);
        assert!(!ok, "wrapper --sysroot=<empty> must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list")
                && text.contains("reported no GCC installation"),
            "wrapper --sysroot=<empty> must trip identity, search list, and GCC:\n{text}"
        );
    }
}

/// Builds a fake host (identity satisfied, builtin slot present) whose
/// `clang++-19` prints `default` + `oracle_builtin` + `oracle_sys` for default
/// `-v` and `oracle_lc` + `oracle_builtin` + `oracle_sys` for `-stdlib=libc++`,
/// while Kiln reports `kiln_libstdcxx` + `kiln_builtin` + `kiln_sys` and
/// `kiln_lc` + `kiln_builtin` + `kiln_sys`.
#[allow(clippy::too_many_arguments, reason = "explicit fake-host include list fixture")]
fn wp257_fake_include_list_failures(
    tag: &str,
    default: &[&Path],
    kiln_libstdcxx: &[&Path],
    libcxx_lists: Option<(&[&Path], &[&Path])>,
    sys_lists: Option<(&[&Path], &[&Path])>,
    quote_dirs: &[&Path],
    needle: &str,
) -> Vec<String> {
    let f = Fixture::empty(tag);
    let bin = f.path("bin");
    let llvm = f.path("llvm");
    let libcxx = llvm.join("include/c++/v1");
    let oracle_builtin = llvm.join("lib/clang/19/include");
    let gcc = f.path("gcc/aarch64-linux-gnu/14");
    let res = f.path("res");
    let kiln_builtin = res.join("include");
    let usr_inc = f.path("usr_inc");
    for d in [&bin, &libcxx, &oracle_builtin, &gcc, &kiln_builtin, &usr_inc] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(libcxx.join("ranges"), "//\n").unwrap();
    let llvm = llvm.canonicalize().unwrap();
    let libcxx = libcxx.canonicalize().unwrap();
    let oracle_builtin = oracle_builtin.canonicalize().unwrap();
    let gcc = gcc.canonicalize().unwrap();
    let res = res.canonicalize().unwrap();
    let kiln_builtin = kiln_builtin.canonicalize().unwrap();
    let usr_inc = usr_inc.canonicalize().unwrap();

    let list = |dirs: &[&Path]| {
        let mut s = String::new();
        for d in dirs {
            s.push(' ');
            s.push_str(&d.display().to_string());
            s.push_str("\\n");
        }
        s
    };
    let arr = |dirs: &[&Path]| {
        dirs.iter()
            .map(|d| format!("\"{}\"", json_escape(&d.to_string_lossy())))
            .collect::<Vec<_>>()
            .join(",")
    };
    let one_lc: [&Path; 1] = [libcxx.as_path()];
    let (oracle_lc, kiln_lc) = libcxx_lists.unwrap_or((&one_lc, &one_lc));
    let one_sys: [&Path; 1] = [usr_inc.as_path()];
    let (oracle_sys, kiln_sys) = sys_lists.unwrap_or((&one_sys, &one_sys));
    let kiln_base = kiln_lc.last().unwrap();
    let clangxx = write_script(
        &f,
        "bin/clang++-19",
        &format!(
            "is_lc=0; no_b=0\n\
             for a in \"$@\"; do\n\
               case \"$a\" in -stdlib=libc++) is_lc=1 ;; -nobuiltininc) no_b=1 ;; esac\n\
             done\n\
             printf 'Debian clang version 19.1.7 (fake)\\nSelected GCC installation: {g}\\nInstalledDir: {inst}\\n#include \"...\" search starts here:\\n{q}#include <...> search starts here:\\n' >&2\n\
             if [ \"$is_lc\" = 1 ]; then printf '{olc}' >&2; else printf '{d}' >&2; fi\n\
             if [ \"$no_b\" = 0 ]; then printf ' {ob}\\n' >&2; fi\n\
             printf '{osys}End of search list.\\n' >&2\n\
             exit 0\n",
            g = gcc.display(),
            inst = {
                std::fs::create_dir_all(f.path("bin")).unwrap();
                f.path("bin").canonicalize().unwrap().display().to_string()
            },
            q = list(quote_dirs),
            olc = list(oracle_lc),
            d = list(default),
            ob = oracle_builtin.display(),
            osys = list(oracle_sys),
        ),
    )
    .canonicalize()
    .unwrap();
    let search_json =
        fake_search_json(kiln_libstdcxx, kiln_lc, &[kiln_builtin.as_path()], kiln_sys);
    let json = format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{llvm}","llvm_major":19,"clangxx":"{cxx}","libcxx_include_base":"{lc}","libcxx_include_dirs":[{klc}],"gcc":{{"path":"{g}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":[{k}],"resource_dir":"{r}","search":{search}}}"#,
        llvm = json_escape(&llvm.to_string_lossy()),
        cxx = json_escape(&clangxx.to_string_lossy()),
        lc = json_escape(&kiln_base.to_string_lossy()),
        klc = arr(kiln_lc),
        g = json_escape(&gcc.to_string_lossy()),
        k = arr(kiln_libstdcxx),
        r = json_escape(&res.to_string_lossy()),
        search = search_json,
    );
    f.write("tc.json", &json);
    let cargo = write_fake_cargo(
        &f,
        "cargo",
        &format!("slip_toolchain_json={}\n", f.path("tc.json").display()),
    );
    let mut env = ci::StepEnv::isolated(Some(bin.as_os_str().to_os_string()));
    env.test_root = Some(f.root().to_path_buf());
    let info = ci::probe_host_with_cargo(f.root(), cargo.as_os_str(), &env);
    ci::check_preflight(&info, &env).into_iter().filter(|m| m.contains(needle)).collect()
}

/// WP-257 FR2 SF-2 (kills MC): the default C++ include directory list is
/// compared whole and in exact order — swapped order, an extra dir, or a
/// missing dir each fail preflight while the identical ordered list passes.
#[test]
fn wp257_default_cxx_list_is_compared_whole_and_in_order() {
    let base = Fixture::empty("wp257-sf2-default-dirs");
    let a = base.path("c++/14");
    let b = base.path("aarch64-linux-gnu/c++/14");
    let c = base.path("c++/14/backward");
    for d in [&a, &b, &c] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (a, b, c) =
        (a.canonicalize().unwrap(), b.canonicalize().unwrap(), c.canonicalize().unwrap());
    let run = |tag: &str, oracle: &[&Path], kiln: &[&Path]| {
        wp257_fake_include_list_failures(
            tag,
            oracle,
            kiln,
            None,
            None,
            &[],
            "Kiln default search list",
        )
    };
    let same = run("wp257-sf2-same", &[&a, &b, &c], &[&a, &b, &c]);
    assert!(same.is_empty(), "control: same default list must pass: {same:?}");
    let swapped = run("wp257-sf2-order", &[&b, &a, &c], &[&a, &b, &c]);
    assert!(!swapped.is_empty(), "swapped default C++ dir order must fail preflight");
    let extra = run("wp257-sf2-extra", &[&a, &b, &c], &[&a, &b]);
    assert!(!extra.is_empty(), "extra oracle default C++ dir must fail preflight");
    let missing = run("wp257-sf2-missing", &[&a, &b], &[&a, &b, &c]);
    assert!(!missing.is_empty(), "missing oracle default C++ dir must fail preflight");
}

/// WP-257 FR2 SF-2 (kills MD): the `-stdlib=libc++` include directory list is
/// compared in exact order (swapping the per-target dir and base fails).
#[test]
fn wp257_libcxx_list_is_compared_in_order() {
    let f = Fixture::empty("wp257-sf2-lcdirs");
    let pt = f.path("include/aarch64-unknown-linux-gnu/c++/v1");
    let base = f.path("include/c++/v1");
    std::fs::create_dir_all(&pt).unwrap();
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("ranges"), "//\n").unwrap();
    let (pt, base) = (pt.canonicalize().unwrap(), base.canonicalize().unwrap());
    let lstd = f.path("c++/14");
    std::fs::create_dir_all(&lstd).unwrap();
    let lstd = lstd.canonicalize().unwrap();
    let kiln: [&Path; 2] = [&pt, &base];
    let same = wp257_fake_include_list_failures(
        "wp257-sf2-lc-same",
        &[&lstd],
        &[&lstd],
        Some((&kiln, &kiln)),
        None,
        &[],
        "Kiln -stdlib=libc++ search list",
    );
    assert!(same.is_empty(), "control: same libc++ list must pass: {same:?}");
    let swapped: [&Path; 2] = [&base, &pt];
    let got = wp257_fake_include_list_failures(
        "wp257-sf2-lc-order",
        &[&lstd],
        &[&lstd],
        Some((&swapped, &kiln)),
        None,
        &[],
        "Kiln -stdlib=libc++ search list",
    );
    assert!(!got.is_empty(), "swapped libc++ dir order must fail preflight");
}

/// WP-257 FR2 SF-3 (kills ME): a `clang++-19` wrapper adding `-idirafter <dir>`
/// appends a directory to `<...>` AFTER the C++ standard library that Kiln does
/// not search; preflight MUST fail with BOTH the identity message AND the
/// default search-list difference naming the extra directory.
#[test]
fn wp257_oracle_idirafter_fails_preflight() {
    let f = Fixture::empty("wp257-sf3-idirafter");
    let extra = f.path("after");
    std::fs::create_dir_all(&extra).unwrap();
    let extra = extra.canonicalize().unwrap();
    std::fs::write(extra.join("only_in_oracle.h"), "int only_in_oracle;\n").unwrap();
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -idirafter '{}' \"$@\"\n", real.display(), extra.display()),
    );
    // Confirm the wrapper actually changes the oracle's verdict.
    f.write("t.cpp", "#include <only_in_oracle.h>\nint main() { return only_in_oracle; }\n");
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let ran = xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], f.root(), &tmp, None)
        .output()
        .unwrap();
    assert!(ran.status.success(), "wrapper oracle accepts the TU: {ran:?}");
    let plain = xtask::transform::oracles::clang_command(&real, &["t.cpp"], f.root(), &tmp, None)
        .output()
        .unwrap();
    assert!(!plain.status.success(), "plain clang rejects it");

    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight_cached_kiln(&f, &env);
    assert!(!ok, "oracle `-idirafter` directory not in Kiln must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln default search list")
            && text.contains(&extra.display().to_string()),
        "preflight must report identity, search list diff, and the extra dir:\n{text}"
    );
}

/// WP-257 FR2 SF-3 (kills MF): a `clang++-19` wrapper adding `-iquote <dir>`
/// populates `#include "..."` search directories that Kiln does not search;
/// preflight MUST fail with BOTH the identity message AND the quote-directory
/// message naming the directory.
#[test]
fn wp257_oracle_iquote_fails_preflight() {
    let f = Fixture::empty("wp257-sf3-iquote");
    let extra = f.path("quote");
    std::fs::create_dir_all(&extra).unwrap();
    let extra = extra.canonicalize().unwrap();
    std::fs::write(extra.join("q.h"), "int q;\n").unwrap();
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -iquote '{}' \"$@\"\n", real.display(), extra.display()),
    );
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight_cached_kiln(&f, &env);
    assert!(!ok, "oracle `-iquote` directory not in Kiln must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("quote directories")
            && text.contains(&extra.display().to_string()),
        "preflight must report identity and the non-empty quote search directory:\n{text}"
    );
}

/// WP-257 FR2 MF-2 (kills MG): any relative or empty `PATH` entry (`rel/bin`,
/// `.`, `::`, leading `:`, trailing `:`, empty `PATH=""`) makes Kiln's LLVM
/// selection depend on working directory (repo root vs each transform test
/// tree) and MUST fail preflight closed.
#[test]
fn wp257_relative_path_entry_fails_preflight() {
    let host = FakeHost::complete("wp257-mf2-relpath");
    let base_bin = host.bin_dir.to_string_lossy().into_owned();
    let cases = [
        ("relative-dir", format!("rel/bin:{base_bin}"), "rel/bin"),
        ("dot-dir", format!("{base_bin}:."), "."),
        ("empty-middle", format!("{base_bin}::/usr/bin"), "<empty>"),
        ("leading-colon", format!(":{base_bin}"), "<empty>"),
        ("trailing-colon", format!("{base_bin}:"), "<empty>"),
        ("all-empty", String::new(), "<empty>"),
    ];
    for (tag, bad_path, expect_entry) in cases {
        let mut env = host.step_env();
        env.set_gate_var("PATH", std::ffi::OsStr::new(&bad_path));
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        assert!(
            failures.iter().any(|m| {
                m.contains("PATH contains relative or empty entries") && m.contains(expect_entry)
            }),
            "{tag}: bad PATH `{bad_path}` must fail preflight naming `{expect_entry}`: {failures:?}"
        );
    }

    // Real-host end-to-end check: prepending a relative `rel/bin` entry fails
    // real preflight even when all host tools are otherwise valid.
    let mut real_env = real_host_step_env();
    let sys = gate_lookup_var(&real_env, "PATH").unwrap();
    let mut rel_path = OsString::from("rel/bin:");
    rel_path.push(&sys);
    real_env.set_gate_var("PATH", rel_path);
    let (ok, text) = run_preflight_real_slip(&host.f, &real_env);
    assert!(!ok, "relative PATH entry on real host must fail preflight:\n{text}");
    assert!(
        text.contains("PATH contains relative or empty entries") && text.contains("rel/bin"),
        "{text}"
    );
}

/// WP-257 FR2 variant probes across both bug classes ("a preflight claim no
/// test pins" and "the gate describes a toolchain other than the transform's"):
/// 1. Extra trailing/middle system dir in `<...>` fails preflight.
/// 2. Duplicate system dir in `<...>` fails preflight.
/// 3. Swapped C system dir order fails preflight.
/// 4. `-stdlib=libc++`-only `-idirafter` and `-iquote` fail preflight.
/// 5. Real wrapper `-I <dir>`, `-isystem <dir>`, and `CPATH=<dir>` fail
///    preflight; `C_INCLUDE_PATH=<dir>` is ignored by `clang++ -x c++` (C-only)
///    and passes.
#[test]
fn wp257_fr2_bug_class_variant_probes() {
    let base = Fixture::empty("wp257-fr2-variants");
    let s1 = base.path("sys1");
    let s2 = base.path("sys2");
    let s3 = base.path("sys3");
    let lstd = base.path("c++/14");
    for d in [&s1, &s2, &s3, &lstd] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (s1, s2, s3, lstd) = (
        s1.canonicalize().unwrap(),
        s2.canonicalize().unwrap(),
        s3.canonicalize().unwrap(),
        lstd.canonicalize().unwrap(),
    );

    // 1-3. Extra trailing, extra middle, duplicate, and swapped C system dirs
    //      in oracle `<...>` all fail preflight.
    let (p1, p2, p3) = (s1.as_path(), s2.as_path(), s3.as_path());
    for (tag, oracle_sys) in [
        ("trail", [p1, p2, p3].as_slice()),
        ("mid", [p1, p3, p2].as_slice()),
        ("dup", [p1, p2, p1].as_slice()),
        ("cswap", [p2, p1].as_slice()),
    ] {
        let fails = wp257_fake_include_list_failures(
            &format!("wp257-fr2-{tag}"),
            &[&lstd],
            &[&lstd],
            None,
            Some((oracle_sys, &[p1, p2])),
            &[],
            "Kiln default search list",
        );
        assert!(!fails.is_empty(), "{tag}: mismatched system include dirs must fail preflight");
    }

    // 4. Real-host wrapper variants: `-I`, `-isystem`, `CPATH`, `C_INCLUDE_PATH`,
    //    and libc++-only `-idirafter`/`-iquote` all fail preflight (D3 identity +
    //    search-list comparison where lists differ).
    let real_clang = host_kiln_clangxx();
    let extra = base.path("extra_hdr");
    std::fs::create_dir_all(&extra).unwrap();
    for (tag, body, expect_list_needle) in [
        (
            "dash-I",
            format!("exec '{}' -I '{}' \"$@\"\n", real_clang.display(), extra.display()),
            Some("Kiln default search list"),
        ),
        (
            "dash-isystem",
            format!("exec '{}' -isystem '{}' \"$@\"\n", real_clang.display(), extra.display()),
            Some("Kiln default search list"),
        ),
        (
            "cpath",
            format!("CPATH='{}' exec '{}' \"$@\"\n", extra.display(), real_clang.display()),
            Some("Kiln default search list"),
        ),
        (
            "c-include-path",
            format!(
                "C_INCLUDE_PATH='{}' exec '{}' \"$@\"\n",
                extra.display(),
                real_clang.display()
            ),
            None,
        ),
        (
            "libcxx-only-idirafter",
            format!(
                "for a in \"$@\"; do if [ \"$a\" = -stdlib=libc++ ]; then exec '{}' -idirafter '{}' \"$@\"; fi; done\nexec '{}' \"$@\"\n",
                real_clang.display(),
                extra.display(),
                real_clang.display()
            ),
            Some("Kiln -stdlib=libc++ search list"),
        ),
        (
            "libcxx-only-iquote",
            format!(
                "for a in \"$@\"; do if [ \"$a\" = -stdlib=libc++ ]; then exec '{}' -iquote '{}' \"$@\"; fi; done\nexec '{}' \"$@\"\n",
                real_clang.display(),
                extra.display(),
                real_clang.display()
            ),
            Some("quote directories"),
        ),
    ] {
        let vf = Fixture::empty(&format!("wp257-fr2-{tag}"));
        let _ = write_script(&vf, "bin/clang++-19", &body);
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &vf.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&vf, &env);
        assert!(!ok, "{tag}: wrapper must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM"),
            "{tag}: identity check must fire:\n{text}"
        );
        if let Some(needle) = expect_list_needle {
            assert!(text.contains(needle), "{tag}: expected `{needle}` in:\n{text}");
        }
    }
}

/// WP-257 FR3 (Design 257r §6, kills M-SLOT): a `clang++-19` wrapper adding
/// `-nobuiltininc` changes the oracle's verdict on `#include <stddef.h>`
/// (wrapper rejects, real accepts) and MUST fail preflight with BOTH the
/// identity message AND the builtin-slot message.
#[test]
fn wp257_oracle_nobuiltininc_fails_preflight() {
    let f = Fixture::empty("wp257-257r-nobuiltininc");
    let real = host_kiln_clangxx();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -nobuiltininc \"$@\"\n", real.display()),
    );
    f.write("t.cpp", "#include <stddef.h>\nint x = sizeof(size_t);\n");
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let real_out =
        xtask::transform::oracles::clang_command(&real, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(real_out.status.success(), "real clang++ accepts <stddef.h>: {real_out:?}");
    let wrap_out =
        xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(!wrap_out.status.success(), "nobuiltininc wrapper must reject <stddef.h>");

    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight_cached_kiln(&f, &env);
    assert!(!ok, "wrapper adding -nobuiltininc must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("empty builtin slot"),
        "preflight must report BOTH identity and empty builtin slot:\n{text}"
    );
}

/// WP-257 FR3 (Design 257r §6, kills M-ID): a `clang++-19` wrapper adding
/// `-resource-dir D` (with `D/include/only_in_res.h`) changes the oracle's
/// verdict (wrapper accepts `#include <only_in_res.h>`, real rejects), while
/// both sides' marked search lists still compare EQUAL (the moved resource
/// include dir sits in the single builtin slot). Preflight MUST fail with the
/// identity message ONLY.
#[test]
fn wp257_oracle_moved_resource_dir_fails_preflight() {
    let f = Fixture::empty("wp257-257r-moved-resdir");
    let real = host_kiln_clangxx();
    let fake_res = f.path("moved-res");
    let fake_res_inc = fake_res.join("include");
    std::fs::create_dir_all(&fake_res_inc).unwrap();
    std::fs::write(fake_res_inc.join("only_in_res.h"), "int from_moved_res = 7;\n").unwrap();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -resource-dir '{}' \"$@\"\n", real.display(), fake_res.display()),
    );
    f.write("t.cpp", "#include <only_in_res.h>\nint main() { return from_moved_res; }\n");
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let wrap_out =
        xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(wrap_out.status.success(), "moved -resource-dir wrapper accepts: {wrap_out:?}");
    let real_out =
        xtask::transform::oracles::clang_command(&real, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(!real_out.status.success(), "real clang++ rejects <only_in_res.h>");

    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight_cached_kiln(&f, &env);
    assert!(!ok, "moved -resource-dir wrapper must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM"),
        "identity check must fire:\n{text}"
    );
    // The marked search lists compare EQUAL because the moved `<D>/include` is
    // removed by `-nobuiltininc` at the exact same slot; identity is the ONLY
    // check catching this wrapper (kills M-ID).
    assert!(
        !text.contains("differs from clang oracle")
            && !text.contains("empty builtin slot")
            && !text.contains("quote directories")
            && !text.contains("search lists could not be probed"),
        "search lists must compare equal so identity is the sole check firing:\n{text}"
    );
}

/// WP-257 FR3 (Design 257r §6): a `clang++-19` wrapper setting a relative
/// `CPATH=zz_rel` (`zz_rel` absent from the repo root, present in a transform
/// test tree) changes the oracle's verdict in the test tree while changing no
/// search list at the repo root. Preflight MUST fail with the identity message.
#[test]
fn wp257_relative_cpath_entry_fails_preflight() {
    let f = Fixture::empty("wp257-257r-rel-cpath");
    let real = host_kiln_clangxx();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("CPATH=zz_rel exec '{}' \"$@\"\n", real.display()),
    );
    let tree = f.path("tree");
    std::fs::create_dir_all(tree.join("zz_rel")).unwrap();
    std::fs::write(tree.join("zz_rel/only_rel.h"), "int from_rel = 1;\n").unwrap();
    std::fs::write(tree.join("t.cpp"), "#include <only_rel.h>\nint main() { return from_rel; }\n")
        .unwrap();
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let wrap_out =
        xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], &tree, &tmp, None)
            .output()
            .unwrap();
    assert!(wrap_out.status.success(), "CPATH=zz_rel wrapper accepts in tree: {wrap_out:?}");
    let real_out = xtask::transform::oracles::clang_command(&real, &["t.cpp"], &tree, &tmp, None)
        .output()
        .unwrap();
    assert!(!real_out.status.success(), "real clang++ rejects <only_rel.h>");

    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight_cached_kiln(&f, &env);
    assert!(!ok, "wrapper exporting relative CPATH=zz_rel must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM"),
        "identity check must catch relative CPATH wrapper:\n{text}"
    );
}

/// WP-257 FR3 (Design 257r §6, kills M-ENV & M-CFG): with no wrapper and
/// `CPATH`, `CPLUS_INCLUDE_PATH`, `CCC_OVERRIDE_OPTIONS` exported in the
/// caller:
/// (a) a stand-in started by `oracles::clang_command` sees `TMPDIR` and
///     nothing else, and `--no-default-config` as its first argument;
/// (b) the real `clang++-19` through `clang_command` (and via direct `xtask
///     transform --clang-lint` with those variables exported in the caller)
///     rejects `#include <only_rel.h>` with `CPATH=zz_rel` and `zz_rel` present;
/// (c) with `--config-user-dir=<dir>` holding `clang++.cfg` defining a macro,
///     `clang_command`'s `--no-default-config` prevents the macro from being
///     defined (while omitting `--no-default-config` defines it).
#[test]
#[allow(clippy::too_many_lines, reason = "verifies D1 parts (a), (b), and (c) end-to-end")]
fn wp257_oracle_spawn_has_exact_environment() {
    let f = Fixture::empty("wp257-257r-exact-env");
    let real = host_kiln_clangxx();
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();

    // (a) Compiled stand-in started by `oracles::clang_command` sees ONLY `TMPDIR`
    //     and `--no-default-config` first (kills M-ENV & M-CFG).
    let dumps = f.path("dumps");
    std::fs::create_dir_all(&dumps).unwrap();
    let standin = write_fake_cargo(
        &f,
        "standin-clang",
        &format!("dump_env_seq={}|standin\n", dumps.display()),
    );
    let out_a =
        xtask::transform::oracles::clang_command(&standin, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(out_a.status.success(), "{out_a:?}");
    let seen_a = ci::parse_nul_env(&std::fs::read(dumps.join("standin-0.env")).unwrap()).unwrap();
    assert_eq!(
        seen_a.len(),
        1,
        "clang_command must clear caller env leaving ONLY TMPDIR, got: {seen_a:?}"
    );
    assert_eq!(
        seen_a.get(std::ffi::OsStr::new("TMPDIR")).map(PathBuf::from).as_deref(),
        Some(tmp.as_path()),
        "TMPDIR must be set to tmp: {seen_a:?}"
    );
    let raw_args = std::fs::read(dumps.join("standin-0.args")).unwrap();
    let argv: Vec<String> = raw_args
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    assert_eq!(
        argv.first().map(String::as_str),
        Some("--no-default-config"),
        "first arg of clang_command must be --no-default-config: {argv:?}"
    );

    // (b) Real `clang++-19` via direct `xtask transform --clang-lint` with
    //     `CPATH=zz_rel`, `CPLUS_INCLUDE_PATH=<abs>`, `C_INCLUDE_PATH=<abs>`,
    //     `CCC_OVERRIDE_OPTIONS="# +-E"` exported in the caller's environment
    //     still rejects `#include <only_rel.h>` even when `zz_rel/only_rel.h`
    //     exists inside the test tree!
    let ws = f.path("direct_ws");
    let area = ws.join("tests/transform/migrate/cpath_probe");
    std::fs::create_dir_all(area.join("pre/zz_rel")).unwrap();
    std::fs::create_dir_all(area.join("post/zz_rel")).unwrap();
    let abs_inc = f.path("abs_inc");
    std::fs::create_dir_all(&abs_inc).unwrap();
    std::fs::write(abs_inc.join("only_abs.h"), "int from_abs = 2;\n").unwrap();
    std::fs::write(area.join("pre/zz_rel/only_rel.h"), "int from_rel = 1;\n").unwrap();
    std::fs::write(area.join("post/zz_rel/only_rel.h"), "int from_rel = 1;\n").unwrap();
    std::fs::write(
        area.join("test.txt"),
        "spec: namespace-migration §5.1\nrun: migrate --from a --to b\nstate: verified\n",
    )
    .unwrap();
    std::fs::write(area.join("why.md"), "D1 env probe.\n").unwrap();
    std::fs::write(area.join("expect.txt"), "state verified\n").unwrap();
    std::fs::write(
        area.join("pre/a.cpp"),
        "#include <only_rel.h>\nnamespace a { int f() { return from_rel; } }\n",
    )
    .unwrap();
    std::fs::write(
        area.join("post/a.cpp"),
        "#include <only_rel.h>\nnamespace b { int f() { return from_rel; } }\n",
    )
    .unwrap();
    // Control: raw `clang++` WITH `CPATH=zz_rel` accepts `pre/a.cpp`.
    let ctrl_b = Command::new(&real)
        .args(["-fsyntax-only", "a.cpp"])
        .current_dir(area.join("pre"))
        .env("CPATH", "zz_rel")
        .output()
        .unwrap();
    assert!(ctrl_b.status.success(), "control: raw clang++ with CPATH=zz_rel accepts");
    // Direct `xtask transform --clang-lint` with CPATH/CPLUS_INCLUDE_PATH/C_INCLUDE_PATH/CCC_OVERRIDE_OPTIONS
    // MUST reject `pre/a.cpp` (cannot see `only_rel.h`, and `CCC_OVERRIDE_OPTIONS` does not turn off checking).
    let out_b = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["transform", "--clang-lint"])
        .current_dir(&ws)
        .env("CARGO_MANIFEST_DIR", ws.join("xtask"))
        .env("SLIP_CLANG", &real)
        .env("SLIP_TEST_ROOT", f.root())
        .env("CPATH", "zz_rel")
        .env("CPLUS_INCLUDE_PATH", &abs_inc)
        .env("C_INCLUDE_PATH", &abs_inc)
        .env("CCC_OVERRIDE_OPTIONS", "# +-E")
        .output()
        .unwrap();
    assert!(
        !out_b.status.success(),
        "direct xtask transform must reject <only_rel.h> despite caller CPATH/CCC_OVERRIDE_OPTIONS:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_b.stdout),
        String::from_utf8_lossy(&out_b.stderr)
    );
    let out_b_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out_b.stdout),
        String::from_utf8_lossy(&out_b.stderr)
    );
    assert!(
        out_b_text.contains("only_rel.h"),
        "expected missing header error for only_rel.h:\n{out_b_text}"
    );

    // (c) `--config-user-dir=<dir>` holding `clang++.cfg` defining `ZZ_CFG_MACRO`:
    //     with `clang_command` (`--no-default-config` first), the macro is NOT
    //     defined; without `--no-default-config` (control), it IS defined!
    let cfg_dir = f.path("user_cfg");
    std::fs::create_dir_all(&cfg_dir).unwrap();
    std::fs::write(cfg_dir.join("clang++.cfg"), "-DZZ_CFG_MACRO=1\n").unwrap();
    let cfg_src = f.path("cfg_check.cpp");
    std::fs::write(
        &cfg_src,
        "#ifdef ZZ_CFG_MACRO\n#error config file was read\n#endif\nint ok = 0;\n",
    )
    .unwrap();
    let cfg_flag = format!("--config-user-dir={}", cfg_dir.display());
    // Control: without `--no-default-config`, clang reads `clang++.cfg` and errors.
    let ctrl_c = Command::new(&real)
        .args([cfg_flag.as_str(), "-fsyntax-only", "cfg_check.cpp"])
        .current_dir(f.root())
        .output()
        .unwrap();
    assert!(
        !ctrl_c.status.success(),
        "control: clang++ without --no-default-config must read clang++.cfg"
    );
    // Through `clang_command`: `--no-default-config` comes first, so `ZZ_CFG_MACRO` is NOT defined!
    let out_c = xtask::transform::oracles::clang_command(
        &real,
        &[cfg_flag.as_str(), "cfg_check.cpp"],
        f.root(),
        &tmp,
        None,
    )
    .output()
    .unwrap();
    assert!(
        out_c.status.success(),
        "clang_command must suppress clang++.cfg via --no-default-config:\nstderr: {}",
        String::from_utf8_lossy(&out_c.stderr)
    );
}

/// WP-257 FR3 (Design 257r §6, kills M-SHAPE): a stand-in `clang++-19` records
/// EVERY preflight run; every single invocation MUST have `--no-default-config`
/// first, `-fsyntax-only`, and ONLY `TMPDIR` in its environment.
#[test]
fn wp257_preflight_probes_use_the_oracle_spawn() {
    let host = FakeHost::complete("wp257-257r-probe-shape");
    let dumps = host.f.path("probe_dumps");
    std::fs::create_dir_all(&dumps).unwrap();
    // Move original stub to `fake_bin/clang++-19.sh` and front `fake_bin/clang++-19`
    // with compiled `fake-cargo` recording exact pre-shell env + argv for every run!
    let orig_script = std::fs::read_to_string(host.f.path("fake_bin/clang++-19")).unwrap();
    std::fs::remove_file(host.f.path("fake_bin/clang++-19")).unwrap();
    let inner_body = orig_script
        .strip_prefix("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n")
        .expect("stub header");
    let inner = write_script(&host.f, "fake_bin/clang++-19.sh", inner_body);
    let standin = write_fake_cargo(
        &host.f,
        "fake_bin/clang++-19",
        &format!("dump_env_seq={}|preflight-oracle\nexec={}\n", dumps.display(), inner.display()),
    );
    let standin_real = standin.canonicalize().unwrap();
    // The stand-in is the compiled `fake-cargo` (its real file is in the
    // target directory): the clang it fronts reports that directory as
    // `InstalledDir:`, as a real driver reports its own (WP-283).
    let fake_bin_real = host.bin_dir.canonicalize().unwrap();
    let text = std::fs::read_to_string(&inner).unwrap();
    let from = format!("InstalledDir: %s\\n' '{}'", fake_bin_real.display());
    assert!(text.contains(&from), "the stub prints its InstalledDir: {text}");
    let to = format!("InstalledDir: %s\\n' '{}'", standin_real.parent().unwrap().display());
    std::fs::write(&inner, text.replace(&from, &to)).unwrap();
    host.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host.llvm_dir.to_string_lossy()),
        json_escape(&standin_real.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.gcc_dir.to_string_lossy()),
        json_escape(&host.libstdcxx_dir.to_string_lossy()),
        json_escape(&host.resource_dir.to_string_lossy()),
        host.default_search_json(),
    ));
    let mut env = host.step_env();
    env.set_gate_var("TERM", "xterm-must-not-reach-oracle");
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(failures.is_empty(), "stand-in preflight must pass: {failures:?}");

    let mut count = 0usize;
    for idx in 0.. {
        let ep = dumps.join(format!("preflight-oracle-{idx}.env"));
        if !ep.is_file() {
            break;
        }
        count += 1;
        let ap = dumps.join(format!("preflight-oracle-{idx}.args"));
        let seen = ci::parse_nul_env(&std::fs::read(&ep).unwrap()).unwrap();
        let raw_args = std::fs::read(&ap).unwrap();
        let argv: Vec<String> = raw_args
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        assert_eq!(
            argv.first().map(String::as_str),
            Some("--no-default-config"),
            "probe {idx} must pass --no-default-config first: {argv:?}"
        );
        assert!(
            argv.iter().any(|a| a == "-fsyntax-only"),
            "probe {idx} must pass -fsyntax-only: {argv:?}"
        );
        assert_eq!(
            seen.len(),
            1,
            "probe {idx} must receive ONLY TMPDIR in env, got {seen:?} (argv={argv:?})"
        );
        assert!(seen.contains_key(std::ffi::OsStr::new("TMPDIR")));
    }
    assert_eq!(count, 4, "preflight must run clang++-19 exactly 4 times (all via clang_command)");
}

/// WP-257 FR3 (Design 257r §6, kills M-SLOT, M-SLOT2, M-PURE): fake host with
/// identity satisfied tests every builtin-slot edge case:
/// - oracle has no builtin entry -> fail
/// - Kiln has no builtin entry -> fail
/// - slot before C++ directories -> fail
/// - slot after `/usr/local/include` -> fail
/// - slot last (after `/usr/include`) -> fail
/// - two separate builtin runs on one side -> fail
/// - `-nobuiltininc` list is a reordering (not a pure removal) -> fail
/// - Kiln's run of 2 vs oracle's run of 1 at the exact same slot -> pass!
#[test]
#[allow(clippy::too_many_lines, reason = "covers all 8 Design 257r §6 builtin-slot cases")]
fn wp257_builtin_slot_is_compared() {
    let f = Fixture::empty("wp257-257r-slot");
    let mk = |rel: &str| {
        let p = f.path(rel);
        std::fs::create_dir_all(&p).unwrap();
        p.canonicalize().unwrap()
    };
    let cxx = mk("inc/c++/14");
    let lc = mk("llvm/include/c++/v1");
    std::fs::write(lc.join("ranges"), "//\n").unwrap();
    let kb1 = mk("res/include-clang22");
    let kb2 = mk("res/include");
    let ob1 = mk("llvm/lib/clang/19/include");
    let ob2 = mk("llvm/lib/clang/19/extra-builtin");
    let local = mk("usr_local_inc");
    let usr = mk("usr_inc");

    let run_case = |tag: &str,
                    oracle_def_with: &[&Path],
                    oracle_def_without: &[&Path],
                    kiln_def_with: &[&Path],
                    kiln_def_without: &[&Path]|
     -> Vec<String> {
        let host = FakeHost::complete(tag);
        let fmt_lines = |dirs: &[&Path]| -> String {
            use std::fmt::Write as _;
            let mut s = String::new();
            for d in dirs {
                let _ = write!(s, " {}\\n", d.display());
            }
            s
        };
        let fmt_json = |dirs: &[&Path]| -> String {
            dirs.iter()
                .map(|d| format!("\"{}\"", json_escape(&d.to_string_lossy())))
                .collect::<Vec<_>>()
                .join(",")
        };
        let clangxx = replace_fixture_script(
            &host.f,
            "fake_bin/clang++-19",
            &format!(
                "is_lc=0; no_b=0\n\
                 for a in \"$@\"; do\n\
                   case \"$a\" in -stdlib=libc++) is_lc=1 ;; -nobuiltininc) no_b=1 ;; esac\n\
                 done\n\
                 printf 'Debian clang version 19.1.7 (fake)\\nSelected GCC installation: {g}\\nInstalledDir: {inst}\\n#include \"...\" search starts here:\\n#include <...> search starts here:\\n' >&2\n\
                 if [ \"$is_lc\" = 1 ]; then\n\
                   printf ' {lc}\\n' >&2\n\
                   if [ \"$no_b\" = 0 ]; then printf ' {ob1}\\n' >&2; fi\n\
                   printf ' {local}\\n {usr}\\n' >&2\n\
                 elif [ \"$no_b\" = 0 ]; then\n\
                   printf '{odw}' >&2\n\
                 else\n\
                   printf '{odwo}' >&2\n\
                 fi\n\
                 printf 'End of search list.\\n' >&2\n\
                 exit 0\n",
                g = host.gcc_dir.display(),
                inst = host.bin_dir.canonicalize().unwrap().display(),
                lc = lc.display(),
                ob1 = ob1.display(),
                local = local.display(),
                usr = usr.display(),
                odw = fmt_lines(oracle_def_with),
                odwo = fmt_lines(oracle_def_without),
            ),
        )
        .canonicalize()
        .unwrap();
        let search_json = format!(
            r#"[{{"flags":[],"quote":[],"angled":[{kdw}]}},{{"flags":["-nobuiltininc"],"quote":[],"angled":[{kdwo}]}},{{"flags":["-stdlib=libc++"],"quote":[],"angled":["{lc}","{kb1}","{kb2}","{local}","{usr}"]}},{{"flags":["-stdlib=libc++","-nobuiltininc"],"quote":[],"angled":["{lc}","{local}","{usr}"]}}]"#,
            kdw = fmt_json(kiln_def_with),
            kdwo = fmt_json(kiln_def_without),
            lc = json_escape(&lc.to_string_lossy()),
            kb1 = json_escape(&kb1.to_string_lossy()),
            kb2 = json_escape(&kb2.to_string_lossy()),
            local = json_escape(&local.to_string_lossy()),
            usr = json_escape(&usr.to_string_lossy()),
        );
        host.write_toolchain_json(&format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
            json_escape(&host.llvm_dir.to_string_lossy()),
            json_escape(&clangxx.to_string_lossy()),
            json_escape(&lc.to_string_lossy()),
            json_escape(&lc.to_string_lossy()),
            json_escape(&host.gcc_dir.to_string_lossy()),
            json_escape(&cxx.to_string_lossy()),
            json_escape(&host.resource_dir.to_string_lossy()),
            search_json,
        ));
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        ci::check_preflight(&info, &env)
    };

    let (cxx, kb1, kb2, ob1, ob2, local, usr) = (
        cxx.as_path(),
        kb1.as_path(),
        kb2.as_path(),
        ob1.as_path(),
        ob2.as_path(),
        local.as_path(),
        usr.as_path(),
    );

    // Passing case: Kiln's run of 2 vs oracle's run of 1 at the exact same slot!
    let pass = run_case(
        "wp257-slot-pass",
        &[cxx, ob1, local, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(pass.is_empty(), "Kiln 2-entry vs oracle 1-entry at same slot must pass: {pass:?}");

    // 1. Oracle has no builtin entry.
    let f1 = run_case(
        "wp257-slot-no-oracle",
        &[cxx, local, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f1.iter().any(|m| m.contains("empty builtin slot")), "{f1:?}");

    // 2. Kiln has no builtin entry.
    let f2 = run_case(
        "wp257-slot-no-kiln",
        &[cxx, ob1, local, usr],
        &[cxx, local, usr],
        &[cxx, local, usr],
        &[cxx, local, usr],
    );
    assert!(f2.iter().any(|m| m.contains("empty builtin slot")), "{f2:?}");

    // 3. Slot before C++ directories (kills M-SLOT2).
    let f3 = run_case(
        "wp257-slot-before-cxx",
        &[ob1, cxx, local, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f3.iter().any(|m| m.contains("Kiln default search list")), "{f3:?}");

    // 4. Slot after `/usr/local/include` (kills M-SLOT2).
    let f4 = run_case(
        "wp257-slot-after-local",
        &[cxx, local, ob1, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f4.iter().any(|m| m.contains("Kiln default search list")), "{f4:?}");

    // 5. Slot last (after `/usr/include`, kills M-SLOT2).
    let f5 = run_case(
        "wp257-slot-last",
        &[cxx, local, usr, ob1],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f5.iter().any(|m| m.contains("Kiln default search list")), "{f5:?}");

    // 6. Two separate builtin runs on one side.
    let f6 = run_case(
        "wp257-slot-two-runs",
        &[cxx, ob1, local, ob2, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f6.iter().any(|m| m.contains("single contiguous run")), "{f6:?}");

    // 7. `-nobuiltininc` list is a reordering and not a pure removal (kills M-PURE).
    let f7 = run_case(
        "wp257-slot-reordered",
        &[cxx, ob1, local, usr],
        &[cxx, usr, local],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f7.iter().any(|m| m.contains("not a pure removal")), "{f7:?}");
}

/// WP-257 FR3 (Design 257r §6, kills M-TABLE): fake host with identity
/// satisfied checks that `search` must hold the exact 4 probe flag sets in
/// order, `quote` must be empty on Kiln's side, and `clangxx: null` fails closed.
#[test]
fn wp257_search_table_is_exact() {
    let run_with = |tag: &str, clangxx_json: Option<String>, search_json: String| -> Vec<String> {
        let host = FakeHost::complete(tag);
        let cxx_field = clangxx_json.unwrap_or_else(|| {
            format!("\"{}\"", json_escape(&host.clangxx_path.to_string_lossy()))
        });
        host.write_toolchain_json(&format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":{cxx_field},"libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{search_json}}}"#,
            json_escape(&host.llvm_dir.to_string_lossy()),
            json_escape(&host.libcxx_dir.to_string_lossy()),
            json_escape(&host.libcxx_dir.to_string_lossy()),
            json_escape(&host.gcc_dir.to_string_lossy()),
            json_escape(&host.libstdcxx_dir.to_string_lossy()),
            json_escape(&host.resource_dir.to_string_lossy()),
        ));
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        ci::check_preflight(&info, &env)
    };

    let base_host = FakeHost::complete("wp257-table-base");
    let e0 = format!(
        r#"{{"flags":[],"quote":[],"angled":["{}","{}","{}"]}}"#,
        json_escape(&base_host.libstdcxx_dir.to_string_lossy()),
        json_escape(&base_host.kiln_builtin.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let e1 = format!(
        r#"{{"flags":["-nobuiltininc"],"quote":[],"angled":["{}","{}"]}}"#,
        json_escape(&base_host.libstdcxx_dir.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let e2 = format!(
        r#"{{"flags":["-stdlib=libc++"],"quote":[],"angled":["{}","{}","{}"]}}"#,
        json_escape(&base_host.libcxx_dir.to_string_lossy()),
        json_escape(&base_host.kiln_builtin.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let e3 = format!(
        r#"{{"flags":["-stdlib=libc++","-nobuiltininc"],"quote":[],"angled":["{}","{}"]}}"#,
        json_escape(&base_host.libcxx_dir.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let extra = format!(
        r#"{{"flags":["-nostdinc"],"quote":[],"angled":["{}"]}}"#,
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );

    // 1. Missing a flag set (only 3 entries).
    let f1 = run_with("wp257-table-missing", None, format!("[{e0},{e1},{e2}]"));
    assert!(f1.iter().any(|m| m.contains("Kiln search table")), "{f1:?}");

    // 2. One extra flag set (5 entries).
    let f2 = run_with("wp257-table-extra", None, format!("[{e0},{e1},{e2},{e3},{extra}]"));
    assert!(f2.iter().any(|m| m.contains("Kiln search table")), "{f2:?}");

    // 3. Wrong order (swapped entries 0 and 1).
    let f3 = run_with("wp257-table-order", None, format!("[{e1},{e0},{e2},{e3}]"));
    assert!(f3.iter().any(|m| m.contains("Kiln search table")), "{f3:?}");

    // 4. Non-empty `quote` on Kiln's side.
    let e0_quote = format!(
        r#"{{"flags":[],"quote":["/opt/kiln-quote"],"angled":["{}","{}","{}"]}}"#,
        json_escape(&base_host.libstdcxx_dir.to_string_lossy()),
        json_escape(&base_host.kiln_builtin.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let f4 = run_with("wp257-table-quote", None, format!("[{e0_quote},{e1},{e2},{e3}]"));
    assert!(f4.iter().any(|m| m.contains("quote directories")), "{f4:?}");

    // 5. `clangxx: null` fails closed.
    let f5 = run_with(
        "wp257-table-null-clangxx",
        Some("null".to_owned()),
        format!("[{e0},{e1},{e2},{e3}]"),
    );
    assert!(f5.iter().any(|m| m.contains("selected no LLVM installation")), "{f5:?}");
}

/// With the driver and other flag sets unchanged, a quote directory in
/// any single probe still fails preflight on either side of the comparison.
#[test]
fn wp278_each_search_probe_checks_quote_directories() {
    let host = FakeHost::complete("wp278-quote-by-probe");
    let env = host.step_env();
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let control = ci::check_preflight(&info, &env);
    assert!(control.is_empty(), "{control:?}");

    let quote = host.f.path("unexpected-quote");
    for kiln_side in [false, true] {
        for index in 0..4 {
            let mut case = info.clone();
            let reports = if kiln_side {
                let ci::KilnToolchainProbe::Ok(tc) = &mut case.kiln_toolchain else {
                    panic!("valid fixture must supply Kiln search reports");
                };
                &mut tc.search
            } else {
                case.oracle_search.as_mut().unwrap()
            };
            let report = &mut reports[index];
            report.quote.push(quote.clone());
            let flags = report.flags.clone();
            let side = if kiln_side { "Kiln" } else { "clang oracle" };
            let misses = ci::check_preflight(&case, &env);
            assert_eq!(misses.len(), 1, "{side} {flags:?}: {misses:?}");
            assert!(
                misses[0].contains(side)
                    && misses[0].contains(&format!("probe {flags:?}"))
                    && misses[0].contains("unexpected-quote"),
                "{side} {flags:?}: {misses:?}"
            );
        }
    }
}

/// WP-257 FR3 (Design 257r §6): fake host verifies host-label membership —
/// a `libcxx_include_dirs` entry absent from Kiln's `-stdlib=libc++` search
/// list fails preflight, and a `libstdcxx_include_dirs` entry absent from
/// Kiln's default search list fails preflight.
#[test]
fn wp257_host_labels_are_in_the_compared_lists() {
    // 1. `libcxx_include_dirs` entry absent from `-stdlib=libc++` search list.
    let host1 = FakeHost::complete("wp257-label-libcxx");
    let ghost_lc = host1.f.path("ghost_libcxx");
    std::fs::create_dir_all(&ghost_lc).unwrap();
    let ghost_lc = ghost_lc.canonicalize().unwrap();
    host1.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}","{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host1.llvm_dir.to_string_lossy()),
        json_escape(&host1.clangxx_path.to_string_lossy()),
        json_escape(&host1.libcxx_dir.to_string_lossy()),
        json_escape(&ghost_lc.to_string_lossy()),
        json_escape(&host1.libcxx_dir.to_string_lossy()),
        json_escape(&host1.gcc_dir.to_string_lossy()),
        json_escape(&host1.libstdcxx_dir.to_string_lossy()),
        json_escape(&host1.resource_dir.to_string_lossy()),
        host1.default_search_json(),
    ));
    let env1 = host1.step_env();
    let info1 = ci::probe_host_with_cargo(host1.f.root(), host1.fake_cargo.as_os_str(), &env1);
    let f1 = ci::check_preflight(&info1, &env1);
    assert!(
        f1.iter().any(|m| {
            m.contains("`libcxx_include_dirs` label") && m.contains(&ghost_lc.display().to_string())
        }),
        "missing libcxx label must fail preflight: {f1:?}"
    );

    // 2. `libstdcxx_include_dirs` entry absent from default search list.
    let host2 = FakeHost::complete("wp257-label-libstdcxx");
    let ghost_std = host2.f.path("ghost_libstdcxx");
    std::fs::create_dir_all(&ghost_std).unwrap();
    let ghost_std = ghost_std.canonicalize().unwrap();
    host2.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}","{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host2.llvm_dir.to_string_lossy()),
        json_escape(&host2.clangxx_path.to_string_lossy()),
        json_escape(&host2.libcxx_dir.to_string_lossy()),
        json_escape(&host2.libcxx_dir.to_string_lossy()),
        json_escape(&host2.gcc_dir.to_string_lossy()),
        json_escape(&ghost_std.to_string_lossy()),
        json_escape(&host2.libstdcxx_dir.to_string_lossy()),
        json_escape(&host2.resource_dir.to_string_lossy()),
        host2.default_search_json(),
    ));
    let env2 = host2.step_env();
    let info2 = ci::probe_host_with_cargo(host2.f.root(), host2.fake_cargo.as_os_str(), &env2);
    let f2 = ci::check_preflight(&info2, &env2);
    assert!(
        f2.iter().any(|m| {
            m.contains("`libstdcxx_include_dirs` label")
                && m.contains(&ghost_std.display().to_string())
        }),
        "missing libstdcxx label must fail preflight: {f2:?}"
    );
}

/// WP-257 FR3 (Option A ruling): when an LLVM prefix on `PATH` lacks `opt`,
/// real Kiln selects no LLVM (`llvm_dir: null`, `llvm_major: null`,
/// `clangxx: null`) and preflight fails naming what Kiln looked for
/// (`opt`, `llc`, `clang++`) and how to fix it (`llvm-19`).
#[test]
fn wp257_no_selected_llvm_fails_preflight_naming_the_tools() {
    let f = Fixture::empty("wp257-no-opt-llvm");
    let no_opt_llvm = f.path("llvm-19-no-opt");
    std::fs::create_dir_all(no_opt_llvm.join("lib/clang/19")).unwrap();
    std::fs::create_dir_all(no_opt_llvm.join("include/c++/v1")).unwrap();
    std::fs::write(no_opt_llvm.join("include/c++/v1/ranges"), "// fake\n").unwrap();
    let no_opt_llvm = no_opt_llvm.canonicalize().unwrap();
    // Has `llc`, `clang++`, `llvm-config`, but intentionally NO `opt`!
    for tool in ["llc", "clang++"] {
        let _ = write_script(&f, &format!("llvm-19-no-opt/bin/{tool}"), "exit 0\n");
    }
    let _ = write_script(
        &f,
        "llvm-19-no-opt/bin/llvm-config",
        &format!(
            "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
            no_opt_llvm.display()
        ),
    );

    // 1. Real `slip toolchain --json` pointed at an `opt`-less LLVM prefix
    //    via `KILN_LLVM_DIR` fails closed naming the missing `bin/opt`.
    let real_env = real_host_step_env();
    let out = test_runner::command_with_env(host_slip_exe(), &real_env.gate_env)
        .env("KILN_LLVM_DIR", &no_opt_llvm)
        .env("PATH", no_opt_llvm.join("bin"))
        .args(["toolchain", "--json"])
        .current_dir(repo_root())
        .output()
        .expect("run slip toolchain --json");
    assert!(!out.status.success(), "explicit opt-less KILN_LLVM_DIR must fail closed: {out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("bin/opt"), "expected missing bin/opt in stderr:\n{stderr}");

    // 2. When Kiln selects no LLVM (`llvm_dir: null`, `llvm_major: null`,
    //    `clangxx: null`, as on a host whose PATH LLVM lacks `opt` and has no
    //    `/usr/lib/llvm-19/bin/opt`), preflight fails naming `opt`, `llc`,
    //    `clang++`, and `llvm-19`.
    let host = FakeHost::complete("wp257-no-opt-preflight");
    host.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.gcc_dir.to_string_lossy()),
        json_escape(&host.libstdcxx_dir.to_string_lossy()),
        json_escape(&host.resource_dir.to_string_lossy()),
        host.default_search_json(),
    ));
    let env = host.step_env();
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(
        failures.iter().any(|m| {
            m.contains("selected no LLVM installation")
                && m.contains("opt")
                && m.contains("llc")
                && m.contains("clang++")
                && m.contains("llvm-19")
        }),
        "missing selected LLVM must name opt, llc, clang++, and llvm-19: {failures:#?}"
    );
}

/// WP-257 FR3 (Design 257r §6 variant probes): exercises every variant class
/// listed in Design 257r §6:
/// 1. Wrappers adding flags: `-nobuiltininc`, `-resource-dir`, `-D`, `-U`,
///    `-std=`, `-include`, `-imacros`, `-fms-extensions`, `--sysroot`,
///    `-isysroot`, `-ivfsoverlay`, `-working-directory`, `--config=<file>`.
/// 2. Wrappers setting env vars: relative `CPATH`, absolute `CPLUS_INCLUDE_PATH`,
///    `CCC_OVERRIDE_OPTIONS`.
/// 3. File identity: copy of real driver, hard link (on same fs), symlink to
///    another program (`clang-19`) -> ALL refused by identity; symlink to real
///    driver in another directory -> PASSES with unchanged verdicts!
/// 4. Kiln's side (`slip toolchain --json` direct): `KILN_RESOURCE_DIR` empty
///    dir (fails closed) and `predefines`-only dir (empty builtin run); fake
///    LLVM 19 prefix whose `bin/clang++` symlinks to real driver with different
///    `include/c++/v1` (identity passes, list fails) vs symlinked `include`
///    (passes!).
#[test]
#[allow(clippy::too_many_lines, reason = "covers the full Design 257r §6 variant probe matrix")]
fn wp257_fr3_design_257r_variant_probes() {
    let f = Fixture::empty("wp257-257r-variants");
    let real = host_kiln_clangxx();
    let real_tc = ci::parse_kiln_toolchain_json(host_slip_toolchain_json().as_bytes())
        .expect("host toolchain json");
    let real_llvm = real_tc.llvm_dir.as_ref().expect("host llvm_dir");

    // Helper files for flag wrappers.
    let hdr = f.path("inc.h");
    std::fs::write(&hdr, "#define ZZ_INC 1\n").unwrap();
    let cfg = f.path("extra.cfg");
    std::fs::write(&cfg, "-DZZ_CFG=1\n").unwrap();
    let res_d = f.path("res_d");
    std::fs::create_dir_all(res_d.join("include")).unwrap();
    let sr = f.path("empty_sr");
    std::fs::create_dir_all(&sr).unwrap();
    let wd = f.path("other_wd");
    std::fs::create_dir_all(&wd).unwrap();
    let vfs = f.path("vfs.yaml");
    std::fs::write(&vfs, "version: 0\nroots: []\n").unwrap();
    let abs_inc = f.path("abs_inc");
    std::fs::create_dir_all(&abs_inc).unwrap();

    // 1 & 2. Flag wrappers & env wrappers: EVERY ONE fails identity; list-changing
    //        ones ALSO fail list/builtin checks; non-list ones fail identity ONLY.
    let wrapper_cases: Vec<(&str, String, bool)> = vec![
        ("flag-nobuiltininc", format!("exec '{}' -nobuiltininc \"$@\"\n", real.display()), true),
        (
            "flag-resource-dir",
            format!("exec '{}' -resource-dir '{}' \"$@\"\n", real.display(), res_d.display()),
            false,
        ),
        ("flag-D", format!("exec '{}' -DZZ_D=1 \"$@\"\n", real.display()), false),
        ("flag-U", format!("exec '{}' -U__STDC__ \"$@\"\n", real.display()), false),
        ("flag-std", format!("exec '{}' -std=c++23 \"$@\"\n", real.display()), false),
        (
            "flag-include",
            format!("exec '{}' -include '{}' \"$@\"\n", real.display(), hdr.display()),
            false,
        ),
        (
            "flag-imacros",
            format!("exec '{}' -imacros '{}' \"$@\"\n", real.display(), hdr.display()),
            false,
        ),
        (
            "flag-fms-extensions",
            format!("exec '{}' -fms-extensions \"$@\"\n", real.display()),
            false,
        ),
        (
            "flag-sysroot",
            format!("exec '{}' --sysroot='{}' \"$@\"\n", real.display(), sr.display()),
            true,
        ),
        (
            "flag-isysroot",
            format!("exec '{}' -isysroot '{}' \"$@\"\n", real.display(), sr.display()),
            false,
        ),
        (
            "flag-ivfsoverlay",
            format!("exec '{}' -ivfsoverlay '{}' \"$@\"\n", real.display(), vfs.display()),
            false,
        ),
        (
            "flag-working-dir",
            format!("exec '{}' -working-directory '{}' \"$@\"\n", real.display(), wd.display()),
            false,
        ),
        (
            "flag-config",
            format!("exec '{}' --config='{}' \"$@\"\n", real.display(), cfg.display()),
            false,
        ),
        ("env-rel-cpath", format!("CPATH=zz_rel exec '{}' \"$@\"\n", real.display()), false),
        (
            "env-abs-cplus",
            format!(
                "CPLUS_INCLUDE_PATH='{}' exec '{}' \"$@\"\n",
                abs_inc.display(),
                real.display()
            ),
            true,
        ),
        (
            "env-ccc-override",
            format!("CCC_OVERRIDE_OPTIONS='# +-DZZ_CCC=1' exec '{}' \"$@\"\n", real.display()),
            false,
        ),
    ];

    for (tag, body, lists_also_fire) in wrapper_cases {
        let vf = Fixture::empty(&format!("wp257-v257r-{tag}"));
        let _ = write_script(&vf, "bin/clang++-19", &body);
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &vf.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&vf, &env);
        assert!(!ok, "{tag}: wrapper must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM"),
            "{tag}: identity must fire:\n{text}"
        );
        let list_fired = text.contains("differs from clang oracle")
            || text.contains("empty builtin slot")
            || text.contains("quote directories")
            || text.contains("search lists could not be probed");
        assert_eq!(
            list_fired, lists_also_fire,
            "{tag}: expected lists_also_fire={lists_also_fire}, got {list_fired}:\n{text}"
        );
    }

    // 3a. Copy of the real driver -> fails identity (different real path).
    {
        let vf = Fixture::empty("wp257-v257r-copy");
        let bin = vf.path("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let real_target = std::fs::canonicalize(&real).unwrap();
        common::copy_executable(&real_target, &bin.join("clang++-19")).unwrap();
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &bin);
        let (ok, text) = run_preflight_cached_kiln(&vf, &env);
        assert!(!ok, "copy of real driver must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM"),
            "copy must fail identity:\n{text}"
        );
    }

    // 3b. Hard link on same filesystem (using FakeHost so link is always same-fs) -> fails identity.
    {
        let host = FakeHost::complete("wp257-v257r-hardlink");
        let hl_dir = host.f.path("hl_bin");
        std::fs::create_dir_all(&hl_dir).unwrap();
        std::fs::hard_link(&host.clangxx_path, hl_dir.join("clang++-19")).unwrap();
        let mut env = host.step_env();
        prepend_gate_path(&mut env, &hl_dir);
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        assert!(
            failures.iter().any(|m| m.contains("is not the clang++ of Kiln's selected LLVM")),
            "hard link to driver in another dir must fail identity: {failures:?}"
        );
    }

    // 3c. Symlink to another program (`/usr/bin/true`) -> fails preflight (missing / broken probe).
    {
        let vf = Fixture::empty("wp257-v257r-other-prog");
        let bin = vf.path("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let other = write_script(
            &vf,
            "other_prog",
            "printf 'Debian clang version 19.1.7 (other)\\n' >&2\nexit 0\n",
        );
        std::os::unix::fs::symlink(&other, bin.join("clang++-19")).unwrap();
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &bin);
        let (ok, text) = run_preflight_cached_kiln(&vf, &env);
        assert!(!ok, "symlink to another program must fail preflight:\n{text}");
        assert!(text.contains("is not the clang++ of Kiln's selected LLVM"), "{text}");
    }

    // 3d. Symlink to the REAL driver in another directory -> PASSES preflight with unchanged verdicts!
    //     (Fresh directory `sym_bin`, NEVER opened for writing — §0 hygiene!)
    {
        let vf = Fixture::empty("wp257-v257r-real-symlink");
        let sym_bin = vf.path("sym_bin");
        std::fs::create_dir_all(&sym_bin).unwrap();
        let sym_pp = sym_bin.join("clang++-19");
        std::os::unix::fs::symlink(&real, &sym_pp).unwrap();
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &sym_bin);
        let (ok, text) = run_preflight_cached_kiln(&vf, &env);
        assert!(ok, "symlink to real driver in another dir must PASS preflight:\n{text}");
        // Unchanged verdicts through `clang_command`:
        let tmp = vf.path("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        vf.write("ok.cpp", "#include <stddef.h>\nint x = sizeof(size_t);\n");
        vf.write("bad.cpp", "int x = \"bad\";\n");
        assert!(
            xtask::transform::oracles::clang_command(&sym_pp, &["ok.cpp"], vf.root(), &tmp, None)
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(
            !xtask::transform::oracles::clang_command(&sym_pp, &["bad.cpp"], vf.root(), &tmp, None)
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    // 4a. Kiln's side: `KILN_RESOURCE_DIR` empty dir -> `slip toolchain --json` fails closed;
    //     `predefines`-only dir (no `include/` or `include-clang22/`) -> empty builtin run!
    {
        let real_env = real_host_step_env();
        let empty_res = f.path("empty_kiln_res");
        std::fs::create_dir_all(&empty_res).unwrap();
        let out_empty = test_runner::command_with_env(host_slip_exe(), &real_env.gate_env)
            .env("KILN_RESOURCE_DIR", &empty_res)
            .args(["toolchain", "--json"])
            .current_dir(repo_root())
            .output()
            .unwrap();
        assert!(
            !out_empty.status.success(),
            "empty KILN_RESOURCE_DIR (missing predefines) must fail closed: {out_empty:?}"
        );

        let predef_only = f.path("predef_only_res");
        std::fs::create_dir_all(&predef_only).unwrap();
        std::os::unix::fs::symlink(
            real_tc.resource_dir.join("predefines"),
            predef_only.join("predefines"),
        )
        .unwrap();
        let out_predef = test_runner::command_with_env(host_slip_exe(), &real_env.gate_env)
            .env("KILN_RESOURCE_DIR", &predef_only)
            .args(["toolchain", "--json"])
            .current_dir(repo_root())
            .output()
            .unwrap();
        assert!(out_predef.status.success(), "predefines-only resource dir runs: {out_predef:?}");
        let tc_predef = ci::parse_kiln_toolchain_json(&out_predef.stdout).expect("parse JSON");
        assert_eq!(
            tc_predef.search[0].angled, tc_predef.search[1].angled,
            "predefines-only KILN_RESOURCE_DIR must report empty builtin run: {:?}",
            tc_predef.search
        );
    }

    // 4b. Kiln's side: fake LLVM 19 prefix whose `bin/clang++` symlinks to the
    //     real driver (`host_kiln_clangxx()`):
    //     - with a DIFFERENT `include/c++/v1`: identity PASSES, list comparison FAILS!
    //     - with `include` symlinked to the real LLVM 19's `include`: preflight PASSES!
    for (tag, link_real_include) in [("alt-libcxx", false), ("real-libcxx-link", true)] {
        let vf = Fixture::empty(&format!("wp257-v257r-kiln-llvm19-{tag}"));
        let prefix = vf.path("llvm19");
        std::fs::create_dir_all(prefix.join("bin")).unwrap();
        std::fs::create_dir_all(prefix.join("lib/clang/19")).unwrap();
        if link_real_include {
            std::os::unix::fs::symlink(real_llvm.join("include"), prefix.join("include")).unwrap();
        } else {
            std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
            std::fs::write(prefix.join("include/c++/v1/ranges"), "// fake\n").unwrap();
        }
        let prefix = prefix.canonicalize().unwrap();
        for tool in ["opt", "llc"] {
            let _ = write_script(&vf, &format!("llvm19/bin/{tool}"), "exit 0\n");
        }
        // Symlink `bin/clang++` to real driver (fresh path, never written through!).
        std::os::unix::fs::symlink(&real, prefix.join("bin/clang++")).unwrap();
        let _ = write_script(
            &vf,
            "llvm19/bin/llvm-config",
            &format!(
                "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
                prefix.display()
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &prefix.join("bin"));
        let (ok, text) = run_preflight_real_slip(&vf, &env);
        if link_real_include {
            assert!(
                ok,
                "{tag}: fake LLVM 19 linking real clang++ & real include must PASS:\n{text}"
            );
        } else {
            assert!(!ok, "{tag}: different include/c++/v1 must FAIL list comparison:\n{text}");
            assert!(
                !text.contains("is not the clang++ of Kiln's selected LLVM")
                    && text.contains("Kiln -stdlib=libc++ search list"),
                "{tag}: identity must PASS and -stdlib=libc++ list comparison must FAIL:\n{text}"
            );
        }
    }
}

/// WP-278 FU-1 (kills M-FU1): `ci --step transform` run alone (without
/// `preflight`) MUST refuse an unidentified `clang++-19` wrapper (e.g. adding
/// `-DZZ_STEP_XF=1`) AND refuse a search-list mismatch, without ever spawning
/// the `transform` oracle.
#[test]
fn wp257_step_transform_alone_refuses_unidentified_oracle() {
    let real = host_kiln_clangxx();

    // 1. Wrapper first on PATH (`-DZZ_STEP_XF=1`): `ci --step transform` alone
    //    must fail with the identity error and never spawn `xtask transform`.
    let f = Fixture::empty("wp278-fu1-step-transform");
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -DZZ_STEP_XF=1 \"$@\"\n", real.display()),
    );
    let marker = f.path("xtask-must-not-run");
    let fake_xtask =
        write_script(&f, "fake-xtask", &format!("echo ran > '{}'\nexit 0\n", marker.display()));
    let tc_file = f.path("host_tc.json");
    std::fs::write(&tc_file, host_slip_toolchain_json()).unwrap();
    let fake_cargo = write_fake_cargo(
        &f,
        "fake_cargo",
        &format!(
            "real_xtask={}\nslip_toolchain_json={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            tc_file.display(),
        ),
    );
    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let opts = Options { steps: vec!["transform"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, repo_root(), fake_cargo.as_os_str(), &fake_xtask, &env, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert!(!ok, "--step transform alone must refuse unidentified wrapper:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("transform: FAILED")
            && text.contains("ci: FAILED (transform)"),
        "expected identity refusal for --step transform:\n{text}"
    );
    assert!(!marker.exists(), "unidentified oracle must never allow xtask transform to spawn");

    // 2. Variant: symlink to real driver inside a fake LLVM 19 prefix whose
    //    `include/c++/v1` differs (identity passes, search list fails) ->
    //    `--step transform` alone STILL refuses without spawning `xtask`.
    let g = Fixture::empty("wp278-fu1-step-transform-list");
    let prefix = g.path("llvm19");
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::create_dir_all(prefix.join("lib/clang/19")).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), "// alt\n").unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc"] {
        let _ = write_script(&g, &format!("llvm19/bin/{tool}"), "exit 0\n");
    }
    std::os::unix::fs::symlink(&real, prefix.join("bin/clang++")).unwrap();
    let _ = write_script(
        &g,
        "llvm19/bin/llvm-config",
        &format!(
            "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    let marker2 = g.path("xtask-must-not-run-2");
    let fake_xtask2 =
        write_script(&g, "fake-xtask", &format!("echo ran > '{}'\nexit 0\n", marker2.display()));
    let fake_cargo2 = write_fake_cargo(
        &g,
        "fake_cargo",
        &format!(
            "real_xtask={}\nslip_bin={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            host_slip_exe().display(),
        ),
    );
    let mut env2 = real_host_step_env();
    prepend_gate_path(&mut env2, &prefix.join("bin"));
    let mut out2 = Vec::new();
    let ok2 = ci::run(&opts, repo_root(), fake_cargo2.as_os_str(), &fake_xtask2, &env2, &mut out2);
    let text2 = String::from_utf8(out2).unwrap();
    assert!(!ok2, "--step transform alone must refuse search-list mismatch:\n{text2}");
    assert!(
        text2.contains("Kiln -stdlib=libc++ search list")
            && text2.contains("transform: FAILED")
            && text2.contains("ci: FAILED (transform)"),
        "expected search-list refusal for --step transform:\n{text2}"
    );
    assert!(!marker2.exists(), "search-list mismatch must prevent xtask transform from spawning");
}

/// WP-278 FU-1 (repro of `zz_review257d_step_clang_lint_alone_skips_identity`,
/// kills M-FU1): `ci --step clang-lint` run alone (without `preflight`) MUST
/// refuse an unidentified `clang++-19` wrapper (`-DZZ_R257D=1`) AND refuse a
/// search-list mismatch, without ever running `clang-lint`.
#[test]
fn wp257_step_clang_lint_alone_refuses_unidentified_oracle() {
    let real = host_kiln_clangxx();

    // 1. Exact reviewer repro: `-DZZ_R257D=1` wrapper first on PATH with real
    //    `xtask` and `--step clang-lint` alone.
    let f = Fixture::empty("wp278-fu1-step-clang-lint");
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -DZZ_R257D=1 \"$@\"\n", real.display()),
    );
    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_steps_cached_kiln(&f, vec!["clang-lint"], &env);
    assert!(!ok, "--step clang-lint alone passed with an unidentified oracle:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("clang-lint: FAILED")
            && text.contains("ci: FAILED (clang-lint)"),
        "expected identity refusal for --step clang-lint:\n{text}"
    );
    assert!(
        !text.contains("clang: "),
        "clang-lint must fail BEFORE spawning xtask transform --clang-lint:\n{text}"
    );

    // 2. Variant: fake LLVM 19 with symlinked real `clang++` and alternate
    //    `include/c++/v1` (identity passes, search list differs) -> MUST FAIL.
    let g = Fixture::empty("wp278-fu1-step-clang-lint-list");
    let prefix = g.path("llvm19");
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::create_dir_all(prefix.join("lib/clang/19")).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), "// alt\n").unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc"] {
        let _ = write_script(&g, &format!("llvm19/bin/{tool}"), "exit 0\n");
    }
    std::os::unix::fs::symlink(&real, prefix.join("bin/clang++")).unwrap();
    let _ = write_script(
        &g,
        "llvm19/bin/llvm-config",
        &format!(
            "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    let mut env2 = real_host_step_env();
    prepend_gate_path(&mut env2, &prefix.join("bin"));
    let (ok2, text2) = run_steps_real_slip(&g, vec!["clang-lint"], &env2);
    assert!(!ok2, "--step clang-lint alone must refuse search-list mismatch:\n{text2}");
    assert!(
        text2.contains("Kiln -stdlib=libc++ search list")
            && text2.contains("clang-lint: FAILED")
            && text2.contains("ci: FAILED (clang-lint)"),
        "expected search-list refusal for --step clang-lint:\n{text2}"
    );
    assert!(
        !text2.contains("clang: "),
        "clang-lint must not spawn on search-list mismatch:\n{text2}"
    );
}

/// WP-278 SF-1 (repro of `zz_review257d_present_but_failing_oracle_names_the_cause`,
/// kills M-SF1): when `clang++-19` IS present on `PATH` and any `-v` probe
/// fails (first probe `[]`, later probe `["-stdlib=libc++"]`, or spawn error),
/// preflight MUST fail naming the probe, its flags, and its exit status/error —
/// NEVER reporting `clang++-19` as missing. Control: truly absent `clang++-19`
/// DOES report ``missing `clang++-19` on PATH``.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers first-probe, later-probe, spawn, wrapper, and missing controls"
)]
fn wp257_failing_oracle_probe_is_named_not_missing() {
    // 1. Present `clang++-19` that answers `--version` but exits 1 on its first
    //    `-v` probe (`[]`), using FakeHost with identity satisfied so ONLY the
    //    failing probe fires.
    {
        let host = FakeHost::complete("wp278-sf1-first-probe");
        let clangxx = replace_fixture_script(
            &host.f,
            "fake_bin/clang++-19",
            "for a in \"$@\"; do [ \"$a\" = --version ] && { echo 'Debian clang version 19.1.7 (fake)'; exit 0; }; done\n\
             echo 'zz: refusing first probe' >&2\nexit 7\n",
        )
        .canonicalize()
        .unwrap();
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        let joined = failures.join("\n");
        assert!(!failures.is_empty(), "failing first probe must fail preflight");
        assert!(
            !joined.contains("missing `clang++-19` on PATH"),
            "present failing clang++-19 must NOT be reported as missing:\n{joined}"
        );
        assert!(
            joined.contains(&clangxx.display().to_string())
                && joined.contains("`-v` probe []")
                && joined.contains("failed (exit status: 7)")
                && joined.contains("zz: refusing first probe"),
            "preflight must name the probe, its flags `[]`, exit status 7, and detail:\n{joined}"
        );
    }

    // 2. Present `clang++-19` whose first `-v` probe succeeds but whose
    //    `["-stdlib=libc++"]` probe exits 42.
    {
        let host = FakeHost::complete("wp278-sf1-later-probe");
        let clangxx = replace_fixture_script(
            &host.f,
            "fake_bin/clang++-19",
            &format!(
                "for a in \"$@\"; do\n\
                   if [ \"$a\" = -stdlib=libc++ ]; then echo 'zz: libcxx probe died' >&2; exit 42; fi\n\
                 done\n\
                 printf 'Debian clang version 19.1.7 (fake)\\nSelected GCC installation: {g}\\nInstalledDir: {inst}\\n#include \"...\" search starts here:\\n#include <...> search starts here:\\n {lstd}\\n {sys}\\nEnd of search list.\\n' >&2\n\
                 exit 0\n",
                g = host.gcc_dir.display(),
                inst = host.bin_dir.canonicalize().unwrap().display(),
                lstd = host.libstdcxx_dir.display(),
                sys = host.sys_dir.display(),
            ),
        )
        .canonicalize()
        .unwrap();
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        let joined = failures.join("\n");
        assert!(!failures.is_empty(), "failing later probe must fail preflight");
        assert!(
            !joined.contains("missing `clang++-19` on PATH"),
            "later failing probe must NOT report clang++-19 as missing:\n{joined}"
        );
        assert!(
            joined.contains(&clangxx.display().to_string())
                && joined.contains("`-v` probe [\"-stdlib=libc++\"]")
                && joined.contains("failed (exit status: 42)")
                && joined.contains("zz: libcxx probe died"),
            "preflight must name the failing probe, flags, exit status 42, and detail:\n{joined}"
        );
    }

    // 3. Present `clang++-19` that fails to exec (broken shebang) -> named, not missing.
    {
        let host = FakeHost::complete("wp278-sf1-spawn-err");
        let p = host.f.path("fake_bin/clang++-19");
        std::fs::remove_file(&p).unwrap();
        common::write_executable(&p, "#!/nonexistent/wp278-interpreter\n").unwrap();
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        let joined = failures.join("\n");
        assert!(!failures.is_empty(), "unexecable clang++-19 must fail preflight");
        assert!(
            !joined.contains("missing `clang++-19` on PATH"),
            "unexecable clang++-19 must NOT be reported as missing:\n{joined}"
        );
        assert!(
            joined.contains("`-v` probe []") && joined.contains("failed to run"),
            "preflight must name spawn failure and flags:\n{joined}"
        );
    }

    // 4. Real-host wrapper matching `zz_review257d_present_but_failing_oracle_names_the_cause`.
    {
        let f = Fixture::empty("wp278-sf1-real-wrapper");
        let real = host_kiln_clangxx();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!(
                "for a in \"$@\"; do [ \"$a\" = --version ] && exec '{}' --version; done\n\
                 echo 'zz: refusing' >&2\nexit 1\n",
                real.display()
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_preflight_cached_kiln(&f, &env);
        assert!(!ok, "{text}");
        assert!(
            !text.contains("missing `clang++-19` on PATH"),
            "present failing wrapper must NOT be reported as missing:\n{text}"
        );
        assert!(
            text.contains("`-v` probe []") && text.contains("zz: refusing"),
            "preflight must name the failing probe, flags, and status:\n{text}"
        );
    }

    // 5. Control: genuinely absent `clang++-19` on PATH DOES report missing.
    {
        let host = FakeHost::complete("wp278-sf1-truly-missing");
        std::fs::remove_file(host.f.path("fake_bin/clang++-19")).unwrap();
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        let joined = failures.join("\n");
        assert!(
            joined.contains("missing `clang++-19` on PATH"),
            "truly absent clang++-19 must report missing:\n{joined}"
        );
    }
}

/// A present oracle that exits successfully must still supply probe evidence.
#[test]
fn wp278_names_a_successful_probe_with_missing_evidence() {
    for (label, script, expected) in [
        ("empty", "exit 0\n", "did not report a clang version"),
        (
            "bad-banner",
            "echo 'unexpected diagnostic' >&2\nexit 0\n",
            "did not report a clang version",
        ),
        (
            "no-lists",
            "echo 'Debian clang version 19.1.7 (fake)' >&2\nexit 0\n",
            "search lists could not be probed or parsed",
        ),
    ] {
        let host = FakeHost::complete(&format!("wp278-probe-evidence-{label}"));
        let env = host.step_env();
        let valid = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        assert!(ci::check_preflight(&valid, &env).is_empty());
        let clang = replace_fixture_script(&host.f, "fake_bin/clang++-19", script);
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failure = ci::check_preflight(&info, &env).join("\n");
        assert_eq!(info.clang_pp_19_path.as_deref(), Some(clang.as_path()), "{failure}");
        assert!(
            failure.contains(&format!("({}) `-v` probe []", clang.display()))
                && failure.contains("exit status: 0")
                && failure.contains(expected),
            "{label}: {failure}"
        );
        let marker = host.f.path("started-transform");
        let xtask =
            write_script(&host.f, "unexpected-xtask", &format!(": > '{}'\n", marker.display()));
        let opts = Options { steps: vec!["clang-lint"], ..Options::default() };
        let mut out = Vec::new();
        assert!(!ci::run(
            &opts,
            host.f.root(),
            host.fake_cargo.as_os_str(),
            &xtask,
            &env,
            &mut out,
        ));
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains(expected), "{out}");
        assert!(!marker.exists(), "oracle verdict child ran with missing evidence");
    }
}

/// Standalone oracle steps resolve relative PATH entries from the same
/// checkout where they start the transform process.
#[test]
fn wp278_oracle_path_uses_the_step_working_directory() {
    let host = FakeHost::complete("wp278-oracle-relative-path");
    let mut env = host.step_env();
    let absolute = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    env.set_gate_var("PATH", "fake_bin");
    let relative = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    assert_eq!(absolute.clang_pp_19_path.as_deref(), Some(host.clangxx_path.as_path()));
    assert_eq!(relative.clang_pp_19_path, absolute.clang_pp_19_path);
    assert_eq!(relative.oracle_search, absolute.oracle_search);
}

/// WP-278 MF-1 (repro of `zz_review257d_v_output_shapes_fail_closed`, kills
/// R-TRIM). The parser and preflight must reject these shapes:
/// 1. a tab indent (`\t/usr/include`),
/// 2. a two-space indent (`  /usr/include`),
/// 3. a `(framework directory)` suffix (` /usr/include (framework directory)`),
/// 4. a missing `End of search list.` line,
/// 5. a doubled `#include <...> search starts here:` line,
/// 6. a duplicate completed block,
/// 7. an extra end marker.
#[test]
#[allow(clippy::too_many_lines, reason = "pins rejected -v shapes directly and via FakeHost")]
fn wp257_strict_v_parser_fails_closed() {
    // Control: exact single-space entries with all three markers parse cleanly.
    let valid = concat!(
        "Debian clang version 19.1.7 (fake)\n",
        "#include \"...\" search starts here:\n",
        "#include <...> search starts here:\n",
        " /usr/include/c++/14\n",
        " /usr/include\n",
        "End of search list.\n",
        "warning: unrelated trailing diagnostic\n",
    );
    let (q, a) = ci::parse_clang_v_search_lists(valid).expect("valid -v block must parse");
    assert!(q.is_empty(), "{q:?}");
    assert_eq!(a, vec![PathBuf::from("/usr/include/c++/14"), PathBuf::from("/usr/include")]);

    assert_eq!(
        ci::parse_clang_v_search_lists(
            "#include \"...\" search starts here:\nEnd of search list.\n"
        ),
        Some((Vec::new(), Vec::new())),
        "Clang omits the angled marker when there are no angled directories"
    );

    let shapes: [(&str, &str); 7] = [
        (
            "tab-indent",
            concat!(
                "#include \"...\" search starts here:\n",
                "#include <...> search starts here:\n",
                "\t/usr/include/c++/14\n",
                "End of search list.\n",
            ),
        ),
        (
            "two-space-indent",
            concat!(
                "#include \"...\" search starts here:\n",
                "#include <...> search starts here:\n",
                "  /usr/include/c++/14\n",
                "End of search list.\n",
            ),
        ),
        (
            "framework-suffix",
            concat!(
                "#include \"...\" search starts here:\n",
                "#include <...> search starts here:\n",
                " /usr/include (framework directory)\n",
                "End of search list.\n",
            ),
        ),
        (
            "missing-end-line",
            concat!(
                "#include \"...\" search starts here:\n",
                "#include <...> search starts here:\n",
                " /usr/include/c++/14\n",
            ),
        ),
        (
            "doubled-angled-start",
            concat!(
                "#include \"...\" search starts here:\n",
                "#include <...> search starts here:\n",
                " /usr/include/c++/14\n",
                "#include <...> search starts here:\n",
                " /usr/include\n",
                "End of search list.\n",
            ),
        ),
        (
            "repeated-block",
            concat!(
                "#include \"...\" search starts here:\n",
                "#include <...> search starts here:\n",
                " /usr/include\n",
                "End of search list.\n",
                "#include \"...\" search starts here:\n",
                "#include <...> search starts here:\n",
                " /alternate/include\n",
                "End of search list.\n",
            ),
        ),
        (
            "extra-end-line",
            "#include \"...\" search starts here:\nEnd of search list.\nEnd of search list.\n",
        ),
    ];

    // 1. Direct unit check on `ci::parse_clang_v_search_lists`.
    for (tag, stderr) in shapes {
        assert_eq!(
            ci::parse_clang_v_search_lists(stderr),
            None,
            "{tag}: strict -v parser must fail closed on:\n{stderr}"
        );
    }

    // 2. End-to-end check through `probe_host_with_cargo` + `check_preflight`
    //    on `FakeHost` with identity satisfied (so ONLY the strict -v parser
    //    fails preflight, never masked by identity).
    for (tag, stderr_block) in shapes {
        let host = FakeHost::complete(&format!("wp278-mf1-{tag}"));
        let escaped = stderr_block.replace('\'', "'\\''");
        let clangxx = replace_fixture_script(
            &host.f,
            "fake_bin/clang++-19",
            &format!(
                "printf 'Debian clang version 19.1.7 (fake)\\nSelected GCC installation: {g}\\nInstalledDir: {inst}\\n' >&2\n\
                 printf '%s' '{escaped}' >&2\n\
                 exit 0\n",
                g = host.gcc_dir.display(),
                inst = host.bin_dir.canonicalize().unwrap().display(),
            ),
        )
        .canonicalize()
        .unwrap();
        // Keep identity satisfied (`clangxx` matches the script's realpath).
        host.write_toolchain_json(&format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
            json_escape(&host.llvm_dir.to_string_lossy()),
            json_escape(&clangxx.to_string_lossy()),
            json_escape(&host.libcxx_dir.to_string_lossy()),
            json_escape(&host.libcxx_dir.to_string_lossy()),
            json_escape(&host.gcc_dir.to_string_lossy()),
            json_escape(&host.libstdcxx_dir.to_string_lossy()),
            json_escape(&host.resource_dir.to_string_lossy()),
            host.default_search_json(),
        ));
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        let joined = failures.join("\n");
        assert!(
            joined.contains("could not be probed or parsed"),
            "{tag}: preflight must fail closed with parse message (got: {failures:?})"
        );
        assert!(
            !joined.contains("is not the clang++ of Kiln's selected LLVM"),
            "{tag}: identity must pass so the strict -v parser is the sole failure:\n{joined}"
        );
    }
}

// ---------------------------------------------------------------------------
// WP-283: every clang oracle the gate runs is identified before it runs.

/// Runs `steps` (`--quick` when `quick`) through a `fake-cargo` that records
/// every cargo command but the gate's own (`ci-env`, the `slip` build) in
/// `_cargo_calls/`, and a stand-in xtask that leaves `_xtask_ran`. Kiln is
/// the real `slip` when `slip` is given, else the host's cached toolchain.
/// Returns (verdict, output, recorded cargo commands, xtask ran).
fn run_steps_recording(
    f: &Fixture,
    steps: Vec<&'static str>,
    quick: bool,
    slip: Option<&Path>,
    env: &ci::StepEnv,
) -> (bool, String, Vec<String>, bool) {
    let calls = f.path("_cargo_calls");
    std::fs::create_dir_all(&calls).unwrap();
    let kiln = if let Some(slip) = slip {
        format!("slip_bin={}", slip.display())
    } else {
        let tc = f.path("_host_tc.json");
        std::fs::write(&tc, host_slip_toolchain_json()).unwrap();
        format!("slip_toolchain_json={}", tc.display())
    };
    let fake_cargo = write_fake_cargo(
        f,
        "_recording_cargo",
        &format!(
            "real_xtask={}\n{kiln}\ndump_env_cargo_dir={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            calls.display()
        ),
    );
    let marker = f.path("_xtask_ran");
    let xtask = write_script(f, "_xtask", &format!(": > '{}'\nexit 0\n", marker.display()));
    let opts = Options { steps, quick, keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, repo_root(), fake_cargo.as_os_str(), &xtask, env, &mut out);
    (ok, String::from_utf8(out).unwrap(), step_cargo_calls(&calls), marker.exists())
}

/// The cargo calls a `dump_env_cargo_dir` fake recorded in `dir`, sorted,
/// without the host probe's `metadata --no-deps` (WP-281's check of the
/// `slip` build that answers `slip toolchain --json`, made before any step).
/// A step's own `metadata` query always follows another cargo call of that
/// step (clippy, `test --no-run`), so a step that ran still shows.
fn step_cargo_calls(dir: &Path) -> Vec<String> {
    let mut recorded: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "cargo-metadata---no-deps.env")
        .collect();
    recorded.sort();
    recorded
}

/// Item 1 (SF-2): the `kiln` and `test` steps run test binaries that spawn
/// `clang++-19` (through `tests/common/oracle.rs`), so each identifies the
/// oracle before cargo runs anything: a `-DZZ` wrapper first on `PATH`
/// refuses the step alone, before clippy or a test build. Without the
/// wrapper the same steps go on to cargo; under `--quick` (no Kiln query)
/// the `test` step says the oracle is not identified, the written limit.
#[test]
fn wp283_kiln_and_test_steps_identify_the_oracle_before_any_test_binary() {
    let real = host_kiln_clangxx();
    for step in ["kiln", "test"] {
        let f = Fixture::empty(&format!("wp283-step-{step}-wrapper"));
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!("exec '{}' -DZZ_WP283=1 \"$@\"\n", real.display()),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text, calls, _) = run_steps_recording(&f, vec![step], false, None, &env);
        assert!(!ok, "--step {step} passed with an unidentified oracle:\n{text}");
        assert!(
            text.contains(&format!("{step}: `clang++-19` oracle"))
                || text.contains(&format!("{step}: clang oracle")),
            "the refusal names the step:\n{text}"
        );
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains(&format!("{step}: FAILED"))
                && text.contains(&format!("ci: FAILED ({step})")),
            "expected the identity refusal for --step {step}:\n{text}"
        );
        assert!(calls.is_empty(), "--step {step} ran cargo before refusing: {calls:?}\n{text}");

        // The neighbour: the host's own oracle goes on to cargo.
        let g = Fixture::empty(&format!("wp283-step-{step}-host"));
        let (_, text, calls, _) =
            run_steps_recording(&g, vec![step], false, None, &real_host_step_env());
        assert!(!text.contains("is not the clang++") && !text.contains("InstalledDir"), "{text}");
        assert!(!calls.is_empty(), "--step {step} with the host's oracle ran no cargo:\n{text}");
    }

    let f = Fixture::empty("wp283-step-test-quick");
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -DZZ_WP283=1 \"$@\"\n", real.display()),
    );
    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (_, text, calls, _) = run_steps_recording(&f, vec!["test"], true, None, &env);
    assert!(
        text.contains("test: note: the clang oracle is not identified under `--quick`"),
        "{text}"
    );
    assert!(!calls.is_empty(), "{text}");
}

/// Item 2 (FU-2; `zz_review278_kiln_selected_wrapper_is_the_oracle`): an
/// `llvm-config` first on `PATH` makes Kiln select a fake LLVM 19 prefix
/// whose `bin/clang++` is a wrapper (`-DZZ_R278=1`) around the real driver,
/// with `include` and `lib` linked to the real LLVM's, and `clang++-19`
/// links to that wrapper. Identity (same real file) and the search lists
/// pass; clang reports its own installation, not the prefix's `bin`, so
/// every step that runs the oracle refuses before it runs. The neighbour (the
/// prefix's `bin/clang++` a link to the real driver) goes on.
#[test]
fn wp283_kiln_selected_wrapper_is_refused_by_installed_dir() {
    let real = std::fs::canonicalize(host_kiln_clangxx()).unwrap();
    let llvm = real.parent().unwrap().parent().unwrap().to_path_buf();
    for wrapper in [true, false] {
        let f = Fixture::empty(&format!("wp283-kiln-selected-{wrapper}"));
        let p = f.path("llvm-19");
        std::fs::create_dir_all(p.join("bin")).unwrap();
        let p = p.canonicalize().unwrap();
        for t in ["opt", "llc"] {
            let _ = write_script(&f, &format!("llvm-19/bin/{t}"), "exit 0\n");
        }
        let _ = write_script(
            &f,
            "llvm-19/bin/llvm-config",
            &format!(
                "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
                p.display()
            ),
        );
        if wrapper {
            let _ = write_script(
                &f,
                "llvm-19/bin/clang++",
                &format!("exec '{}' -DZZ_R278=1 \"$@\"\n", real.display()),
            );
        } else {
            std::os::unix::fs::symlink(&real, p.join("bin/clang++")).unwrap();
        }
        std::os::unix::fs::symlink(p.join("bin/clang++"), p.join("bin/clang++-19")).unwrap();
        std::os::unix::fs::symlink(llvm.join("include"), p.join("include")).unwrap();
        std::os::unix::fs::symlink(llvm.join("lib"), p.join("lib")).unwrap();
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &p.join("bin"));

        if wrapper {
            // The wrapper changes a verdict.
            let src = f.path("src");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::write(src.join("t.cpp"), "#ifdef ZZ_R278\n#error wrapped\n#endif\nint x;\n")
                .unwrap();
            let tmp = f.path("tmp");
            std::fs::create_dir_all(&tmp).unwrap();
            let wrapped = xtask::transform::oracles::clang_command(
                &p.join("bin/clang++-19"),
                &["t.cpp"],
                &src,
                &tmp,
                None,
            )
            .output()
            .unwrap();
            assert!(!wrapped.status.success(), "the wrapper must change the verdict");
            for step in ["preflight", "transform", "clang-lint", "kiln", "test"] {
                let g = Fixture::empty(&format!("wp283-kiln-selected-wrapper-{step}"));
                let (ok, text, calls, xtask_ran) =
                    run_steps_recording(&g, vec![step], false, Some(host_slip_exe()), &env);
                assert!(!ok, "--step {step} accepted a wrapper Kiln selected:\n{text}");
                assert!(
                    text.contains(&format!("kiln.clangxx={}", p.join("bin/clang++").display())),
                    "Kiln selects the prefix:\n{text}"
                );
                assert!(
                    text.contains(&format!(
                        "{step}: clang oracle ({}) run with the probe flags [] reports \
                         InstalledDir {}, not {}",
                        p.join("bin/clang++-19").display(),
                        real.parent().unwrap().display(),
                        p.join("bin").display()
                    )),
                    "--step {step}: expected the InstalledDir refusal:\n{text}"
                );
                assert!(!text.contains("is not the clang++"), "identity itself passes:\n{text}");
                assert!(calls.is_empty() && !xtask_ran, "--step {step} ran: {calls:?}\n{text}");
            }
        } else {
            let (ok, text, _, _) =
                run_steps_recording(&f, vec!["preflight"], false, Some(host_slip_exe()), &env);
            assert!(ok, "a prefix linking the real driver must pass preflight:\n{text}");
            let g = Fixture::empty("wp283-kiln-selected-link-kiln");
            let (_, text, calls, _) =
                run_steps_recording(&g, vec!["kiln"], false, Some(host_slip_exe()), &env);
            assert!(!text.contains("InstalledDir"), "{text}");
            assert!(!calls.is_empty(), "the kiln step stopped before cargo:\n{text}");
        }
    }
}

/// Item 2 (FU-1; `zz_review278_judge_identity_vs_installed_dir`): a link to
/// the real driver in another directory is the same file, so the corpus
/// judge's identity passes; with `-no-canonical-prefixes` in the unit's own
/// arguments clang takes its installation from the link's directory and
/// reads another libc++ (here a poisoned one). The judge's per-unit check
/// refuses that unit; without the flag the same link passes.
#[test]
fn wp283_judge_refuses_a_unit_whose_flags_move_the_installation() {
    let f = Fixture::empty("wp283-judge-installdir");
    let real = host_kiln_clangxx();
    let real_dir = std::fs::canonicalize(&real).unwrap().parent().unwrap().to_path_buf();
    let link = f.path("fake/bin/clang++-19");
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    std::fs::create_dir_all(f.path("fake/include/c++/v1")).unwrap();
    std::fs::write(f.path("fake/include/c++/v1/vector"), "#error POISONED_LIBCXX\n").unwrap();
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("t.cpp"), "#include <vector>\nstd::vector<int> v;\n").unwrap();
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let ncp = OsString::from("-no-canonical-prefixes");
    let libcxx = OsString::from("-stdlib=libc++");
    let file = OsString::from("t.cpp");
    let moved = [ncp.as_os_str(), libcxx.as_os_str(), file.as_os_str()];
    let plain = [libcxx.as_os_str(), file.as_os_str()];

    // The hazard: the verdicts differ.
    let via_link =
        xtask::transform::oracles::clang_command(&link, &moved, &src, &tmp, None).output().unwrap();
    let via_kiln =
        xtask::transform::oracles::clang_command(&real, &moved, &src, &tmp, None).output().unwrap();
    assert!(!via_link.status.success() && via_kiln.status.success(), "{via_link:?}");

    let path = std::env::var_os("PATH");
    let id = xtask::corpus::judge::identify(
        host_slip_exe(),
        &[link.as_path()],
        path.as_deref(),
        &f.path("work"),
        "accept",
    )
    .expect("the link is Kiln's clang++");
    // A verdict run as the judges make it: the unit's arguments plus `-v`,
    // whose own report is checked.
    let verdict = |driver: &Path, args: &[&std::ffi::OsStr]| {
        let mut a: Vec<&std::ffi::OsStr> = args.to_vec();
        a.insert(a.len() - 1, std::ffi::OsStr::new(xtask::corpus::judge::VERBOSE));
        let out = xtask::transform::oracles::clang_command(driver, &a, &src, &tmp, None)
            .output()
            .unwrap();
        id.check_run(driver, &String::from_utf8_lossy(&out.stderr), "t.cpp")
    };
    let err = verdict(&link, &moved).unwrap_err();
    let link_dir = link.parent().unwrap();
    assert_eq!(
        err,
        format!(
            "accept: clang oracle ({}) run with the arguments of t.cpp reports InstalledDir {}, \
             not {}, the directory of Kiln's selected clang++; it is another clang or reads \
             another installation",
            link.display(),
            link_dir.display(),
            real_dir.display()
        )
    );
    verdict(&link, &plain).expect("the link alone passes");
    verdict(&real, &moved).expect("Kiln's own driver with the flag passes");
}

/// Item 3 (N-1): each step that runs the oracle repeats preflight's two
/// major checks. Kiln selecting LLVM 18, or the oracle reporting LLVM 18,
/// refuses `--step clang-lint` and `--step kiln` alone before they run; the
/// unchanged host goes on.
#[test]
fn wp283_each_step_repeats_the_major_checks() {
    for case in ["kiln-18", "oracle-18", "control"] {
        for step in ["clang-lint", "kiln"] {
            let host = FakeHost::complete(&format!("wp283-major-{case}-{step}"));
            match case {
                "kiln-18" => {
                    let text = std::fs::read_to_string(&host.toolchain_json).unwrap();
                    assert!(text.contains("\"llvm_major\":19"));
                    host.write_toolchain_json(
                        &text.replace("\"llvm_major\":19", "\"llvm_major\":18"),
                    );
                }
                "oracle-18" => {
                    let script =
                        std::fs::read_to_string(host.f.path("fake_bin/clang++-19")).unwrap();
                    let body = script
                        .strip_prefix("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n")
                        .expect("stub header");
                    assert!(body.contains("clang version 19.1.7"));
                    let _ = replace_fixture_script(
                        &host.f,
                        "fake_bin/clang++-19",
                        &body.replace("clang version 19.1.7", "clang version 18.1.8"),
                    );
                }
                _ => {}
            }
            let env = host.step_env();
            let calls = host.f.path("_cargo_calls");
            std::fs::create_dir_all(&calls).unwrap();
            let cfg = std::fs::read_to_string(host.f.path("fake_cargo.cfg")).unwrap();
            std::fs::write(
                host.f.path("fake_cargo.cfg"),
                format!("{cfg}dump_env_cargo_dir={}\n", calls.display()),
            )
            .unwrap();
            let marker = host.f.path("xtask-ran");
            let xtask =
                write_script(&host.f, "fake-xtask", &format!(": > '{}'\n", marker.display()));
            let opts = Options { steps: vec![step], ..Options::default() };
            let mut out = Vec::new();
            let ok =
                ci::run(&opts, host.f.root(), host.fake_cargo.as_os_str(), &xtask, &env, &mut out);
            let text = String::from_utf8(out).unwrap();
            let ran = marker.exists() || !step_cargo_calls(&calls).is_empty();
            let kiln_msg = format!("{step}: Kiln selected LLVM 18 (");
            let oracle_msg = format!("{step}: `clang++-19` oracle at ");
            match case {
                "kiln-18" => {
                    assert!(!ok && text.contains(&kiln_msg), "{case} {step}:\n{text}");
                    assert!(text.contains("is LLVM 19"), "{text}");
                }
                "oracle-18" => {
                    assert!(
                        !ok && text.contains(&oracle_msg)
                            && text.contains("reports LLVM major 18, expected 19"),
                        "{case} {step}:\n{text}"
                    );
                }
                _ => {
                    assert!(
                        !text.contains(&kiln_msg) && !text.contains("reports LLVM major"),
                        "{text}"
                    );
                    assert!(ran, "control {step}: the step did not go on:\n{text}");
                }
            }
            if case != "control" {
                assert!(!ran, "{case} {step}: the step ran before refusing:\n{text}");
            }
        }
    }
}

/// WP-283 S3: the gate refuses a config reported by a non-default probe,
/// even when all four runs report the correct installation and search lists.
#[test]
fn wp283_gate_refuses_a_probe_reporting_a_configuration_file() {
    let host = FakeHost::complete("wp283-gate-probe-config");
    let env = host.step_env();
    let probe = || ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let control = probe();
    assert!(ci::oracle_identity_failures("test", &control).is_empty(), "{control:?}");

    let original = std::fs::read_to_string(&host.clangxx_path).unwrap();
    let gcc_line = "printf 'Selected GCC installation:";
    assert_eq!(original.matches(gcc_line).count(), 1);
    std::fs::write(
        &host.clangxx_path,
        original.replacen(
            gcc_line,
            "if [ \"$is_libcxx\" = 1 ] && [ \"$no_builtin\" = 1 ]; then\n             printf 'Configuration file: /x/clang++ probe.cfg\n' >&2\nfi\n             printf 'Selected GCC installation:",
            1,
        ),
    )
    .unwrap();
    let with_config = probe();
    for failures in [
        ci::check_preflight(&with_config, &env),
        ci::oracle_identity_failures("test", &with_config),
    ] {
        assert!(
            failures.iter().any(|error| {
                error.contains("-stdlib=libc++")
                    && error.contains("-nobuiltininc")
                    && error.contains("reported `Configuration file:` for /x/clang++ probe.cfg")
            }),
            "{failures:?}"
        );
    }
}

/// `InstalledDir:` is read as clang prints it: exactly one non-empty line.
#[test]
fn wp283_installed_dir_line_shapes() {
    let ok = |s: &str| ci::parse_clang_installed_dir(s);
    assert_eq!(
        ok("clang version 19\nThread model: posix\nInstalledDir: /usr/lib/llvm-19/bin\n"),
        Some(PathBuf::from("/usr/lib/llvm-19/bin"))
    );
    assert_eq!(ok("InstalledDir: /a b/bin\r\n"), Some(PathBuf::from("/a b/bin")));
    for bad in [
        "",
        "clang version 19\n",
        "InstalledDir: \n",
        "InstalledDir:/usr/bin\n",
        "InstalledDir: /a\nInstalledDir: /a\n",
        "InstalledDir: /a\nInstalledDir: /b\n",
        " InstalledDir: /a\n",
    ] {
        assert_eq!(ok(bad), None, "{bad:?}");
    }
}

/// Fix round 1, WA-1 (review probe
/// `zz_review283_judge_accepts_kiln_selecting_another_llvm`): Kiln selects a
/// fake LLVM 22 prefix (its `llvm-config` first on the judge's `PATH`) whose
/// `bin/clang++` is a link to the real clang 19 and whose libc++ is its own.
/// The judge's `clang++-19` is the same real file and reports the same
/// `InstalledDir:`, so realpath and `InstalledDir:` alone identified it; the
/// gate's identity (`ci::oracle_identity_failures`, which `judge::identify`
/// now runs) refuses it by Kiln's LLVM major and the search lists. On the
/// unchanged host the same call identifies the driver.
#[test]
fn wp283_judge_refuses_kiln_selecting_another_llvm() {
    let f = Fixture::empty("wp283-judge-major");
    let prefix = make_fake_llvm_prefix(&f, "llvm-22", 22, "22.1.0");
    let real = std::fs::canonicalize(host_kiln_clangxx()).unwrap();
    std::fs::remove_file(prefix.join("bin/clang++")).unwrap();
    std::os::unix::fs::symlink(&real, prefix.join("bin/clang++")).unwrap();
    let sys = std::env::var_os("PATH").unwrap_or_default();
    let path: OsString = std::env::join_paths(
        std::iter::once(prefix.join("bin")).chain(std::env::split_paths(&sys)),
    )
    .unwrap();
    let tc = ci::query_kiln_toolchain(host_slip_exe(), Some(&path)).unwrap();
    // The premise: Kiln selected the prefix, LLVM 22, and its own libc++.
    assert_eq!(tc.llvm_major, Some(22), "{tc:?}");
    assert_eq!(tc.clangxx.as_deref(), Some(prefix.join("bin/clang++").as_path()), "{tc:?}");
    let driver = xtask::corpus::find_tool("clang++-19", Some(&path)).unwrap();
    let err = xtask::corpus::judge::identify(
        host_slip_exe(),
        &[driver.as_path()],
        Some(&path),
        &f.path("work"),
        "corpus migrate",
    )
    .unwrap_err();
    assert!(err.contains("corpus migrate: Kiln selected LLVM 22"), "{err}");
    assert!(err.contains("search list"), "{err}");
    // The control: the host's own selection identifies the same driver.
    let driver = xtask::corpus::find_tool("clang++-19", Some(&sys)).unwrap();
    xtask::corpus::judge::identify(
        host_slip_exe(),
        &[driver.as_path()],
        Some(&sys),
        &f.path("work"),
        "corpus migrate",
    )
    .expect("the host's clang++-19 is Kiln's");
    assert!(
        std::fs::read_dir(f.path("work")).unwrap().next().is_none(),
        "the identity probes left their scratch"
    );
}

fn wp481_db_json(build: &Path, entries: &[(&[&str], &Path)]) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut out = String::from("[\n");
    for (i, (args, file)) in entries.iter().enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        let argv =
            args.iter().map(|a| format!("\"{}\"", json_escape(a))).collect::<Vec<_>>().join(",");
        let _ = write!(
            out,
            "  {{\"directory\":\"{}\",\"arguments\":[{argv}],\"file\":\"{}\"}}",
            json_escape(&build.display().to_string()),
            json_escape(&file.display().to_string()),
        );
    }
    out.push_str("\n]\n");
    out.into_bytes()
}

/// WP-481 r3 (Probe 1): `-x none` resets the explicit language so the extension
/// decides. `slip plan` accepts `c++ -x none -c a.cpp` as C++, so both the
/// closure and slice filters must retain it.
#[test]
fn wp481_plan_filter_keeps_x_none_cxx_entry() {
    let f = Fixture::empty("wp481-plan-x-none");
    let src = f.path("src");
    let build = f.path("build");
    let work = f.path("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let a = src.join("a.cpp");
    std::fs::write(&a, "int a = 1;\n").unwrap();
    let a_str = a.display().to_string();
    let db = wp481_db_json(&build, &[(&["c++", "-x", "none", "-c", &a_str], &a)]);

    let units = std::collections::BTreeSet::from(["a.cpp".to_owned()]);
    let res = xtask::corpus::targets::filter_database_with_plan(
        host_slip_exe(),
        &db,
        &src,
        &units,
        &work,
    )
    .unwrap();
    let text = String::from_utf8(res.database).unwrap();
    assert!(text.contains("a.cpp"), "closure filter must keep -x none C++:\n{text}");
    assert!(res.left_out.is_empty(), "expected no left_out: {:?}", res.left_out);
    assert!(res.missing.is_empty(), "expected no missing: {:?}", res.missing);

    let (sliced, slice_left_out) = xtask::corpus::targets::filter_database_paths_with_plan(
        host_slip_exe(),
        &db,
        &[src.display().to_string()],
        &work,
    )
    .unwrap();
    assert!(String::from_utf8(sliced).unwrap().contains("a.cpp"));
    assert!(slice_left_out.is_empty(), "expected no slice left_out: {slice_left_out:?}");
}

/// WP-481 r3 (Probe 2): Kiln compiles header extensions (`.h`, `.hh`, `.hpp`,
/// `.hxx`, `.H`, `.inc`, `.i`) as C/C++. `slip plan` keeps all of them, so the
/// harness filter must retain every one.
#[test]
fn wp481_plan_filter_keeps_kiln_header_extensions() {
    let f = Fixture::empty("wp481-plan-headers");
    let src = f.path("src");
    let build = f.path("build");
    let work = f.path("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();

    let mut files = Vec::new();
    let mut units = std::collections::BTreeSet::new();
    for ext in ["h", "hh", "hpp", "hxx", "H", "inc", "i"] {
        let name = format!("hdr_{ext}.{ext}");
        let path = src.join(&name);
        std::fs::write(&path, "int x = 0;\n").unwrap();
        files.push((name.clone(), path));
        units.insert(name);
    }
    let storage: Vec<(Vec<String>, &Path)> = files
        .iter()
        .map(|(_, p)| (vec!["c++".into(), "-c".into(), p.display().to_string()], p.as_path()))
        .collect();
    let refs: Vec<(Vec<&str>, &Path)> =
        storage.iter().map(|(args, p)| (args.iter().map(String::as_str).collect(), *p)).collect();
    let entries: Vec<(&[&str], &Path)> = refs.iter().map(|(a, p)| (a.as_slice(), *p)).collect();
    let db = wp481_db_json(&build, &entries);

    let filtered = xtask::corpus::targets::filter_database_with_plan(
        host_slip_exe(),
        &db,
        &src,
        &units,
        &work,
    )
    .unwrap();
    let text = String::from_utf8(filtered.database).unwrap();
    for (name, _) in &files {
        assert!(text.contains(name), "must keep header extension {name}:\n{text}");
    }
    assert!(filtered.left_out.is_empty(), "expected no left_out: {:?}", filtered.left_out);
    assert!(filtered.missing.is_empty(), "expected no missing: {:?}", filtered.missing);
}

/// WP-481 r3 (Probe 3): Kiln accepts C++ module and header-unit `-x` values
/// (`c++-module`, `c++-user-header`, `c++-system-header`,
/// `c++-header-unit-header`). `slip plan` keeps all four, so the harness
/// filter must retain every one.
#[test]
fn wp481_plan_filter_keeps_kiln_cxx_module_and_header_unit_x_values() {
    let f = Fixture::empty("wp481-plan-cxx-modules");
    let src = f.path("src");
    let build = f.path("build");
    let work = f.path("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();

    let mut files = Vec::new();
    let mut units = std::collections::BTreeSet::new();
    for (idx, xval) in
        ["c++-module", "c++-user-header", "c++-system-header", "c++-header-unit-header"]
            .into_iter()
            .enumerate()
    {
        let name = format!("mod_{idx}.cpp");
        let path = src.join(&name);
        std::fs::write(&path, "int m = 0;\n").unwrap();
        files.push((name.clone(), xval, path));
        units.insert(name);
    }
    let storage: Vec<(Vec<String>, &Path)> = files
        .iter()
        .map(|(_, xval, p)| {
            (
                vec![
                    "c++".into(),
                    "-x".into(),
                    (*xval).into(),
                    "-c".into(),
                    p.display().to_string(),
                ],
                p.as_path(),
            )
        })
        .collect();
    let refs: Vec<(Vec<&str>, &Path)> =
        storage.iter().map(|(args, p)| (args.iter().map(String::as_str).collect(), *p)).collect();
    let entries: Vec<(&[&str], &Path)> = refs.iter().map(|(a, p)| (a.as_slice(), *p)).collect();
    let db = wp481_db_json(&build, &entries);

    let filtered = xtask::corpus::targets::filter_database_with_plan(
        host_slip_exe(),
        &db,
        &src,
        &units,
        &work,
    )
    .unwrap();
    let text = String::from_utf8(filtered.database).unwrap();
    for (name, xval, _) in &files {
        assert!(text.contains(name), "must keep -x {xval} ({name}):\n{text}");
    }
    assert!(filtered.left_out.is_empty(), "expected no left_out: {:?}", filtered.left_out);
    assert!(filtered.missing.is_empty(), "expected no missing: {:?}", filtered.missing);
}

/// WP-481 r3 (Probe 4): closure filter keeps `b.cpp` compiled with `-x none`
/// alongside `a.cpp`, rather than marking it found while dropping it from the
/// filtered database.
#[test]
fn wp481_plan_filter_closure_keeps_x_none_unit_without_false_found() {
    let f = Fixture::empty("wp481-plan-closure-x-none");
    let src = f.path("src");
    let build = f.path("build");
    let work = f.path("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let a = src.join("a.cpp");
    let b = src.join("b.cpp");
    std::fs::write(&a, "int a = 1;\n").unwrap();
    std::fs::write(&b, "int b = 2;\n").unwrap();
    let a_str = a.display().to_string();
    let b_str = b.display().to_string();
    let db = wp481_db_json(
        &build,
        &[(&["c++", "-c", &a_str], &a), (&["c++", "-x", "none", "-c", &b_str], &b)],
    );
    let units = std::collections::BTreeSet::from(["a.cpp".to_owned(), "b.cpp".to_owned()]);
    let res = xtask::corpus::targets::filter_database_with_plan(
        host_slip_exe(),
        &db,
        &src,
        &units,
        &work,
    )
    .unwrap();
    let text = String::from_utf8(res.database).unwrap();
    assert!(text.contains("a.cpp") && text.contains("b.cpp"), "both units kept:\n{text}");
    assert!(res.left_out.is_empty(), "expected no left_out: {:?}", res.left_out);
    assert!(res.missing.is_empty(), "expected no missing: {:?}", res.missing);
}

/// WP-481 r3: real `slip plan` decides every exclusion. Entries excluded by
/// `slip plan` as `not_a_compile` or `unsupported_language` are left out and
/// reported; every entry `slip plan` keeps (including `-x c++` on `.S`,
/// trailing `-x`, `-Xclang -x`) and every entry excluded for another reason
/// (`unsupported_compiler`, `missing_file`, `malformed_entry`) is retained.
#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end table of all plan exclusion reasons")]
fn wp481_plan_filter_leaves_out_only_not_a_compile_and_unsupported_language() {
    let f = Fixture::empty("wp481-plan-reasons");
    let src = f.path("src");
    let build = f.path("build");
    let work = f.path("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();

    let mk = |name: &str, body: &str| {
        let p = src.join(name);
        std::fs::write(&p, body).unwrap();
        p
    };
    let a_c = mk("a.c", "int a = 1;\n");
    let b_cpp = mk("b.cpp", "int b = 2;\n");
    let override_txt = mk("override.txt", "int o = 3;\n");
    let trailing_x = mk("trailing.cpp", "int t = 4;\n");
    let xclang_x = mk("xclang.cpp", "int x = 5;\n");
    let cl_tu = mk("cl_tu.cpp", "int c = 6;\n");
    let missing_cpp = src.join("missing.cpp"); // intentionally absent -> MissingFile
    let mismatch_a = mk("mismatch_a.cpp", "int ma = 7;\n");
    let mismatch_b = mk("mismatch_b.cpp", "int mb = 8;\n");
    let asm_s = mk("blake3_sse2_x86-64_unix.S", ".text\n");
    let explicit_c = mk("explicit.c", ".text\n");
    let preproc_cpp = mk("preproc.cpp", "int p = 9;\n");
    let obj_o = mk("precompiled.o", "");

    let s = |p: &Path| p.display().to_string();
    let (
        a_c_s,
        b_cpp_s,
        override_txt_s,
        trailing_s,
        xclang_s,
        cl_s,
        missing_s,
        mismatch_a_s,
        asm_s_s,
        explicit_s,
        preproc_s,
        obj_s,
    ) = (
        s(&a_c),
        s(&b_cpp),
        s(&override_txt),
        s(&trailing_x),
        s(&xclang_x),
        s(&cl_tu),
        s(&missing_cpp),
        s(&mismatch_a),
        s(&asm_s),
        s(&explicit_c),
        s(&preproc_cpp),
        s(&obj_o),
    );
    let db = wp481_db_json(
        &build,
        &[
            (&["cc", "-c", &a_c_s], &a_c),
            (&["c++", "-c", &b_cpp_s], &b_cpp),
            (&["c++", "-x", "c++", "-c", &override_txt_s], &override_txt),
            (&["c++", "-c", &trailing_s, "-x", "assembler-with-cpp"], &trailing_x),
            (&["c++", "-Xclang", "-x", "-Xclang", "c++", "-c", &xclang_s], &xclang_x),
            (&["cl", "/c", &cl_s], &cl_tu),
            (&["c++", "-c", &missing_s], &missing_cpp),
            (&["c++", "-c", &mismatch_a_s], &mismatch_b),
            (&["cc", "-c", &asm_s_s], &asm_s),
            (&["cc", "-x", "assembler-with-cpp", "-c", &explicit_s], &explicit_c),
            (&["c++", "-E", &preproc_s], &preproc_cpp),
            (&["cc", "-c", &obj_s], &obj_o),
        ],
    );

    let units: std::collections::BTreeSet<String> = [
        "a.c",
        "b.cpp",
        "override.txt",
        "trailing.cpp",
        "xclang.cpp",
        "cl_tu.cpp",
        "missing.cpp",
        "mismatch_b.cpp",
        "blake3_sse2_x86-64_unix.S",
        "explicit.c",
        "preproc.cpp",
        "precompiled.o",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();

    let res = xtask::corpus::targets::filter_database_with_plan(
        host_slip_exe(),
        &db,
        &src,
        &units,
        &work,
    )
    .unwrap();
    assert!(
        res.missing.is_empty(),
        "left-out entries must not count as missing: {:?}",
        res.missing
    );
    let text = String::from_utf8(res.database).unwrap();
    for kept in [
        "a.c",
        "b.cpp",
        "override.txt",
        "trailing.cpp",
        "xclang.cpp",
        "cl_tu.cpp",
        "missing.cpp",
        "mismatch_b.cpp",
    ] {
        assert!(text.contains(kept), "must retain {kept}:\n{text}");
    }
    for dropped in ["blake3_sse2_x86-64_unix.S", "explicit.c", "preproc.cpp", "precompiled.o"] {
        assert!(!text.contains(dropped), "must leave out {dropped}:\n{text}");
    }
    assert_eq!(
        res.left_out,
        vec![
            xtask::corpus::targets::LeftOutEntry {
                path: "blake3_sse2_x86-64_unix.S".to_owned(),
                language: "not_a_compile".to_owned(),
            },
            xtask::corpus::targets::LeftOutEntry {
                path: "explicit.c".to_owned(),
                language: "assembler-with-cpp".to_owned(),
            },
            xtask::corpus::targets::LeftOutEntry {
                path: "preproc.cpp".to_owned(),
                language: "not_a_compile".to_owned(),
            },
            xtask::corpus::targets::LeftOutEntry {
                path: "precompiled.o".to_owned(),
                language: "not_a_compile".to_owned(),
            },
        ]
    );
    assert_eq!(
        xtask::corpus::targets::db_entries_left_out_text(&res.left_out).as_deref(),
        Some("db_entries_left_out=4(assembler-with-cpp:1,not_a_compile:3)")
    );

    // Slice filter (`filter_database_paths_with_plan`) leaves out the exact same entries.
    let (sliced, slice_left_out) = xtask::corpus::targets::filter_database_paths_with_plan(
        host_slip_exe(),
        &db,
        &[src.display().to_string()],
        &work,
    )
    .unwrap();
    assert_eq!(slice_left_out.len(), 4, "{slice_left_out:?}");
    let sliced_text = String::from_utf8(sliced).unwrap();
    assert!(sliced_text.contains("cl_tu.cpp") && sliced_text.contains("missing.cpp"));
    assert!(!sliced_text.contains("blake3_sse2_x86-64_unix.S"));
    assert!(!sliced_text.contains("preproc.cpp"));

    // Scratch dir created under `work` is cleaned up automatically.
    assert!(
        std::fs::read_dir(&work).unwrap().next().is_none(),
        "plan-filter scratch dir was not removed"
    );
}

/// WP-481 r3 F5 (kills mutant D: dropping `ex.detail.is_empty() ||` in
/// `left_out_label`): `slip plan` excludes `c++ -x "" -c a.cpp` as
/// `unsupported_language` with an empty detail; the left-out label must fall
/// back to `unsupported_language`, never an empty `()`.
#[test]
fn wp481_plan_filter_empty_x_value_is_labelled_unsupported_language() {
    let f = Fixture::empty("wp481-r3-empty-x");
    let src = f.path("src");
    let build = f.path("build");
    let work = f.path("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let a = src.join("a.cpp");
    std::fs::write(&a, "int a = 1;\n").unwrap();
    let a_s = json_escape(&a.display().to_string());
    let db = format!(
        "[\n  {{\"directory\":\"{}\",\"arguments\":[\"c++\",\"-x\",\"\",\"-c\",\"{a_s}\"],\"file\":\"{a_s}\"}}\n]\n",
        json_escape(&build.display().to_string()),
    );
    let units = std::collections::BTreeSet::from(["a.cpp".to_owned()]);
    let res = xtask::corpus::targets::filter_database_with_plan(
        host_slip_exe(),
        db.as_bytes(),
        &src,
        &units,
        &work,
    )
    .unwrap();
    assert_eq!(
        res.left_out,
        vec![xtask::corpus::targets::LeftOutEntry {
            path: "a.cpp".to_owned(),
            language: "unsupported_language".to_owned(),
        }]
    );
    assert_eq!(
        xtask::corpus::targets::db_entries_left_out_text(&res.left_out).as_deref(),
        Some("db_entries_left_out=1(unsupported_language)")
    );
    let (_, sliced) = xtask::corpus::targets::filter_database_paths_with_plan(
        host_slip_exe(),
        db.as_bytes(),
        &[src.display().to_string()],
        &work,
    )
    .unwrap();
    assert_eq!(sliced.len(), 1, "{sliced:?}");
    assert_eq!(sliced[0].language, "unsupported_language");
}

/// WP-481 r3 F5 (kills mutant G: removing the `!matches!(ran.status, 0 | 1)`
/// error check in `plan_excluded_entries`): when `slip plan` fails on an
/// unreadable database (exit 3, `not JSON`), the filter must report `slip plan`
/// failed with its exit status and stderr rather than only missing a plan line.
#[test]
fn wp481_plan_filter_failure_reports_exit_status_and_stderr() {
    let f = Fixture::empty("wp481-r3-plan-fails");
    let work = f.path("work");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let db = br#"[{"directory":"/c/build" "file":"/c/src/a.cpp"}]"#;
    let units = std::collections::BTreeSet::from(["a.cpp".to_owned()]);
    let err =
        xtask::corpus::targets::filter_database_with_plan(host_slip_exe(), db, &src, &units, &work)
            .unwrap_err();
    assert!(err.contains("`slip plan` failed (exit 3)"), "{err}");
    assert!(err.contains("not JSON"), "{err}");
    let err = xtask::corpus::targets::filter_database_paths_with_plan(
        host_slip_exe(),
        db,
        &[String::new()],
        &work,
    )
    .unwrap_err();
    assert!(err.contains("`slip plan` failed (exit 3)") && err.contains("not JSON"), "{err}");
}
