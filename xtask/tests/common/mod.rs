//! Fixture trees for the xtask tests: a minimal Slip-shaped repository that
//! every lint passes, made in a fresh directory under the system temporary
//! directory and removed on drop.

#![allow(dead_code)]

use std::ffi::{OsStr, OsString};
#[path = "../../../tests/common/executable.rs"]
mod executable;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/slot_server.rs"]
pub mod slot_server;

#[allow(unused_imports, reason = "fixture binaries import the operations they need")]
pub use executable::{copy_executable, write_executable, write_new_executable};

use std::path::{Path, PathBuf};

/// Toolchain base environment for tests that start the gate or real `cargo`
/// (`docs/design/notes/258r-test-step-from-cargo.md` §6).
///
/// Copies `PATH`, `HOME`, `CARGO`, `CARGO_HOME`, `RUSTUP_HOME`, and
/// `RUSTUP_TOOLCHAIN` from the test process's environment when set. Cases
/// override or remove entries of this base instead of starting from an empty
/// list, so tests remain portable across hosts (including `scripts/env.sh`).
pub fn gate_fixture_env() -> Vec<(OsString, OsString)> {
    const KEYS: &[&str] =
        &["PATH", "HOME", "CARGO", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"];
    let mut env = Vec::new();
    for &key in KEYS {
        if let Some(val) = std::env::var_os(key) {
            env.push((OsString::from(key), val));
        }
    }
    env
}

/// An environment list built from [`gate_fixture_env`].
pub type FixtureEnv = Vec<(OsString, OsString)>;

/// Inserts or replaces `key` in a mutable environment list built from
/// [`gate_fixture_env`].
pub fn set_fixture_env(
    env: &mut Vec<(OsString, OsString)>,
    key: impl AsRef<OsStr>,
    val: impl AsRef<OsStr>,
) {
    let key = key.as_ref();
    env.retain(|(k, _)| k.as_os_str() != key);
    env.push((key.to_os_string(), val.as_ref().to_os_string()));
}

/// Sets the gate's build settings (`ci::GATE_BUILD_DEFAULTS`, and
/// `ci::GATE_FLAG_DEFAULTS` when absent) in `env`, as
/// `scripts/env.sh` and the workflow do: a reference `cargo test` that
/// compares itself with the gate builds and runs with what the gate's cargo
/// gets (the gate keeps a caller's value, WP-275).
pub fn set_gate_build_settings(env: &mut Vec<(OsString, OsString)>) {
    for (k, v) in xtask::ci::GATE_BUILD_DEFAULTS {
        set_fixture_env(env, k, v);
    }
    // And the empty flag variables the gate supplies when absent (WP-281).
    for k in xtask::ci::GATE_FLAG_DEFAULTS {
        if !env.iter().any(|(key, _)| key == k) {
            set_fixture_env(env, k, "");
        }
    }
}

/// Removes `key` from a mutable environment list built from [`gate_fixture_env`].
pub fn remove_fixture_env(env: &mut Vec<(OsString, OsString)>, key: impl AsRef<OsStr>) {
    let key = key.as_ref();
    env.retain(|(k, _)| k.as_os_str() != key);
}

pub struct Fixture {
    pub root: PathBuf,
    _scratch: case_scratch::Scratch,
}

/// The files of the passing fixture.
pub const BASE: &[(&str, &str)] = &[
    ("clippy.toml", include_str!("../../../clippy.toml")),
    ("xtask/clippy.toml", include_str!("../../clippy.toml")),
    ("xtask/spawn-census.txt", ""),
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\n  \"crates/*\", # all crates\n  \"xtask\",\n]\n\
         exclude = [\"kiln\"]\n\n[workspace.dependencies]\n\
         kiln_ast = { path = \"kiln/crates/kiln_ast\" }\n\
         slip_kiln = { path = \"crates/slip_kiln\" }\n",
    ),
    (
        "crates/slip_kiln/Cargo.toml",
        "[package]\nname = \"slip_kiln\"\n\n[dependencies]\nslip_model.workspace = true\n\
         kiln_ast.workspace = true\n\n[lints]\nworkspace = true\n",
    ),
    ("crates/slip_kiln/src/lib.rs", "//! Adapter.\n\n#![forbid(unsafe_code)]\n"),
    (
        "crates/slip_digest/Cargo.toml",
        "[package]\nname = \"slip_digest\"\n\n[dependencies]\nslip_kiln = { workspace = true }\n\n[lints]\nworkspace = true\n",
    ),
    ("crates/slip_digest/src/lib.rs", "#![forbid(unsafe_code)]\n"),
    (
        "crates/slip_model/Cargo.toml",
        "[package]\nname = \"slip_model\"\n\n[dependencies]\n\n[dev-dependencies]\n\n[lints]\nworkspace = true\n",
    ),
    ("crates/slip_model/src/lib.rs", "#![forbid(unsafe_code)]\npub mod x;\n"),
    ("crates/slip_model/src/x.rs", "// not a crate root\n"),
    ("crates/slip_model/src/bin/tool.rs", "#![forbid(unsafe_code)]\nfn main() {}\n"),
    (
        "crates/slip_cdb/Cargo.toml",
        "[package]\nname = \"slip_cdb\"\n\n[dependencies.slip_model]\nworkspace = true\n\n[lints]\nworkspace = true\n",
    ),
    ("crates/slip_cdb/src/lib.rs", "#![forbid(unsafe_code)]\n"),
    (
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\n\n[dependencies]\n\n[lints]\nworkspace = true\n",
    ),
    ("xtask/src/main.rs", "#![forbid(unsafe_code)]\nfn main() {}\n"),
    (
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"hashbrown\"\nversion = \"0.15.5\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
         [[package]]\nname = \"signal-hook\"\nversion = \"0.3.18\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
         [[package]]\nname = \"slip_model\"\nversion = \"0.0.0\"\n",
    ),
    (
        "kiln/Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"hashbrown\"\nversion = \"0.15.5\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n",
    ),
    (
        "spec/README.md",
        "# Specs\n\n## Index\n\n| Spec | Defines | Status |\n|---|---|---|\n\
         | [model.md](model.md) | The model | draft |\n\
         | digest.md | The digest | not written (M1) |\n\n## Conventions\n\n\
         | Not | the index |\n|---|---|\n| x.md | nonsense |\n",
    ),
    ("spec/model.md", "# model\n\n## 1. Things\n\n## Tests\n\n## Open questions\n"),
    ("spec/landed/model/WP-001.md", "# WP-001 — Wire encoding\n\nText.\n"),
    (
        "docs/wp/WP-001.md",
        "# WP-001 — slip_model: wire\n\n- Status: done\n- Milestone: M0\n- Track: A\n\
         - Needs: none\n- Size: M\n- Parallel with: WP-002\n\n## Scope\n",
    ),
    (
        "docs/wp/WP-002.md",
        "# WP-002 — slip_cdb: split\n\n- Status: todo\n- Milestone: M0\n- Track: D\n\
         - Needs: WP-001\n- Size: S\n\n## Scope\n",
    ),
    ("docs/wp/README.md", "# Work packages\n\nNot a work package: [WP-001](WP-001.md).\n"),
    (
        "README.md",
        "# Slip\n\n[specs](spec/README.md), [wp](docs/wp/), [web](https://example.org/x),\n\
         `[code](nowhere.md)`, [anchor](#slip), [m](mailto:a@b.c), ![i](spec/model.md \"t\")\n\
         \n```\n[fenced](nowhere.md)\n```\n\n[ref]: docs/wp/README.md\n",
    ),
    (
        "docs/notes.md",
        "See [the model](../spec/model.md#tests) and [<wp>](<wp/WP-001.md>).\n\
         The rule names `/home/`, `/Users/`, `/root/` and `/Volumes/` bare; a/root/b and \
         <sysroot>/root/x are not local.\n",
    ),
];

impl Fixture {
    /// The passing fixture, in a new directory.
    pub fn new(tag: &str) -> Fixture {
        let f = Fixture::empty(tag);
        for (path, text) in BASE {
            f.write(path, text);
        }
        f
    }

    /// An empty new directory, under `$SLIP_TEST_ROOT/xtask` when
    /// `SLIP_TEST_ROOT` is set and absolute (else `std::env::temp_dir()`).
    pub fn empty(tag: &str) -> Fixture {
        let scratch = case_scratch::Scratch::in_absolute_test_root_or_temp(
            &format!("slip-xtask-{tag}"),
            "xtask",
        )
        .unwrap();
        Fixture { root: scratch.to_path_buf(), _scratch: scratch }
    }

    pub fn write(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    pub fn remove(&self, rel: &str) {
        std::fs::remove_file(self.root.join(rel)).unwrap();
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[path = "../../../tests/common/scratch.rs"]
pub mod case_scratch;

/// Writes an executable POSIX shell script with a `--probe` fast-path,
/// published without a writable descriptor in this process
/// ([`write_executable`]), so a sibling thread's forked child cannot hold
/// it open for writing ("Text file busy").
pub fn make_script(path: &Path, body: &str) {
    write_executable(path, format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}"))
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

/// Writes a minimal `xtask` forwarding stub crate into `stub_dir` so multiple
/// test workspaces sharing one `CARGO_TARGET_DIR` compile `xtask` once.
pub fn write_xtask_stub(stub_dir: &Path) {
    std::fs::create_dir_all(stub_dir.join("src")).unwrap();
    std::fs::write(
        stub_dir.join("Cargo.toml"),
        "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    let real_xtask = env!("CARGO_BIN_EXE_xtask").replace('\\', "\\\\").replace('"', "\\\"");
    std::fs::write(
        stub_dir.join("src/main.rs"),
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
}

/// Writes a real-cargo test workspace referencing an `xtask` member at
/// `xtask_member` (for example `"xtask"` or `"../xtask_stub"`), with the given
/// default members and `.cargo/config.toml` preamble.
pub fn wp258_real_workspace_with_stub(
    repo: &Path,
    xtask_member: &str,
    members: &[(&str, &[(&str, &str)])],
    config: &str,
) {
    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    };
    let names: Vec<String> = members.iter().map(|(n, _)| format!("\"{n}\"")).collect();
    repo_write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"{xtask_member}\", {0}]\ndefault-members = [{0}]\nresolver = \"2\"\n",
            names.join(", ")
        ),
    );
    repo_write(
        ".cargo/config.toml",
        &format!("{config}[alias]\nxtask = \"run --quiet --package xtask --\"\n"),
    );
    if xtask_member == "xtask" {
        write_xtask_stub(&repo.join("xtask"));
    }
    for (name, files) in members {
        for (rel, text) in *files {
            repo_write(&format!("{name}/{rel}"), text);
        }
    }
}

/// The four probe flag sets of Design 257r D4, in the order `slip toolchain
/// --json` reports its search table.
pub const PROBE_FLAGS: [&[&str]; 4] =
    [&[], &["-nobuiltininc"], &["-stdlib=libc++"], &["-stdlib=libc++", "-nobuiltininc"]];

/// The `#include <...>` lists the corpus tests' stand-in clangs report for an
/// identity probe (one per [`PROBE_FLAGS`] entry; `-nobuiltininc` removes the
/// one builtin directory), and their stand-in `slip toolchain --json` reports
/// as Kiln's, so the judges' full identity check (WP-283 fix round 1, WA-1)
/// passes against a stand-in exactly when it reports these.
pub const STANDIN_ANGLED: [&[&str]; 4] = [
    &["/opt/fake-std", "/opt/fake-res/include", "/opt/fake-sys"],
    &["/opt/fake-std", "/opt/fake-sys"],
    &["/opt/fake-llvm/include/c++/v1", "/opt/fake-res/include", "/opt/fake-sys"],
    &["/opt/fake-llvm/include/c++/v1", "/opt/fake-sys"],
];

fn search_json(angled: &[Vec<String>]) -> String {
    use slip_model::json::{self, Value};
    let strs = |v: &[String]| Value::Array(v.iter().cloned().map(Value::Str).collect());
    let table = PROBE_FLAGS
        .iter()
        .zip(angled)
        .map(|(flags, angled)| {
            let flags: Vec<String> = flags.iter().map(|s| (*s).to_owned()).collect();
            Value::Object(vec![
                ("flags".to_owned(), strs(&flags)),
                ("quote".to_owned(), Value::Array(Vec::new())),
                ("angled".to_owned(), strs(angled)),
            ])
        })
        .collect();
    json::write_compact(&Value::Array(table)).unwrap()
}

/// [`STANDIN_ANGLED`] as the `search` array of `slip toolchain --json`.
pub fn standin_search_json() -> String {
    let angled: Vec<Vec<String>> =
        STANDIN_ANGLED.iter().map(|l| l.iter().map(|s| (*s).to_owned()).collect()).collect();
    search_json(&angled)
}

/// What a stand-in clang prints on standard error after `InstalledDir:` for
/// an identity probe with (`libcxx`, `nobuiltin`): the search lists of
/// [`STANDIN_ANGLED`] in clang's `-v` shape.
pub fn standin_probe_report(libcxx: bool, nobuiltin: bool) -> String {
    let list = STANDIN_ANGLED[usize::from(libcxx) * 2 + usize::from(nobuiltin)];
    let mut out =
        String::from("#include \"...\" search starts here:\n#include <...> search starts here:\n");
    for dir in list {
        out.push(' ');
        out.push_str(dir);
        out.push('\n');
    }
    out.push_str("End of search list.\n");
    out
}

/// A `sh` fragment printing [`standin_probe_report`] on standard error for
/// the shell variables `$libcxx` and `$nobuiltin` (empty or `1`).
pub fn standin_probe_sh() -> String {
    use std::fmt::Write as _;
    let mut out = String::from("case \"${libcxx:-0}${nobuiltin:-0}\" in\n");
    for (key, libcxx, nobuiltin) in
        [("00", false, false), ("01", false, true), ("10", true, false), ("11", true, true)]
    {
        let report = standin_probe_report(libcxx, nobuiltin);
        let _ = writeln!(out, "  {key}) printf '%s' '{report}' >&2 ;;");
    }
    out.push_str("esac\n");
    out
}

/// The real search table of the clang at `clang` (its own `-v` lists, probed
/// as the judges probe it), as the `search` array of `slip toolchain --json`:
/// what a stand-in `slip` reports as Kiln's when a test's judge is the real
/// clang (the gate's preflight holds Kiln's and clang's lists equal on the
/// host). Probed once per driver per test process.
pub fn real_search_json(clang: &Path) -> String {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(PathBuf, String)>>> = OnceLock::new();
    let key = std::fs::canonicalize(clang).unwrap();
    let mut cache = CACHE.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap();
    if let Some((_, json)) = cache.iter().find(|(k, _)| *k == key) {
        return json.clone();
    }
    let tc = xtask::ci::KilnToolchain {
        target: String::new(),
        kiln_pin: "000000000".to_owned(),
        clang_compat: 19,
        llvm_dir: None,
        llvm_major: Some(19),
        clangxx: Some(key.clone()),
        libcxx_include_base: None,
        libcxx_include_dirs: Vec::new(),
        gcc: None,
        libstdcxx_include_dirs: Vec::new(),
        resource_dir: PathBuf::new(),
        search: Vec::new(),
    };
    let work = Fixture::empty("real-search");
    let info = xtask::ci::probe_oracle(&key, &tc, work.root());
    let search = info.oracle_search.unwrap_or_else(|| {
        panic!("cannot probe {}'s search lists: {:?}", key.display(), info.oracle_probe_error)
    });
    let angled: Vec<Vec<String>> =
        search.iter().map(|s| s.angled.iter().map(|p| p.display().to_string()).collect()).collect();
    let json = search_json(&angled);
    cache.push((key, json.clone()));
    json
}

/// Writes a standalone real-cargo test workspace with an inline `xtask` shim.
pub fn wp258_real_workspace(repo: &Path, members: &[(&str, &[(&str, &str)])], config: &str) {
    wp258_real_workspace_with_stub(repo, "xtask", members, config);
}

/// How [`wp258_run_ref_and_gate_path`] adjusts `PATH` from [`gate_fixture_env`].
#[derive(Clone, Copy)]
pub enum PathAdj<'a> {
    Keep,
    PrependDir(&'a Path),
    PrependRaw(&'a str),
    Unset,
}

/// The environments of the Design 258r reference command and of the gate
/// (`ref_env`, `gate_env`), both built from [`gate_fixture_env`]: the gate's
/// is the reference's without `SLIP_REQUIRE_ALL` and with
/// `CARGO_MANIFEST_DIR=<repo>/xtask`.
#[allow(clippy::too_many_arguments, reason = "explicit differential harness inputs")]
pub fn wp258_ref_and_gate_envs(
    repo: &Path,
    cargo_home: &Path,
    empty_home: &Path,
    target_dir: &Path,
    scratch: &Path,
    extra_env: &[(&str, OsString)],
    path_adj: PathAdj<'_>,
) -> (FixtureEnv, FixtureEnv) {
    let real_cargo = xtask::ci::cargo();
    let mut base = gate_fixture_env();
    set_fixture_env(&mut base, "CARGO", &real_cargo);
    set_fixture_env(&mut base, "CARGO_HOME", cargo_home);
    set_fixture_env(&mut base, "HOME", empty_home);
    set_fixture_env(&mut base, "CARGO_TARGET_DIR", target_dir);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    set_fixture_env(&mut base, "SLIP_TEST_ROOT", scratch);
    remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");
    set_gate_build_settings(&mut base);
    match path_adj {
        PathAdj::Keep => {}
        PathAdj::PrependDir(dir) => {
            let cur_path =
                base.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone()).unwrap_or_default();
            let joined = std::env::join_paths(
                std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&cur_path)),
            )
            .unwrap();
            set_fixture_env(&mut base, "PATH", joined);
        }
        PathAdj::PrependRaw(prefix) => {
            let cur_path =
                base.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone()).unwrap_or_default();
            let mut combined = OsString::from(prefix);
            combined.push(&cur_path);
            set_fixture_env(&mut base, "PATH", combined);
        }
        PathAdj::Unset => {
            remove_fixture_env(&mut base, "PATH");
        }
    }
    for (k, v) in extra_env {
        set_fixture_env(&mut base, k, v);
    }
    let mut ref_env = base.clone();
    set_fixture_env(&mut ref_env, xtask::ci::REQUIRE_ALL, "1");
    let mut gate_env = base;
    set_fixture_env(&mut gate_env, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    (ref_env, gate_env)
}

/// Runs the Design 258r reference command (`SLIP_REQUIRE_ALL=1 cargo test
/// --no-fail-fast [pkg_args…] -- --show-output`) and the gate (`xtask ci
/// --step <step>`) in the exact same base environment built from
/// [`gate_fixture_env`] ([`wp258_ref_and_gate_envs`]).
#[allow(clippy::too_many_arguments, reason = "explicit differential harness inputs")]
pub fn wp258_run_ref_and_gate_path(
    repo: &Path,
    cargo_home: &Path,
    empty_home: &Path,
    target_dir: &Path,
    scratch: &Path,
    xtask_bin: &Path,
    step_name: &str,
    pkg_args: &[&str],
    extra_env: &[(&str, OsString)],
    path_adj: PathAdj<'_>,
) -> (std::process::Output, std::process::Output) {
    let real_cargo = xtask::ci::cargo();
    let (ref_env, gate_env) = wp258_ref_and_gate_envs(
        repo, cargo_home, empty_home, target_dir, scratch, extra_env, path_adj,
    );
    let mut ref_args: Vec<&str> = vec!["test", "--no-fail-fast"];
    ref_args.extend_from_slice(pkg_args);
    ref_args.extend_from_slice(&["--", "--show-output"]);
    let ref_out = std::process::Command::new(&real_cargo)
        .args(&ref_args)
        .current_dir(repo)
        .env_clear()
        .envs(ref_env)
        .output()
        .unwrap();

    let mut gate = std::process::Command::new(xtask_bin);
    gate.args(["ci", "--step", step_name]);
    // These differential test workspaces exercise Cargo and have no Clang oracle.
    if step_name == "test" {
        gate.arg("--quick");
    }
    let gate_out = gate.current_dir(repo).env_clear().envs(gate_env).output().unwrap();

    (ref_out, gate_out)
}

/// Convenience wrapper for [`wp258_run_ref_and_gate_path`] with optional
/// prepended `PATH` directory.
#[allow(clippy::too_many_arguments, reason = "explicit differential harness inputs")]
pub fn wp258_run_ref_and_gate(
    repo: &Path,
    cargo_home: &Path,
    empty_home: &Path,
    target_dir: &Path,
    scratch: &Path,
    xtask_bin: &Path,
    step_name: &str,
    pkg_args: &[&str],
    extra_env: &[(&str, OsString)],
    prepend_path: Option<&Path>,
) -> (std::process::Output, std::process::Output) {
    wp258_run_ref_and_gate_path(
        repo,
        cargo_home,
        empty_home,
        target_dir,
        scratch,
        xtask_bin,
        step_name,
        pkg_args,
        extra_env,
        match prepend_path {
            Some(d) => PathAdj::PrependDir(d),
            None => PathAdj::Keep,
        },
    )
}
