//! Real-cargo differential suite for `cargo xtask ci`'s `test` and `kiln` steps
//! (`docs/design/notes/258r-test-step-from-cargo.md` §9, WP-258 FR2/FR3).
//!
//! Kept in its own integration test binary so `cargo xtask ci --step test`
//! runs it concurrently with `xtask/tests/ci.rs` and `xtask/tests/ci_test_step.rs`.
//! Uses a single workspace root (`outer/ws`) with one `xtask` stub crate and
//! one shared `CARGO_TARGET_DIR`, switching `Cargo.toml` `members` /
//! `default-members` per case so Cargo compiles `xtask` and each test crate
//! once instead of rebuilding `xtask` for every workspace shape.

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::host_target_triple;
use common::{Fixture, PathAdj, make_script, wp258_run_ref_and_gate_path, write_xtask_stub};
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::ci::KILN_CRATES;
use xtask::test_runner;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn write_pkg(repo: &Path, name: &str, files: &[(&str, &str)]) {
    for (rel, text) in files {
        let p = repo.join(name).join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    }
}

fn select_ws(repo: &Path, members: &[&str], defaults: &[&str]) {
    let all_members: Vec<String> = std::iter::once("xtask")
        .chain(members.iter().copied())
        .map(|m| format!("\"{m}\""))
        .collect();
    let def_members: Vec<String> = defaults.iter().map(|m| format!("\"{m}\"")).collect();
    std::fs::write(
        repo.join("Cargo.toml"),
        format!(
            "[workspace]\nmembers = [{}]\ndefault-members = [{}]\nresolver = \"2\"\n",
            all_members.join(", "),
            def_members.join(", ")
        ),
    )
    .unwrap();
}

/// WP-258 (Design 258r §9 C1 + FR3 N-4): real-cargo differential matrix across
/// all 8 workspace shapes and all runner/config/target configurations —
/// including bare-name runners with relative `PATH` entries and empty `PATH`
/// entries across 3 workspaces. Asserts `gate says ci: ok` ⟺ `cargo test exit
/// status 0` with no per-case expected verdict hardcoded, while asserting
/// separately that both passing and failing outcomes occurred, every D case
/// ran deferred, and every P case ran plain.
#[test]
#[allow(clippy::too_many_lines, reason = "complete Design 258r §9 + FR3 N-4 differential matrix")]
fn wp258_differential_gate_equals_cargo_test() {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        Any,
        D,
        P,
    }

    let f = Fixture::empty("wp258-diff");
    let outer = f.root().canonicalize().unwrap();
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&empty_home).unwrap();
    let xtask_real = PathBuf::from(env!("CARGO_BIN_EXE_xtask"));
    let space_dir = outer.join("dir with space");
    std::fs::create_dir_all(&space_dir).unwrap();
    let xtask_space = space_dir.join("xtask");
    std::fs::copy(&xtask_real, &xtask_space).unwrap();
    std::fs::set_permissions(&xtask_space, std::fs::Permissions::from_mode(0o755)).unwrap();

    // Single workspace root (`outer/ws`) with one `xtask` stub crate and one
    // shared `CARGO_TARGET_DIR`: Cargo compiles `xtask` once across all cases.
    let shared_target = outer.join("shared-target");
    let ws = outer.join("ws");
    std::fs::create_dir_all(ws.join(".cargo")).unwrap();
    let alias_hdr = "[alias]\nxtask = \"run --quiet --package xtask --\"\n";
    std::fs::write(ws.join(".cargo/config.toml"), alias_hdr).unwrap();
    write_xtask_stub(&ws.join("xtask"));

    let triple = host_target_triple();
    let runner_var = test_runner::runner_env_var(&triple);
    let other_runner_var = if triple.starts_with("x86_64") {
        "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER"
    } else {
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER"
    };

    let mut saw_pass = 0usize;
    let mut saw_fail = 0usize;
    let mut saw_deferred = 0usize;
    let mut saw_plain = 0usize;

    let mut check_case = |label: &str,
                          cargo_home: &Path,
                          xtask_bin: &Path,
                          step: &str,
                          pkg_args: &[&str],
                          extra_env: &[(&str, OsString)],
                          path_adj: PathAdj<'_>,
                          mode: Mode| {
        let (ref_out, gate_out) = wp258_run_ref_and_gate_path(
            &ws,
            cargo_home,
            &empty_home,
            &shared_target,
            &outer,
            xtask_bin,
            step,
            pkg_args,
            extra_env,
            path_adj,
        );
        let ref_ok = ref_out.status.success();
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        let gate_stderr = String::from_utf8_lossy(&gate_out.stderr);
        let gate_ok = gate_out.status.success() && gate_stdout.contains("ci: ok\n");
        assert_eq!(
            gate_ok,
            ref_ok,
            "DIFFERENTIAL MISMATCH on `{label}`: ref_ok={ref_ok}, gate_ok={gate_ok}\n\
             --- ref stderr ---\n{}\n--- gate stdout ---\n{gate_stdout}\n--- gate stderr ---\n{gate_stderr}",
            String::from_utf8_lossy(&ref_out.stderr)
        );
        if ref_ok {
            saw_pass += 1;
        } else {
            saw_fail += 1;
        }
        let is_plain = gate_stdout.contains("note: running through cargo, serially");
        let is_deferred = gate_stdout.contains(&format!("{step}: running "));
        if is_plain {
            saw_plain += 1;
        }
        if is_deferred {
            saw_deferred += 1;
        }
        match mode {
            Mode::D => {
                assert!(
                    !is_plain && is_deferred,
                    "`{label}` marked D must run deferred:\n{gate_stdout}"
                );
            }
            Mode::P => {
                assert!(is_plain, "`{label}` marked P must run plain:\n{gate_stdout}");
                if gate_ok {
                    assert!(
                        gate_stdout.contains("; cargo test)"),
                        "`{label}` plain ok line missing `; cargo test)`:\n{gate_stdout}"
                    );
                }
            }
            Mode::Any => {}
        }
    };

    let clean_home = outer.join("clean_home");
    std::fs::create_dir_all(&clean_home).unwrap();

    // Workspace 1: lib, bin, integration tests (passing; failing unit; failing
    // integration), compiled once and toggled by marker files.
    {
        let fail_unit = outer.join("w1_fail_unit");
        let fail_it = outer.join("w1_fail_it");
        let lib_rs = format!(
            "pub fn one() -> i32 {{ 1 }}\n\
             #[test]\nfn u() {{ assert!(!std::path::Path::new(\"{}\").exists()); }}\n",
            fail_unit.display()
        );
        let it_rs = format!(
            "#[test]\nfn it() {{ assert!(!std::path::Path::new(\"{}\").exists()); }}\n",
            fail_it.display()
        );
        write_pkg(
            &ws,
            "w1",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w1\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", &lib_rs),
                ("src/main.rs", "fn main() {}\n#[test]\nfn b() { assert_eq!(w1::one(), 1); }\n"),
                ("tests/it.rs", &it_rs),
            ],
        );
        select_ws(&ws, &["w1"], &["w1"]);
        check_case("ws1-pass", &clean_home, &xtask_real, "test", &[], &[], PathAdj::Keep, Mode::D);
        std::fs::write(&fail_unit, "1").unwrap();
        check_case(
            "ws1-fail-unit",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
        std::fs::remove_file(&fail_unit).unwrap();
        std::fs::write(&fail_it, "1").unwrap();
        check_case(
            "ws1-fail-it",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
        std::fs::remove_file(&fail_it).unwrap();
    }

    // Workspace 2: link-failing example; example with `test = true` and failing
    // test; bench that does not compile (cargo test passes!).
    {
        write_pkg(
            &ws,
            "w2a",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w2a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                (
                    "examples/ex.rs",
                    "unsafe extern \"C\" { fn missing_sym_w2a(); }\nfn main() { unsafe { missing_sym_w2a() }; }\n",
                ),
            ],
        );
        select_ws(&ws, &["w2a"], &["w2a"]);
        check_case(
            "ws2-link-fail-example",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::Any,
        );

        write_pkg(
            &ws,
            "w2b",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w2b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [[example]]\nname = \"extest\"\ntest = true\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                ("examples/extest.rs", "fn main() {}\n#[test]\nfn bad() { assert!(false); }\n"),
            ],
        );
        select_ws(&ws, &["w2b"], &["w2b"]);
        check_case(
            "ws2-example-test-true",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );

        write_pkg(
            &ws,
            "w2c",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w2c\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [[bench]]\nname = \"broken\"\nharness = false\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                ("benches/broken.rs", "this does not compile at all !!!\n"),
            ],
        );
        select_ws(&ws, &["w2c"], &["w2c"]);
        check_case(
            "ws2-broken-bench",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
    }

    // Workspace 3: `harness = false`: exits 0; exits 1; treats unknown args as
    // filters — compiled once and controlled by `w3_mode.txt`.
    {
        let mode_file = outer.join("w3_mode.txt");
        let h_rs = format!(
            "fn main() {{\n\
                 let m = std::fs::read_to_string(\"{}\").unwrap_or_default();\n\
                 match m.trim() {{\n\
                     \"ok\" => {{}}\n\
                     \"fail\" => std::process::exit(1),\n\
                     \"strict\" => if std::env::args().skip(1).any(|a| a == \"--show-output\") {{ std::process::exit(2); }},\n\
                     other => panic!(\"unknown mode {{other}}\"),\n\
                 }}\n\
             }}\n",
            mode_file.display()
        );
        write_pkg(
            &ws,
            "w3",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w3\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [[test]]\nname = \"h\"\nharness = false\n",
                ),
                ("tests/h.rs", &h_rs),
            ],
        );
        select_ws(&ws, &["w3"], &["w3"]);
        for (tag, mode_val) in [
            ("ws3-harness-ok", "ok"),
            ("ws3-harness-fail", "fail"),
            ("ws3-harness-strict-args", "strict"),
        ] {
            std::fs::write(&mode_file, mode_val).unwrap();
            check_case(tag, &clean_home, &xtask_real, "test", &[], &[], PathAdj::Keep, Mode::D);
        }
        std::fs::write(&mode_file, "ok").unwrap();
    }

    // Workspace 4: build script with rustc-env (incl. CARGO_PKG_NAME), links,
    // link-search inside OUT_DIR vs outside target dir, plus resolver-2 double run.
    {
        let out_lib = outer.join("ws4-outside-lib");
        std::fs::create_dir_all(&out_lib).unwrap();
        std::fs::write(out_lib.join("o.c"), "int o_val(void) { return 7; }\n").unwrap();
        assert!(
            Command::new("cc")
                .args(["-shared", "-fPIC", "-o"])
                .arg(out_lib.join("libo.so"))
                .arg(out_lib.join("o.c"))
                .status()
                .unwrap()
                .success()
        );
        write_pkg(
            &ws,
            "w4p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w4p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     links = \"w4l\"\n[features]\nextra = []\n",
                ),
                (
                    "build.rs",
                    "use std::process::Command;\n\
                     fn main() {\n\
                         let out = std::env::var(\"OUT_DIR\").unwrap();\n\
                         let c = format!(\"{out}/i.c\");\n\
                         std::fs::write(&c, \"int i_val(void) { return 9; }\\n\").unwrap();\n\
                         let so = format!(\"{out}/libi.so\");\n\
                         assert!(Command::new(\"cc\").args([\"-shared\", \"-fPIC\", \"-o\", &so, &c]).status().unwrap().success());\n\
                         println!(\"cargo:rustc-link-search=native={out}\");\n\
                         println!(\"cargo:rustc-link-lib=dylib=i\");\n\
                         println!(\"cargo:rustc-env=CARGO_PKG_NAME=over\");\n\
                         println!(\"cargo:rustc-env=W4FEAT={}\", std::env::var(\"CARGO_FEATURE_EXTRA\").is_ok());\n\
                     }\n",
                ),
                (
                    "src/lib.rs",
                    "unsafe extern \"C\" { fn i_val() -> i32; }\n\
                     pub fn f() -> &'static str { env!(\"W4FEAT\") }\n\
                     #[test]\nfn ok() {\n\
                         assert_eq!(unsafe { i_val() }, 9);\n\
                         assert_eq!(std::env::var(\"CARGO_PKG_NAME\").unwrap(), \"w4p\");\n\
                         assert_eq!(std::env::var(\"OUT_DIR\").unwrap(), env!(\"OUT_DIR\"));\n\
                         assert_eq!(std::env::var(\"W4FEAT\").unwrap(), env!(\"W4FEAT\"));\n\
                     }\n",
                ),
            ],
        );
        write_pkg(
            &ws,
            "w4q",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w4q\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [dependencies]\nw4p = { path = \"../w4p\" }\n\
                     [build-dependencies]\nw4p = { path = \"../w4p\", features = [\"extra\"] }\n",
                ),
                ("build.rs", "fn main() { let _ = w4p::f(); }\n"),
                ("src/lib.rs", "#[test]\nfn q_ok() { assert_eq!(w4p::f(), \"false\"); }\n"),
            ],
        );
        select_ws(&ws, &["w4p", "w4q"], &["w4p", "w4q"]);
        check_case(
            "ws4-build-in-and-double-run",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );

        let build_out = format!(
            "fn main() {{\n\
                 println!(\"cargo:rustc-link-search=native={}\");\n\
                 println!(\"cargo:rustc-link-lib=dylib=o\");\n\
             }}\n",
            out_lib.display()
        );
        write_pkg(
            &ws,
            "w4out",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w4out\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("build.rs", &build_out),
                (
                    "src/lib.rs",
                    "unsafe extern \"C\" { fn o_val() -> i32; }\n\
                     #[test]\nfn links() { assert_eq!(unsafe { o_val() }, 7); }\n",
                ),
            ],
        );
        select_ws(&ws, &["w4out"], &["w4out"]);
        check_case(
            "ws4-build-outside",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
    }

    // Workspace 5: doc tests (failing; should_panic + compile_fail + edition 2024;
    // bin-only; doctest = false).
    {
        write_pkg(
            &ws,
            "w5a",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w5a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                (
                    "src/lib.rs",
                    "/// ```\n/// assert!(false);\n/// ```\npub fn f() {}\n#[test]\nfn u() {}\n",
                ),
            ],
        );
        select_ws(&ws, &["w5a"], &["w5a"]);
        check_case(
            "ws5-doc-fail",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );

        write_pkg(
            &ws,
            "w5b",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w5b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                (
                    "src/lib.rs",
                    "/// ```should_panic\n/// panic!(\"expected\");\n/// ```\n\
                     /// ```compile_fail\n/// let x: i32 = \"not an int\";\n/// ```\n\
                     pub fn g() {}\n#[test]\nfn u() {}\n",
                ),
            ],
        );
        select_ws(&ws, &["w5b"], &["w5b"]);
        check_case(
            "ws5-doc-should-panic-compile-fail",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );

        write_pkg(
            &ws,
            "w5c",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w5c\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/main.rs", "fn main() {}\n#[test]\nfn b() {}\n"),
            ],
        );
        select_ws(&ws, &["w5c"], &["w5c"]);
        check_case(
            "ws5-bin-only",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );

        write_pkg(
            &ws,
            "w5d",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w5d\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [lib]\ndoctest = false\n",
                ),
                (
                    "src/lib.rs",
                    "/// ```\n/// assert!(false);\n/// ```\npub fn h() {}\n#[test]\nfn u() {}\n",
                ),
            ],
        );
        select_ws(&ws, &["w5d"], &["w5d"]);
        check_case(
            "ws5-doctest-false",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
    }

    // Workspace 6: required-features test that would fail; test = false target;
    // proc-macro crate with tests.
    {
        write_pkg(
            &ws,
            "w6a",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w6a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [features]\nnever_on = []\n\
                     [[test]]\nname = \"req\"\nrequired-features = [\"never_on\"]\n\
                     [[test]]\nname = \"disabled\"\ntest = false\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                ("tests/req.rs", "#[test]\nfn boom() { assert!(false); }\n"),
                ("tests/disabled.rs", "fn main() { panic!(\"must not run\"); }\n"),
            ],
        );
        write_pkg(
            &ws,
            "w6pm",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w6pm\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [lib]\nproc-macro = true\n",
                ),
                ("src/lib.rs", "extern crate proc_macro;\n#[test]\nfn pm_ok() {}\n"),
            ],
        );
        select_ws(&ws, &["w6a", "w6pm"], &["w6a", "w6pm"]);
        check_case(
            "ws6-features-test-false-procmacro",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
    }

    // Workspace 7: two packages with a test of the same name; default-members
    // selecting one while the other fails; and `-p` (`kiln` step shape).
    {
        for pkg in ["p1", "p2"] {
            write_pkg(
                &ws,
                pkg,
                &[
                    (
                        "Cargo.toml",
                        &format!(
                            "[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
                        ),
                    ),
                    ("src/lib.rs", ""),
                    ("tests/shared.rs", "#[test]\nfn same_name() {}\n"),
                ],
            );
        }
        write_pkg(
            &ws,
            "failing_other",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"failing_other\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn fail_unselected() { assert!(false); }\n"),
            ],
        );
        for &kc in KILN_CRATES {
            write_pkg(
                &ws,
                kc,
                &[
                    (
                        "Cargo.toml",
                        &format!(
                            "[package]\nname = \"{kc}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"
                        ),
                    ),
                    ("src/lib.rs", "#[test]\nfn k_ok() {}\n"),
                ],
            );
        }
        let mut w7_members = vec!["p1", "p2", "failing_other"];
        w7_members.extend_from_slice(KILN_CRATES);
        select_ws(&ws, &w7_members, &["p1", "p2"]);
        check_case(
            "ws7-default-members-same-name",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
        let kiln_pkg_args: Vec<&str> = KILN_CRATES.iter().flat_map(|c| ["-p", c]).collect();
        check_case(
            "ws7-kiln-p-selects-passing",
            &clean_home,
            &xtask_real,
            "kiln",
            &kiln_pkg_args,
            &[],
            PathAdj::Keep,
            Mode::D,
        );
    }

    // Workspace 8: cwd == manifest dir, env! == runtime, SLIP_CI_TEST_PLAN absent,
    // runner var restored to original value, and a test that invokes `cargo` itself.
    {
        let w8_runner = outer.join("w8-runner.sh");
        make_script(&w8_runner, "exec \"$@\"\n");
        let w8_runner_val = format!("{} --orig", w8_runner.display());
        let w8_runner_esc = json_escape(&w8_runner_val);
        let lib_rs = format!(
            "#[test]\nfn check_env_cwd_and_cargo() {{\n\
                 assert_eq!(std::env::current_dir().unwrap(), std::path::Path::new(env!(\"CARGO_MANIFEST_DIR\")));\n\
                 assert_eq!(std::env::var(\"CARGO_PKG_NAME\").unwrap(), env!(\"CARGO_PKG_NAME\"));\n\
                 assert_eq!(std::env::var(\"CARGO_PKG_VERSION\").unwrap(), env!(\"CARGO_PKG_VERSION\"));\n\
                 assert!(std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none());\n\
                 assert_eq!(std::env::var(\"{runner_var}\").unwrap(), \"{w8_runner_esc}\");\n\
                 let st = std::process::Command::new(std::env::var_os(\"CARGO\").unwrap())\n\
                     .arg(\"--version\").status().unwrap();\n\
                 assert!(st.success());\n\
             }}\n"
        );
        write_pkg(
            &ws,
            "w8",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"w8\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", &lib_rs),
            ],
        );
        select_ws(&ws, &["w8"], &["w8"]);
        check_case(
            "ws8-cwd-env-restore-nested-cargo",
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[(&runner_var, OsString::from(&w8_runner_val))],
            PathAdj::Keep,
            Mode::D,
        );
    }

    // --- Configurations matrix on `tiny` ---
    write_pkg(
        &ws,
        "tiny",
        &[
            ("Cargo.toml", "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
            ("src/lib.rs", "#[test]\nfn ok() { assert_eq!(1 + 1, 2); }\n"),
        ],
    );
    select_ws(&ws, &["tiny"], &["tiny"]);

    let r_pass = outer.join("runners/pass.sh");
    let r_args = outer.join("runners/args.sh");
    let r_bare_dir = outer.join("runners/bare_bin");
    let r_bare = r_bare_dir.join("wp258-bare-runner");
    let r_rel = ws.join("rel.sh");
    let r_exit3 = outer.join("runners/exit3.sh");
    let r_noop = outer.join("runners/noop.sh");
    let r_parent_rel = outer.join("parent_rel.sh");
    make_script(&r_pass, "exec \"$@\"\n");
    make_script(&r_args, "[ \"$1\" = --flag ] || exit 9; shift; exec \"$@\"\n");
    make_script(&r_bare, "exec \"$@\"\n");
    make_script(&r_rel, "exec \"$@\"\n");
    make_script(&r_exit3, "exit 3\n");
    make_script(&r_noop, "exit 0\n");
    make_script(&r_parent_rel, "exec \"$@\"\n");

    let cfg_home = outer.join("cfg_home");
    std::fs::create_dir_all(&cfg_home).unwrap();
    let reset_configs = || {
        let _ = std::fs::remove_file(outer.join(".cargo/config.toml"));
        let _ = std::fs::remove_file(ws.join(".cargo/extra.toml"));
        let _ = std::fs::remove_file(cfg_home.join("config.toml"));
        std::fs::write(ws.join(".cargo/config.toml"), alias_hdr).unwrap();
    };

    // Env-based configurations.
    reset_configs();
    check_case("cfg-no-runner", &cfg_home, &xtask_real, "test", &[], &[], PathAdj::Keep, Mode::D);
    check_case(
        "cfg-var-abs",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_pass.as_os_str().to_os_string())],
        PathAdj::Keep,
        Mode::D,
    );
    check_case(
        "cfg-var-with-args",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from(format!("{} --flag", r_args.display())))],
        PathAdj::Keep,
        Mode::D,
    );
    check_case(
        "cfg-var-nbsp",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from(format!("{}\u{00a0}--flag", r_args.display())))],
        PathAdj::Keep,
        Mode::D,
    );
    check_case(
        "cfg-var-bare-on-path",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from("wp258-bare-runner"))],
        PathAdj::PrependDir(&r_bare_dir),
        Mode::D,
    );
    check_case(
        "cfg-var-rel-fallback",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from("./rel.sh"))],
        PathAdj::Keep,
        Mode::P,
    );
    check_case(
        "cfg-var-empty",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from(""))],
        PathAdj::Keep,
        Mode::Any,
    );
    check_case(
        "cfg-var-whitespace-only",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from("   "))],
        PathAdj::Keep,
        Mode::Any,
    );
    check_case(
        "cfg-var-other-triple",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(other_runner_var, r_exit3.as_os_str().to_os_string())],
        PathAdj::Keep,
        Mode::D,
    );
    check_case(
        "cfg-var-exit3",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_exit3.as_os_str().to_os_string())],
        PathAdj::Keep,
        Mode::D,
    );
    check_case(
        "cfg-var-noop-exit0",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_noop.as_os_str().to_os_string())],
        PathAdj::Keep,
        Mode::D,
    );
    check_case(
        "cfg-build-target-env",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[("CARGO_BUILD_TARGET", OsString::from(&triple))],
        PathAdj::Keep,
        Mode::D,
    );
    check_case(
        "cfg-xtask-space-path",
        &cfg_home,
        &xtask_space,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::P,
    );

    // FR3 N-4: bare-name runner with BOTH a relative `PATH` entry AND an empty
    // `PATH` entry across 3 distinct workspaces (`tiny`, `w1`, `w3`).
    // In every workspace, the package-local script exits 9 while nothing exists
    // at workspace root and the later absolute fallback exits 0, so any gate
    // pre-search from workspace root picks the absolute fallback and inverts
    // the verdict.
    let abs_decoy_dir = outer.join("runners/n4_abs_decoy");
    make_script(&abs_decoy_dir.join("wp258-n4-rel"), "exit 0\n");
    make_script(&abs_decoy_dir.join("wp258-n4-empty"), "exit 0\n");
    let rel_path_prefix = format!("tools:{}:", abs_decoy_dir.display());
    let empty_path_prefix = format!(":{}:", abs_decoy_dir.display());
    for pkg in ["tiny", "w1", "w3"] {
        make_script(&ws.join(pkg).join("tools/wp258-n4-rel"), "exit 9\n");
        make_script(&ws.join(pkg).join("wp258-n4-empty"), "exit 9\n");
        select_ws(&ws, &[pkg], &[pkg]);
        check_case(
            &format!("n4-rel-path-{pkg}"),
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[(&runner_var, OsString::from("wp258-n4-rel"))],
            PathAdj::PrependRaw(&rel_path_prefix),
            Mode::D,
        );
        check_case(
            &format!("n4-empty-path-{pkg}"),
            &clean_home,
            &xtask_real,
            "test",
            &[],
            &[(&runner_var, OsString::from("wp258-n4-empty"))],
            PathAdj::PrependRaw(&empty_path_prefix),
            Mode::D,
        );
    }

    // File-based configurations on `tiny`.
    select_ws(&ws, &["tiny"], &["tiny"]);
    reset_configs();
    std::fs::write(
        ws.join(".cargo/config.toml"),
        format!("{alias_hdr}[target.{triple}]\nrunner = \"{}\"\n", r_pass.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-triple",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::Any,
    );

    reset_configs();
    std::fs::write(
        ws.join(".cargo/config.toml"),
        format!("{alias_hdr}[target.'cfg(all())']\nrunner = \"{}\"\n", r_pass.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-cfg-all",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::P,
    );

    // Both a file `cfg` runner and the env variable -> D (env beats file cfg!).
    check_case(
        "cfg-file-cfg-and-var",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_pass.as_os_str().to_os_string())],
        PathAdj::Keep,
        Mode::D,
    );

    // Runner reached through `include`.
    reset_configs();
    std::fs::write(
        ws.join(".cargo/config.toml"),
        format!("include = [\"extra.toml\"]\n{alias_hdr}"),
    )
    .unwrap();
    std::fs::write(
        ws.join(".cargo/extra.toml"),
        format!("[target.{triple}]\nrunner = \"{}\"\n", r_pass.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-include",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::Any,
    );

    // Relative runner in a parent directory's config (`outer/.cargo/config.toml`).
    reset_configs();
    std::fs::create_dir_all(outer.join(".cargo")).unwrap();
    std::fs::write(
        outer.join(".cargo/config.toml"),
        format!("[target.{triple}]\nrunner = \"parent_rel.sh\"\n"),
    )
    .unwrap();
    check_case(
        "cfg-file-parent-rel",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::Any,
    );

    // Runner in `$CARGO_HOME/config.toml` + array runner.
    reset_configs();
    std::fs::write(
        cfg_home.join("config.toml"),
        format!("[target.{triple}]\nrunner = [\"{}\", \"--flag\"]\n", r_args.display()),
    )
    .unwrap();
    check_case(
        "cfg-home-array-runner",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::Any,
    );

    // File triple runner that exits 3 (runs in place in B -> B_ok == false -> fails!).
    reset_configs();
    std::fs::write(
        cfg_home.join("config.toml"),
        format!("[target.{triple}]\nrunner = \"{}\"\n", r_exit3.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-triple-exit3",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::Any,
    );

    // `[build] target` in a file + UTF-8 BOM + `\x41` escape.
    reset_configs();
    std::fs::write(
        ws.join(".cargo/config.toml"),
        format!("\u{feff}{alias_hdr}[build]\ntarget = \"{triple}\"\n[xtask_note]\nv = \"\\x41\"\n"),
    )
    .unwrap();
    check_case(
        "cfg-file-build-target-bom-hex",
        &cfg_home,
        &xtask_real,
        "test",
        &[],
        &[],
        PathAdj::Keep,
        Mode::D,
    );

    assert!(
        saw_pass > 0 && saw_fail > 0,
        "corpus must hold both outcomes: pass={saw_pass} fail={saw_fail}"
    );
    assert!(
        saw_deferred > 0 && saw_plain > 0,
        "corpus must exercise both modes: deferred={saw_deferred} plain={saw_plain}"
    );
}
