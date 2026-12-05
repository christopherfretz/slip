//! Re-check 3 of WP-283 (closing round): variants of "the process rule can be
//! switched off by a lever the gate doesn't see", and the manifest parser's
//! failure modes. Real-Clippy evidence is in `.build/review-283/r3/`.
mod common;

use common::Fixture;
use std::ffi::OsString;
use std::process::Command;
use xtask::ci;

fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

/// rustc expands `@file` arguments; with `-Aclippy::disallowed_methods` in
/// the file, a real Clippy under `-D warnings` accepts a test that runs
/// `clang++-19` directly (rc=0). Preflight does not look inside the file.
#[test]
fn zz_review283r3_preflight_refuses_a_rustc_argument_file() {
    let host = ci::HostInfo::default();
    let env = ci::StepEnv::from_vars(
        [(OsString::from("RUSTFLAGS"), OsString::from("@/nonexistent/flags"))],
        None,
        4,
    );
    assert!(
        ci::check_preflight(&host, &env).iter().any(|m| m.starts_with("preflight: RUSTFLAGS ")),
        "an @argfile in RUSTFLAGS passed preflight"
    );
}

/// `build.rustc-wrapper` in a Cargo configuration file reaches the clippy
/// step (real Clippy with a wrapper that appends `-A
/// clippy::disallowed_methods`: rc=0). An empty `RUSTC_WRAPPER` is Cargo's
/// opt-out and closed it in the same fixture (rc=101), as the empty
/// `RUSTFLAGS` default already shadows config-file rustflags.
#[test]
fn zz_review283r3_gate_env_shadows_config_file_wrappers() {
    let env = ci::StepEnv::from_vars(std::iter::empty::<(OsString, OsString)>(), None, 4);
    assert_eq!(
        env.gate_env.iter().find(|(k, _)| k == "RUSTC_WRAPPER").map(|(_, v)| v.clone()),
        Some(OsString::new()),
        "the gate environment does not shadow a configured rustc wrapper"
    );
}

/// `include!` pulls items, attributes included, from a file outside the test
/// tree into a test crate, like `#[path]`.
#[test]
fn zz_review283r3_include_macro_file_is_scanned() {
    let f = Fixture::new("zz-r3-include");
    f.write("crates/a/tests/inc.rs", "include!(\"../support/launch.rs\");\n");
    f.write(
        "crates/a/support/launch.rs",
        "#[allow(clippy::disallowed_methods)]\npub fn f() { let _ = std::process::Command::new(\"clang++-19\"); }\n",
    );
    assert!(
        lint(&f).iter().any(|v| v.starts_with("crates/a/support/launch.rs:1: oracle-spawn")),
        "{:?}",
        lint(&f)
    );
}

/// `#[cfg_attr(test, path = ..)]` links a module file like `#[path]`.
#[test]
fn zz_review283r3_cfg_attr_path_module_is_scanned() {
    let f = Fixture::new("zz-r3-cfg-attr-path");
    f.write(
        "crates/a/tests/linked.rs",
        "#[cfg_attr(test, path = \"../support/launch.rs\")]\nmod launch;\n",
    );
    f.write("crates/a/support/launch.rs", "#[allow(clippy::disallowed_methods)]\npub fn f() {}\n");
    assert!(
        lint(&f).iter().any(|v| v.starts_with("crates/a/support/launch.rs:1: oracle-spawn")),
        "{:?}",
        lint(&f)
    );
}

/// The manifest parser fails closed when python3 is missing, too old for
/// `tomllib`, or answers with no JSON. Runs the `lint` CLI with only a fake
/// `python3` (or none) on `PATH`.
fn lint_cli_with_python(f: &Fixture, python: Option<&str>) -> (bool, String) {
    let bin = f.path("fakebin");
    std::fs::create_dir_all(&bin).unwrap();
    if let Some(body) = python {
        common::make_script(&bin.join("python3"), body);
    }
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env_clear()
        .env("PATH", &bin)
        .env("CARGO_MANIFEST_DIR", f.path("xtask"))
        .current_dir(f.root())
        .arg("lint")
        .output()
        .unwrap();
    let text =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

#[test]
fn zz_review283r3_manifest_parser_fails_closed() {
    let real = xtask::corpus::find_tool("python3", std::env::var_os("PATH").as_deref()).unwrap();
    let old = format!(
        "exec {} -I -S -c 'import sys; sys.modules[\"tomllib\"] = None; code = sys.argv[4]; \
         sys.argv = [\"-c\"] + sys.argv[5:]; exec(compile(code, \"<c>\", \"exec\"))' \"$@\"\n",
        real.display()
    );
    let control = Fixture::new("zz-r3-python-control");
    let (ok, text) =
        lint_cli_with_python(&control, Some(&format!("exec {} \"$@\"\n", real.display())));
    assert!(ok, "control: the real python3 behind the fake PATH must pass\n{text}");
    for (case, python) in [
        ("missing", None),
        ("exit 1", Some("exit 1\n")),
        ("no output", Some("exit 0\n")),
        ("not JSON", Some("echo nope\n")),
        ("python older than 3.11 (no tomllib)", Some(old.as_str())),
    ] {
        let f = Fixture::new("zz-r3-python");
        let (ok, text) = lint_cli_with_python(&f, python);
        assert!(!ok, "{case}: lint passed\n{text}");
        assert!(text.contains("Cargo.toml: oracle-spawn"), "{case}: {text}");
    }
}

/// A parser that exits 0 with fewer records than manifests passes: the
/// record count is not checked against the files given.
#[test]
fn zz_review283r3_manifest_parser_record_count_is_checked() {
    let f = Fixture::new("zz-r3-python-empty");
    f.write(
        "Cargo.toml",
        &format!(
            "{}\n[workspace.lints.clippy]\ndisallowed_methods = \"allow\"\n",
            std::fs::read_to_string(f.path("Cargo.toml")).unwrap()
        ),
    );
    let (ok, text) = lint_cli_with_python(&f, Some("echo '[]'\n"));
    assert!(!ok, "lint passed with an empty record list\n{text}");
}
