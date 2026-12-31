//! Real-cargo differential suite for `cargo xtask ci`'s `test` and `kiln` steps
//! (`docs/design/notes/258r-test-step-from-cargo.md` §9, WP-258 FR2/FR3;
//! `docs/design/notes/258r2-test-step-accounting.md` §7 and §9 item 1).
//!
//! Kept in its own integration test binary so `cargo xtask ci --step test`
//! runs it concurrently with `xtask/tests/ci.rs` and `xtask/tests/ci_test_step.rs`.
//! The matrix ([`ROWS`]) is split into four lanes that libtest runs side by
//! side; each lane is one `#[test]` with its own workspace root (`outer/ws`,
//! one `xtask` stub crate) and its own `CARGO_TARGET_DIR`, switching
//! `Cargo.toml` `members` / `default-members` per case so Cargo compiles
//! `xtask` and each test crate once per lane. Every row is in exactly one
//! lane (`wp258_differential_lanes_hold_the_table`).

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::{host_target_triple, write_proxy_slip_cli};
use common::{
    Fixture, PathAdj, make_script, wp258_ref_and_gate_envs, wp258_run_ref_and_gate_path,
    write_xtask_stub,
};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use xtask::ci::KILN_CRATES;
use xtask::test_runner::{self, OPT_LEVEL_EXCEPTIONS};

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
    // The gate requires the level of its row from a crate of that name.
    let levels: Vec<String> = OPT_LEVEL_EXCEPTIONS
        .iter()
        .filter(|row| members.contains(&row.krate))
        .map(|row| {
            format!(
                "[profile.dev.package.{}]
opt-level = {}
",
                row.krate, row.opt_level
            )
        })
        .collect();
    std::fs::write(
        repo.join("Cargo.toml"),
        format!(
            "[workspace]\nmembers = [{}]\ndefault-members = [{}]\nresolver = \"2\"\n{}",
            all_members.join(", "),
            def_members.join(", "),
            levels.concat()
        ),
    )
    .unwrap();
}

/// Every row of the matrix and its lane. A row is one comparison of the
/// gate's verdict with the reference's; the lanes run exactly their rows
/// (`Lane::finish`) and together hold the table, each row once.
const ROWS: &[(&str, &str)] = &[
    ("a", "ws1-pass"),
    ("a", "ws1-fail-unit"),
    ("a", "ws1-fail-it"),
    ("a", "ws2-link-fail-example"),
    ("a", "ws2-example-test-true"),
    ("a", "ws2-broken-bench"),
    ("a", "ws3-harness-ok"),
    ("a", "ws3-harness-fail"),
    ("a", "ws3-harness-strict-args"),
    ("a", "ws4-build-in-and-double-run"),
    ("a", "ws4-build-outside"),
    ("a", "n4-rel-path-tiny"),
    ("a", "n4-empty-path-tiny"),
    ("a", "n4-rel-path-w1"),
    ("a", "n4-empty-path-w1"),
    ("a", "n4-rel-path-w3"),
    ("a", "n4-empty-path-w3"),
    ("b", "ws5-doc-fail"),
    ("b", "ws5-doc-should-panic-compile-fail"),
    ("b", "ws5-bin-only"),
    ("b", "ws5-doctest-false"),
    ("b", "ws6-features-test-false-procmacro"),
    ("b", "ws7-default-members-same-name"),
    ("b", "ws7-kiln-p-selects-passing"),
    ("b", "ws8-cwd-env-restore-nested-cargo"),
    ("b", "sig-abort-no-runner-deferred"),
    ("b", "sig-abort-no-runner-plain"),
    ("b", "sig-abort-exec-runner-deferred"),
    ("b", "sig-abort-exec-runner-plain"),
    ("b", "sig-abort-shell-runner-deferred"),
    ("b", "sig-abort-shell-runner-plain"),
    ("b", "sig-self-sigkill-no-runner-deferred"),
    ("b", "sig-self-sigkill-no-runner-plain"),
    ("b", "sig-self-sigkill-exec-runner-deferred"),
    ("b", "sig-self-sigkill-exec-runner-plain"),
    ("b", "sig-self-sigkill-shell-runner-deferred"),
    ("b", "sig-self-sigkill-shell-runner-plain"),
    ("b", "sig-child-sigkill-exit0-no-runner-deferred"),
    ("b", "sig-child-sigkill-exit0-no-runner-plain"),
    ("b", "sig-child-sigkill-exit0-exec-runner-deferred"),
    ("b", "sig-child-sigkill-exit0-exec-runner-plain"),
    ("b", "sig-child-sigkill-exit0-shell-runner-deferred"),
    ("b", "sig-child-sigkill-exit0-shell-runner-plain"),
    ("c", "cfg-no-runner"),
    ("c", "cfg-var-abs"),
    ("c", "cfg-var-with-args"),
    ("c", "cfg-var-nbsp"),
    ("c", "cfg-var-bare-on-path"),
    ("c", "cfg-var-rel-fallback"),
    ("c", "cfg-var-empty"),
    ("c", "cfg-var-whitespace-only"),
    ("c", "cfg-var-other-triple"),
    ("c", "cfg-var-exit3"),
    ("c", "cfg-var-noop-exit0"),
    ("c", "cfg-build-target-env"),
    ("c", "cfg-xtask-space-path"),
    ("c", "cfg-file-triple"),
    ("c", "cfg-file-cfg-all"),
    ("c", "cfg-file-cfg-and-var"),
    ("c", "cfg-file-include"),
    ("c", "cfg-file-parent-rel"),
    ("c", "cfg-home-array-runner"),
    ("c", "cfg-file-triple-exit3"),
    ("c", "cfg-file-build-target-bom-hex"),
    ("d", "stdin-eof-required-no-runner-deferred-pipe-data"),
    ("d", "stdin-eof-required-no-runner-deferred-closed"),
    ("d", "stdin-eof-required-no-runner-deferred-dev-null"),
    ("d", "stdin-eof-required-no-runner-plain-pipe-data"),
    ("d", "stdin-eof-required-no-runner-plain-closed"),
    ("d", "stdin-eof-required-no-runner-plain-dev-null"),
    ("d", "stdin-eof-required-exec-runner-deferred-pipe-data"),
    ("d", "stdin-eof-required-exec-runner-deferred-closed"),
    ("d", "stdin-eof-required-exec-runner-deferred-dev-null"),
    ("d", "stdin-eof-required-exec-runner-plain-pipe-data"),
    ("d", "stdin-eof-required-exec-runner-plain-closed"),
    ("d", "stdin-eof-required-exec-runner-plain-dev-null"),
    ("d", "stdin-eof-required-shell-runner-deferred-pipe-data"),
    ("d", "stdin-eof-required-shell-runner-deferred-closed"),
    ("d", "stdin-eof-required-shell-runner-deferred-dev-null"),
    ("d", "stdin-eof-required-shell-runner-plain-pipe-data"),
    ("d", "stdin-eof-required-shell-runner-plain-closed"),
    ("d", "stdin-eof-required-shell-runner-plain-dev-null"),
    ("d", "stdin-eof-forbidden-no-runner-deferred-pipe-data"),
    ("d", "stdin-eof-forbidden-no-runner-deferred-closed"),
    ("d", "stdin-eof-forbidden-no-runner-deferred-dev-null"),
    ("d", "stdin-eof-forbidden-no-runner-plain-pipe-data"),
    ("d", "stdin-eof-forbidden-no-runner-plain-closed"),
    ("d", "stdin-eof-forbidden-no-runner-plain-dev-null"),
    ("d", "stdin-eof-forbidden-exec-runner-deferred-pipe-data"),
    ("d", "stdin-eof-forbidden-exec-runner-deferred-closed"),
    ("d", "stdin-eof-forbidden-exec-runner-deferred-dev-null"),
    ("d", "stdin-eof-forbidden-exec-runner-plain-pipe-data"),
    ("d", "stdin-eof-forbidden-exec-runner-plain-closed"),
    ("d", "stdin-eof-forbidden-exec-runner-plain-dev-null"),
    ("d", "stdin-eof-forbidden-shell-runner-deferred-pipe-data"),
    ("d", "stdin-eof-forbidden-shell-runner-deferred-closed"),
    ("d", "stdin-eof-forbidden-shell-runner-deferred-dev-null"),
    ("d", "stdin-eof-forbidden-shell-runner-plain-pipe-data"),
    ("d", "stdin-eof-forbidden-shell-runner-plain-closed"),
    ("d", "stdin-eof-forbidden-shell-runner-plain-dev-null"),
];

/// The rows of the matrix before WP-258 fix round 4 (FR3's one `#[test]`):
/// the lanes moved them, none was dropped.
const FR3_ROWS: usize = 46;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Any,
    D,
    P,
}

/// One lane: its own fixture, workspace root and target directory, and the
/// rows it ran.
struct Lane {
    name: &'static str,
    _f: Fixture,
    outer: PathBuf,
    ws: PathBuf,
    shared_target: PathBuf,
    empty_home: PathBuf,
    clean_home: PathBuf,
    xtask_real: PathBuf,
    xtask_space: PathBuf,
    ran: Vec<String>,
    saw_pass: usize,
    saw_fail: usize,
    saw_deferred: usize,
    saw_plain: usize,
}

const ALIAS_HDR: &str = "[alias]\nxtask = \"run --quiet --package xtask --\"\n";

impl Lane {
    fn new(name: &'static str) -> Self {
        let f = Fixture::empty(&format!("wp258-diff-{name}"));
        let outer = f.root().canonicalize().unwrap();
        let empty_home = outer.join("empty_home");
        std::fs::create_dir_all(&empty_home).unwrap();
        let clean_home = outer.join("clean_home");
        std::fs::create_dir_all(&clean_home).unwrap();
        let xtask_real = PathBuf::from(env!("CARGO_BIN_EXE_xtask"));
        let space_dir = outer.join("dir with space");
        std::fs::create_dir_all(&space_dir).unwrap();
        let xtask_space = space_dir.join("xtask");
        common::copy_executable(&xtask_real, &xtask_space).unwrap();
        let shared_target = outer.join("shared-target");
        let ws = outer.join("ws");
        std::fs::create_dir_all(ws.join(".cargo")).unwrap();
        std::fs::write(ws.join(".cargo/config.toml"), ALIAS_HDR).unwrap();
        write_xtask_stub(&ws.join("xtask"));
        Self {
            name,
            _f: f,
            outer,
            ws,
            shared_target,
            empty_home,
            clean_home,
            xtask_real,
            xtask_space,
            ran: Vec::new(),
            saw_pass: 0,
            saw_fail: 0,
            saw_deferred: 0,
            saw_plain: 0,
        }
    }

    /// Records one row's verdicts and mode, and fails on a mismatch.
    fn record(
        &mut self,
        label: &str,
        ref_ok: bool,
        gate: &std::process::Output,
        step: &str,
        mode: Mode,
        ref_stderr: &str,
    ) {
        let gate_stdout = String::from_utf8_lossy(&gate.stdout);
        let gate_stderr = String::from_utf8_lossy(&gate.stderr);
        let gate_ok = gate.status.success() && gate_stdout.contains("ci: ok\n");
        assert_eq!(
            gate_ok, ref_ok,
            "DIFFERENTIAL MISMATCH on `{label}`: ref_ok={ref_ok}, gate_ok={gate_ok}\n\
             --- ref stderr ---\n{ref_stderr}\n--- gate stdout ---\n{gate_stdout}\n--- gate stderr ---\n{gate_stderr}"
        );
        self.ran.push(label.to_owned());
        if ref_ok {
            self.saw_pass += 1;
        } else {
            self.saw_fail += 1;
        }
        let is_plain = gate_stdout.contains("note: running through cargo, serially");
        let is_deferred = gate_stdout.contains(&format!("{step}: running "));
        if is_plain {
            self.saw_plain += 1;
        }
        if is_deferred {
            self.saw_deferred += 1;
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
    }

    /// One row: the reference and the gate on the lane's workspace.
    #[allow(clippy::too_many_arguments, reason = "explicit differential row inputs")]
    fn check(
        &mut self,
        label: &str,
        cargo_home: &Path,
        xtask_bin: &Path,
        step: &str,
        pkg_args: &[&str],
        extra_env: &[(&str, OsString)],
        path_adj: PathAdj<'_>,
        mode: Mode,
    ) {
        let (ref_out, gate_out) = wp258_run_ref_and_gate_path(
            &self.ws,
            cargo_home,
            &self.empty_home,
            &self.shared_target,
            &self.outer,
            xtask_bin,
            step,
            pkg_args,
            extra_env,
            path_adj,
        );
        let ref_stderr = String::from_utf8_lossy(&ref_out.stderr).into_owned();
        self.record(label, ref_out.status.success(), &gate_out, step, mode, &ref_stderr);
    }

    /// Asserts the lane ran exactly its rows of [`ROWS`], in order, and saw
    /// both verdicts.
    fn finish(self) {
        let want: Vec<&str> =
            ROWS.iter().filter(|(lane, _)| *lane == self.name).map(|(_, row)| *row).collect();
        assert_eq!(self.ran, want, "lane {} ran other rows than the table's", self.name);
        assert!(
            self.saw_pass > 0 && self.saw_fail > 0,
            "lane {} must hold both outcomes: pass={} fail={}",
            self.name,
            self.saw_pass,
            self.saw_fail
        );
    }
}

/// The lanes hold the table: every row in exactly one of the four lanes,
/// and every row of FR3's matrix is still there, beside round 4's signal
/// and stdin rows.
#[test]
fn wp258_differential_lanes_hold_the_table() {
    let mut seen = BTreeSet::new();
    for (lane, row) in ROWS {
        assert!(["a", "b", "c", "d"].contains(lane), "{row}: lane {lane}");
        assert!(seen.insert(*row), "{row} is in two lanes");
    }
    let count = |p: &str| ROWS.iter().filter(|(_, r)| r.starts_with(p)).count();
    let per_lane: usize =
        ["a", "b", "c", "d"].iter().map(|l| ROWS.iter().filter(|(x, _)| x == l).count()).sum();
    assert_eq!(per_lane, ROWS.len());
    assert_eq!(count("sig-"), 18, "3 binaries x 3 runners x 2 modes");
    assert_eq!(count("stdin-"), 36, "2 tests x 3 runners x 2 modes x 3 stdins");
    assert_eq!(ROWS.len() - count("sig-") - count("stdin-"), FR3_ROWS);
}

/// Lane a: workspaces 1-4 (targets, harness, build scripts) and FR3 N-4
/// (bare-name runners with relative and empty `PATH` entries).
#[test]
#[allow(clippy::too_many_lines, reason = "Design 258r §9 workspaces 1-4 and FR3 N-4")]
fn wp258_differential_gate_equals_cargo_test() {
    let mut lane = Lane::new("a");
    let outer = lane.outer.clone();
    let ws = lane.ws.clone();
    let clean_home = lane.clean_home.clone();
    let xtask_real = lane.xtask_real.clone();
    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let mut check_case = |label: &str,
                          cargo_home: &Path,
                          xtask_bin: &Path,
                          step: &str,
                          pkg_args: &[&str],
                          extra_env: &[(&str, OsString)],
                          path_adj: PathAdj<'_>,
                          mode: Mode| {
        lane.check(label, cargo_home, xtask_bin, step, pkg_args, extra_env, path_adj, mode);
    };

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
    lane.finish();
}

/// Lane b: workspaces 5-8 (doc tests, features, default members, the
/// test's own environment) and round 4's signal rows (note 258r2 §7): a
/// test that aborts, a `harness = false` binary that sends itself
/// `SIGKILL`, and one that exits 0 after a child was killed (the control),
/// each with no runner, an `exec` shell runner and a shell runner that
/// does not `exec` (so the shell reports 128 + signal), deferred and plain.
#[test]
#[allow(clippy::too_many_lines, reason = "Design 258r §9 workspaces 5-8 and the signal rows")]
fn wp258_differential_lane_b() {
    let mut lane = Lane::new("b");
    let outer = lane.outer.clone();
    let ws = lane.ws.clone();
    let clean_home = lane.clean_home.clone();
    let xtask_real = lane.xtask_real.clone();
    let xtask_space = lane.xtask_space.clone();
    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let mut check_case = |label: &str,
                          cargo_home: &Path,
                          xtask_bin: &Path,
                          step: &str,
                          pkg_args: &[&str],
                          extra_env: &[(&str, OsString)],
                          path_adj: PathAdj<'_>,
                          mode: Mode| {
        lane.check(label, cargo_home, xtask_bin, step, pkg_args, extra_env, path_adj, mode);
    };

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
        // The kiln lane identifies an oracle without adding a test executable.
        write_proxy_slip_cli(&ws);
        let mut manifest =
            std::fs::OpenOptions::new().append(true).open(ws.join("slip_cli/Cargo.toml")).unwrap();
        writeln!(manifest, "test = false").unwrap();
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

    // Round 4 signal rows (re-check d's MD1 probe).
    {
        write_pkg(
            &ws,
            "sig_abort",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"sig_abort\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn ab() { std::process::abort() }\n"),
            ],
        );
        write_pkg(
            &ws,
            "sig_self",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"sig_self\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [[test]]\nname = \"k\"\nharness = false\n",
                ),
                ("src/lib.rs", ""),
                (
                    "tests/k.rs",
                    "fn main() {\n\
                         let id = std::process::id().to_string();\n\
                         let _ = std::process::Command::new(\"kill\").args([\"-KILL\", &id]).status();\n\
                         std::thread::sleep(std::time::Duration::from_secs(30));\n\
                     }\n",
                ),
            ],
        );
        write_pkg(
            &ws,
            "sig_child",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"sig_child\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                     [[test]]\nname = \"c\"\nharness = false\n",
                ),
                ("src/lib.rs", ""),
                (
                    "tests/c.rs",
                    "fn main() {\n\
                         let st = std::process::Command::new(\"sh\").args([\"-c\", \"kill -KILL $$\"]).status().unwrap();\n\
                         assert!(!st.success());\n\
                     }\n",
                ),
            ],
        );
        let r_exec = outer.join("runners/exec.sh");
        let r_shell = outer.join("runners/shell.sh");
        make_script(&r_exec, "exec \"$@\"\n");
        make_script(&r_shell, "\"$@\"\n");
        for (bin, pkg) in [
            ("abort", "sig_abort"),
            ("self-sigkill", "sig_self"),
            ("child-sigkill-exit0", "sig_child"),
        ] {
            select_ws(&ws, &[pkg], &[pkg]);
            for (runner, env) in [
                ("no-runner", vec![]),
                ("exec-runner", vec![(runner_var.as_str(), r_exec.as_os_str().to_os_string())]),
                ("shell-runner", vec![(runner_var.as_str(), r_shell.as_os_str().to_os_string())]),
            ] {
                for (m, xtask_bin, mode) in
                    [("deferred", &xtask_real, Mode::D), ("plain", &xtask_space, Mode::P)]
                {
                    check_case(
                        &format!("sig-{bin}-{runner}-{m}"),
                        &clean_home,
                        xtask_bin,
                        "test",
                        &[],
                        &env,
                        PathAdj::Keep,
                        mode,
                    );
                }
            }
        }
    }
    lane.finish();
}

/// Lane c: the runner and configuration matrix on `tiny` (variables,
/// configuration files, `CARGO_HOME`, `[build] target`).
#[test]
#[allow(clippy::too_many_lines, reason = "Design 258r §9 configuration matrix")]
fn wp258_differential_lane_c() {
    let mut lane = Lane::new("c");
    let outer = lane.outer.clone();
    let ws = lane.ws.clone();
    let xtask_real = lane.xtask_real.clone();
    let xtask_space = lane.xtask_space.clone();
    let alias_hdr = ALIAS_HDR;
    let triple = host_target_triple();
    let runner_var = test_runner::runner_env_var(&triple);
    let other_runner_var = if triple.starts_with("x86_64") {
        "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER"
    } else {
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER"
    };
    let (saw_deferred, saw_plain);
    {
        let mut check_case = |label: &str,
                              cargo_home: &Path,
                              xtask_bin: &Path,
                              step: &str,
                              pkg_args: &[&str],
                              extra_env: &[(&str, OsString)],
                              path_adj: PathAdj<'_>,
                              mode: Mode| {
            lane.check(label, cargo_home, xtask_bin, step, pkg_args, extra_env, path_adj, mode);
        };

        // --- Configurations matrix on `tiny` ---
        write_pkg(
            &ws,
            "tiny",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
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
        check_case(
            "cfg-no-runner",
            &cfg_home,
            &xtask_real,
            "test",
            &[],
            &[],
            PathAdj::Keep,
            Mode::D,
        );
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
            format!(
                "\u{feff}{alias_hdr}[build]\ntarget = \"{triple}\"\n[xtask_note]\nv = \"\\x41\"\n"
            ),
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
    }
    saw_deferred = lane.saw_deferred;
    saw_plain = lane.saw_plain;
    assert!(
        saw_deferred > 0 && saw_plain > 0,
        "corpus must exercise both modes: deferred={saw_deferred} plain={saw_plain}"
    );
    lane.finish();
}

/// How the gate's own stdin is set for a stdin row.
#[derive(Clone, Copy)]
enum GateStdin {
    /// A pipe holding data (written, then closed).
    PipeData,
    /// File descriptor 0 closed.
    Closed,
    /// `/dev/null`.
    DevNull,
}

/// Lane d: round 4's stdin rows (note 258r2 §7 item 1). A test that fails
/// unless stdin is at end of file and one that fails if it is, each with
/// no runner, an `exec` shell runner and a shell runner that does not
/// `exec`, deferred and plain, with the gate's stdin a pipe holding data,
/// closed, and `/dev/null`. The reference runs with `< /dev/null`.
#[test]
fn wp258_differential_lane_d() {
    let mut lane = Lane::new("d");
    let outer = lane.outer.clone();
    let ws = lane.ws.clone();
    let clean_home = lane.clean_home.clone();
    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let read_stdin = "fn stdin_bytes() -> Vec<u8> {\n\
         use std::io::Read as _;\n\
         let mut buf = Vec::new();\n\
         let _ = std::io::stdin().read_to_end(&mut buf);\n\
         buf\n\
     }\n";
    write_pkg(
        &ws,
        "si_eof",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"si_eof\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "src/lib.rs",
                &format!(
                    "{read_stdin}#[test]\nfn at_eof() {{ assert!(stdin_bytes().is_empty()); }}\n"
                ),
            ),
        ],
    );
    write_pkg(
        &ws,
        "si_data",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"si_data\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            (
                "src/lib.rs",
                &format!(
                    "{read_stdin}#[test]\nfn not_at_eof() {{ assert!(!stdin_bytes().is_empty()); }}\n"
                ),
            ),
        ],
    );
    let r_exec = outer.join("runners/exec.sh");
    let r_shell = outer.join("runners/shell.sh");
    make_script(&r_exec, "exec \"$@\"\n");
    make_script(&r_shell, "\"$@\"\n");
    let xtask_real = lane.xtask_real.clone();
    let xtask_space = lane.xtask_space.clone();
    for (test, pkg) in [("eof-required", "si_eof"), ("eof-forbidden", "si_data")] {
        select_ws(&ws, &[pkg], &[pkg]);
        for (runner, env) in [
            ("no-runner", vec![]),
            ("exec-runner", vec![(runner_var.as_str(), r_exec.as_os_str().to_os_string())]),
            ("shell-runner", vec![(runner_var.as_str(), r_shell.as_os_str().to_os_string())]),
        ] {
            let (ref_env, gate_env) = wp258_ref_and_gate_envs(
                &ws,
                &clean_home,
                &lane.empty_home,
                &lane.shared_target,
                &outer,
                &env,
                PathAdj::Keep,
            );
            // The reference: `cargo test … < /dev/null`, once per runner.
            let reference = Command::new(xtask::ci::cargo())
                .args(["test", "--no-fail-fast", "--", "--show-output"])
                .current_dir(&ws)
                .env_clear()
                .envs(ref_env)
                .stdin(Stdio::null())
                .output()
                .unwrap();
            let ref_stderr = String::from_utf8_lossy(&reference.stderr).into_owned();
            for (m, xtask_bin, mode) in
                [("deferred", &xtask_real, Mode::D), ("plain", &xtask_space, Mode::P)]
            {
                for (si, how) in [
                    ("pipe-data", GateStdin::PipeData),
                    ("closed", GateStdin::Closed),
                    ("dev-null", GateStdin::DevNull),
                ] {
                    let gate = run_gate_with_stdin(xtask_bin, &ws, &gate_env, how);
                    lane.record(
                        &format!("stdin-{test}-{runner}-{m}-{si}"),
                        reference.status.success(),
                        &gate,
                        "test",
                        mode,
                        &ref_stderr,
                    );
                }
            }
        }
    }
    lane.finish();
}

/// Runs the test-only Cargo gate with `env` and stdin set as `how`.
fn run_gate_with_stdin(
    xtask_bin: &Path,
    repo: &Path,
    env: &[(OsString, OsString)],
    how: GateStdin,
) -> std::process::Output {
    let mut cmd = match how {
        GateStdin::Closed => {
            let mut c = Command::new("sh");
            c.arg("-c").arg("exec <&- \"$@\"").arg("sh").arg(xtask_bin);
            c
        }
        _ => Command::new(xtask_bin),
    };
    cmd.args(["ci", "--quick", "--step", "test"])
        .current_dir(repo)
        .env_clear()
        .envs(env.iter().cloned())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match how {
        GateStdin::PipeData => {
            let mut child = cmd.stdin(Stdio::piped()).spawn().unwrap();
            let mut writer = child.stdin.take().unwrap();
            let feeder = std::thread::spawn(move || {
                let _ = writer.write_all(b"data on the gate's stdin\n");
            });
            let out = child.wait_with_output().unwrap();
            let _ = feeder.join();
            out
        }
        // `Closed` closes descriptor 0 in the `sh -c 'exec <&- "$@"'` that
        // starts the gate; what it is given before that is `/dev/null`.
        GateStdin::Closed | GateStdin::DevNull => cmd.stdin(Stdio::null()).output().unwrap(),
    }
}
