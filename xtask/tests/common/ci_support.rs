//! Shared helpers for `xtask/tests/ci.rs` and `xtask/tests/ci_toolchain.rs`.
//!
//! Caches the built `slip` executable, its host `slip toolchain --json`
//! output, `clang++-19`'s oracle line, and the host target triple once per
//! test binary via `OnceLock` so read-only / oracle-wrapper tests never repeat
//! redundant `cargo build -p slip_cli` or Kiln probe parses (WP-278 item 6).

#![allow(dead_code)]

use crate::common::{self, Fixture};
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use xtask::ci::{self, Options};
use xtask::test_runner;

pub fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root")
}

pub fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn host_clang_oracle_line() -> String {
    static CACHED: OnceLock<String> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            let env = ci::StepEnv::isolated(std::env::var_os("PATH"));
            let scratch = Fixture::empty("ci-oracle-banner");
            ci::probe_host(scratch.root(), &env)
                .clang_oracle_line()
                .expect("clang++-19 must be on PATH (checked by preflight)")
        })
        .clone()
}

pub fn host_target_triple() -> String {
    static CACHED: OnceLock<String> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            test_runner::target_triple(&|name| {
                (matches!(name, "PATH" | "RUSTC" | "HOME" | "CARGO_HOME")
                    || name.starts_with("RUSTUP_"))
                .then(|| std::env::var_os(name))
                .flatten()
            })
            .expect("host rustc -vV triple")
        })
        .clone()
}

/// Creates a new executable shell script at `rel` inside `f` using
/// `OpenOptions::create_new(true)` (Design 257r §0 / §6 item 9): refuses to
/// overwrite an existing file or follow a symlink, so a test can never open a
/// symlink to the host compiler for writing.
pub fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    use std::io::Write as _;
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    let path = f.path(rel);
    assert!(
        std::fs::symlink_metadata(&path).is_err(),
        "write_script refuses to overwrite existing path or symlink (§0 test hygiene): {}",
        path.display()
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap_or_else(|e| panic!("create_new {}: {e}", path.display()));
    file.write_all(full.as_bytes()).unwrap();
    drop(file);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

/// Replaces an existing regular (non-symlink) stub script inside `f` by
/// asserting it is not a symlink, unlinking it, and creating a fresh script via
/// `write_script` (`create_new`).
pub fn replace_fixture_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let path = f.path(rel);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        assert!(
            !meta.file_type().is_symlink(),
            "replace_fixture_script refuses to replace a symlink (§0 test hygiene): {}",
            path.display()
        );
        std::fs::remove_file(&path).unwrap();
    }
    write_script(f, rel, body)
}

/// Creates a symlink at `rel` to the compiled `fake-cargo` fixture binary and
/// writes its companion `<rel>.cfg`. Unlike a `#!/bin/sh` script, the compiled
/// binary never injects `PWD` or `SHLVL`, so tests observe the exact process
/// environment `ci` passed with no `unset PWD` workaround (WP-246 FR3 H1).
pub fn write_fake_cargo(f: &Fixture, rel: &str, cfg: &str) -> PathBuf {
    let path = f.path(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let _ = std::fs::remove_file(&path);
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-cargo"), &path).unwrap();
    let mut cfg_path = path.as_os_str().to_os_string();
    cfg_path.push(".cfg");
    std::fs::write(PathBuf::from(cfg_path), cfg).unwrap();
    path
}

/// Writes a shell script at `<rel>.sh` and fronts it with a compiled
/// `fake-cargo` symlink at `rel` that handles `run --quiet --package xtask --
/// ci-env` and `build -p slip_cli` natively (honouring `CARGO_TARGET_*_RUNNER`,
/// with no shell in the middle) and delegates all other cargo subcommands to
/// `<rel>.sh`.
pub fn write_cargo_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let tc_path = f.path(&format!("{rel}.tc.json"));
    if let Some(parent) = tc_path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&tc_path, host_slip_toolchain_json()).unwrap();
    write_cargo_script_with_config(
        f,
        rel,
        body,
        &format!("slip_toolchain_json={}\n", tc_path.display()),
    )
}

pub fn write_cargo_script_with_config(f: &Fixture, rel: &str, body: &str, config: &str) -> PathBuf {
    let inner = write_script(f, &format!("{rel}.sh"), body);
    write_fake_cargo(
        f,
        rel,
        &format!("real_xtask={}\nexec={}\n{config}", env!("CARGO_BIN_EXE_xtask"), inner.display()),
    )
}

/// Builds `slip` once per test binary via `BUILD_SLIP_ARGS` and returns the
/// exact executable path Cargo reported (`slip_from_cargo_messages`).
pub fn host_slip_exe() -> &'static Path {
    static CACHED: OnceLock<PathBuf> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            let env = ci::StepEnv::from_process();
            let cargo = env.cargo();
            let out = test_runner::command_with_env(&cargo, &env.gate_env)
                .args(xtask::transform::BUILD_SLIP_ARGS)
                .current_dir(repo_root())
                .output()
                .expect("build slip");
            assert!(
                out.status.success(),
                "cargo build -p slip_cli failed ({}):\n{}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            );
            let stream = String::from_utf8(out.stdout).expect("UTF-8 cargo messages");
            xtask::transform::slip_from_cargo_messages(&stream).expect("slip executable")
        })
        .as_path()
}

/// Queries the real `slip toolchain --json` once in the host's clean gate env
/// (spawning [`host_slip_exe`] directly) so tests can read the real host
/// toolchain without hardcoding host architecture or paths.
pub fn host_slip_toolchain_json() -> &'static str {
    static CACHED: OnceLock<String> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            let env = ci::StepEnv::from_process();
            let out = test_runner::command_with_env(host_slip_exe(), &env.gate_env)
                .args(["toolchain", "--json"])
                .current_dir(repo_root())
                .output()
                .expect("run real slip toolchain --json");
            assert!(
                out.status.success(),
                "real slip toolchain --json failed ({}):\nstdout: {}\nstderr: {}",
                out.status,
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).expect("UTF-8 slip toolchain JSON")
        })
        .as_str()
}

/// Returns Kiln's own selected `clangxx` driver path on the real host from
/// `slip toolchain --json` (never hardcoded).
pub fn host_kiln_clangxx() -> PathBuf {
    let tc = ci::parse_kiln_toolchain_json(host_slip_toolchain_json().as_bytes())
        .expect("parse host slip toolchain JSON");
    tc.clangxx.expect("host Kiln must select an LLVM installation with clang++")
}

/// Adds a tiny zero-dependency `slip_cli` proxy member (`bin/slip`) to a
/// minimal real-cargo test workspace so `ci --step clang-lint` can build and
/// query `slip toolchain --json` offline in <0.1s (WP-278 FU-1).
pub fn write_proxy_slip_cli(repo: &Path) {
    let slip_dir = repo.join("slip_cli/src");
    std::fs::create_dir_all(&slip_dir).unwrap();
    std::fs::write(
        repo.join("slip_cli/Cargo.toml"),
        "[package]\nname = \"slip_cli\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [[bin]]\nname = \"slip\"\npath = \"src/main.rs\"\n",
    )
    .unwrap();
    let json = host_slip_toolchain_json().trim_end();
    // Write raw string literal with enough `#` delimiters so any JSON quotes
    // and backslashes pass through verbatim.
    std::fs::write(
        slip_dir.join("main.rs"),
        format!(
            "fn main() {{\n\
                 let args: Vec<String> = std::env::args().skip(1).collect();\n\
                 if args.first().map(String::as_str) == Some(\"toolchain\") \
                     && args.get(1).map(String::as_str) == Some(\"--json\") {{\n\
                     println!(\"{{}}\", r####\"{json}\"####);\n\
                     return;\n\
                 }}\n\
                 std::process::exit(2);\n\
             }}\n"
        ),
    )
    .unwrap();
}

pub fn fake_search_json(
    def_cxx: &[&Path],
    lc_cxx: &[&Path],
    builtins: &[&Path],
    sys: &[&Path],
) -> String {
    let arr = |dirs: &[&Path]| -> String {
        dirs.iter()
            .map(|d| format!("\"{}\"", json_escape(&d.to_string_lossy())))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut def_with: Vec<&Path> = def_cxx.to_vec();
    def_with.extend_from_slice(builtins);
    def_with.extend_from_slice(sys);
    let mut def_without: Vec<&Path> = def_cxx.to_vec();
    def_without.extend_from_slice(sys);
    let mut lc_with: Vec<&Path> = lc_cxx.to_vec();
    lc_with.extend_from_slice(builtins);
    lc_with.extend_from_slice(sys);
    let mut lc_without: Vec<&Path> = lc_cxx.to_vec();
    lc_without.extend_from_slice(sys);
    format!(
        r#"[{{"flags":[],"quote":[],"angled":[{dw}]}},{{"flags":["-nobuiltininc"],"quote":[],"angled":[{dwo}]}},{{"flags":["-stdlib=libc++"],"quote":[],"angled":[{lw}]}},{{"flags":["-stdlib=libc++","-nobuiltininc"],"quote":[],"angled":[{lwo}]}}]"#,
        dw = arr(&def_with),
        dwo = arr(&def_without),
        lw = arr(&lc_with),
        lwo = arr(&lc_without),
    )
}

/// Hermetic fake host (`fake_bin/` + `fake_root/` + `kiln/.git/HEAD`) for
/// testing `preflight` and the `host:` banner without depending on the real
/// host's toolchains.
pub struct FakeHost {
    pub f: Fixture,
    pub bin_dir: PathBuf,
    pub clangxx_path: PathBuf,
    pub llvm_dir: PathBuf,
    pub libcxx_dir: PathBuf,
    pub gcc_dir: PathBuf,
    pub libstdcxx_dir: PathBuf,
    pub resource_dir: PathBuf,
    pub kiln_builtin_22: PathBuf,
    pub kiln_builtin: PathBuf,
    pub sys_dir: PathBuf,
    pub toolchain_json: PathBuf,
    pub fake_cargo: PathBuf,
}

impl FakeHost {
    #[allow(clippy::too_many_lines, reason = "constructs complete hermetic fake toolchain fixture")]
    pub fn complete(tag: &str) -> Self {
        let f = Fixture::new(tag);
        let bin_dir = f.path("fake_bin");
        let llvm_dir = f.path("fake_llvm_19");
        let libcxx_dir = llvm_dir.join("include/c++/v1");
        let oracle_builtin = llvm_dir.join("lib/clang/19/include");
        let gcc_dir = f.path("fake_gcc/aarch64-linux-gnu/14");
        let libstdcxx_dir = f.path("fake_include/c++/14");
        let resource_dir = f.path("fake_resource");
        let kiln_builtin_22 = resource_dir.join("include-clang22");
        let kiln_builtin = resource_dir.join("include");
        let sys_dir = f.path("fake_usr_include");
        for d in [
            &bin_dir,
            &libcxx_dir,
            &oracle_builtin,
            &gcc_dir,
            &libstdcxx_dir,
            &kiln_builtin_22,
            &kiln_builtin,
            &sys_dir,
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(libcxx_dir.join("ranges"), "// ranges\n").unwrap();
        std::fs::write(libstdcxx_dir.join("cstddef"), "// cstddef\n").unwrap();

        let llvm_dir = llvm_dir.canonicalize().unwrap();
        let libcxx_dir = libcxx_dir.canonicalize().unwrap();
        let oracle_builtin = oracle_builtin.canonicalize().unwrap();
        let gcc_dir = gcc_dir.canonicalize().unwrap();
        let libstdcxx_dir = libstdcxx_dir.canonicalize().unwrap();
        let resource_dir = resource_dir.canonicalize().unwrap();
        let kiln_builtin_22 = kiln_builtin_22.canonicalize().unwrap();
        let kiln_builtin = kiln_builtin.canonicalize().unwrap();
        let sys_dir = sys_dir.canonicalize().unwrap();

        let stub = |rel: &str, out: &str| {
            let _ = write_script(&f, rel, &format!("echo '{out}'\nexit 0\n"));
        };
        stub("fake_bin/rustc", "rustc 1.95.0 (fake12345 2026-04-14)");
        let clangxx_path = write_script(
            &f,
            "fake_bin/clang++-19",
            &format!(
                "is_libcxx=0; no_builtin=0; is_ver=0\n\
                 for a in \"$@\"; do\n\
                   case \"$a\" in\n\
                     --version) is_ver=1 ;;\n\
                     -stdlib=libc++) is_libcxx=1 ;;\n\
                     -nobuiltininc) no_builtin=1 ;;\n\
                   esac\n\
                 done\n\
                 if [ \"$is_ver\" = 1 ]; then\n\
                   printf 'Debian clang version 19.1.7 (fake clang++-19)\\n'\n\
                   exit 0\n\
                 fi\n\
                 printf 'Debian clang version 19.1.7 (fake clang++-19)\\n' >&2\n\
                 printf 'Selected GCC installation: %s\\n' '{gcc}' >&2\n\
                 printf '#include \"...\" search starts here:\\n' >&2\n\
                 printf '#include <...> search starts here:\\n' >&2\n\
                 if [ \"$is_libcxx\" = 1 ]; then\n\
                   printf ' %s\\n' '{lc}' >&2\n\
                 else\n\
                   printf ' %s\\n' '{lstd}' >&2\n\
                 fi\n\
                 if [ \"$no_builtin\" = 0 ]; then\n\
                   printf ' %s\\n' '{ob}' >&2\n\
                 fi\n\
                 printf ' %s\\n' '{sys}' >&2\n\
                 printf 'End of search list.\\n' >&2\n\
                 exit 0\n",
                gcc = gcc_dir.display(),
                lc = libcxx_dir.display(),
                lstd = libstdcxx_dir.display(),
                ob = oracle_builtin.display(),
                sys = sys_dir.display(),
            ),
        )
        .canonicalize()
        .unwrap();
        stub("fake_bin/clang-19", "Debian clang version 19.1.7 (fake clang-19)");
        stub("fake_bin/patch", "GNU patch 2.7.6");
        stub("fake_bin/df", "df (GNU coreutils) 9.4");
        stub("fake_bin/git", "git version 2.47.0");
        stub("fake_bin/python3", "Python 3.13.0");
        stub("fake_bin/cmake", "cmake version 3.31.6");
        stub("fake_bin/make", "GNU Make 4.4.1");

        f.write("kiln/.git/HEAD", "7445c40de03c917f23084128f8ce0601d7d8dfc2\n");

        let search_json = fake_search_json(
            &[libstdcxx_dir.as_path()],
            &[libcxx_dir.as_path()],
            &[kiln_builtin_22.as_path(), kiln_builtin.as_path()],
            &[sys_dir.as_path()],
        );
        let tc_json_text = format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
            json_escape(&llvm_dir.to_string_lossy()),
            json_escape(&clangxx_path.to_string_lossy()),
            json_escape(&libcxx_dir.to_string_lossy()),
            json_escape(&libcxx_dir.to_string_lossy()),
            json_escape(&gcc_dir.to_string_lossy()),
            json_escape(&libstdcxx_dir.to_string_lossy()),
            json_escape(&resource_dir.to_string_lossy()),
            search_json,
        );
        f.write("toolchain.json", &tc_json_text);
        let toolchain_json = f.path("toolchain.json");
        let fake_cargo = write_fake_cargo(
            &f,
            "fake_cargo",
            &format!(
                "real_xtask={}\nslip_toolchain_json={}\n",
                env!("CARGO_BIN_EXE_xtask"),
                toolchain_json.display(),
            ),
        );

        Self {
            f,
            bin_dir,
            clangxx_path,
            llvm_dir,
            libcxx_dir,
            gcc_dir,
            libstdcxx_dir,
            resource_dir,
            kiln_builtin_22,
            kiln_builtin,
            sys_dir,
            toolchain_json,
            fake_cargo,
        }
    }

    pub fn default_search_json(&self) -> String {
        fake_search_json(
            &[self.libstdcxx_dir.as_path()],
            &[self.libcxx_dir.as_path()],
            &[self.kiln_builtin_22.as_path(), self.kiln_builtin.as_path()],
            &[self.sys_dir.as_path()],
        )
    }

    pub fn write_toolchain_json(&self, json: &str) {
        std::fs::write(&self.toolchain_json, json).unwrap();
    }

    pub fn step_env(&self) -> ci::StepEnv {
        let mut env = ci::StepEnv::isolated(Some(self.bin_dir.as_os_str().to_os_string()));
        env.test_root = Some(self.f.root().to_path_buf());
        env
    }
}

pub fn real_host_step_env() -> ci::StepEnv {
    let mut env = ci::StepEnv::from_process();
    env.bless = None;
    env.require_no_skips.clear();
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    env
}

pub fn make_fake_llvm_prefix(f: &Fixture, rel: &str, major: u32, version: &str) -> PathBuf {
    let prefix = f.path(rel);
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::create_dir_all(prefix.join(format!("lib/clang/{major}"))).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), format!("// fake ranges {major}\n"))
        .unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc", "clang++"] {
        let _ = write_script(f, &format!("{rel}/bin/{tool}"), "exit 0\n");
    }
    let _ = write_script(
        f,
        &format!("{rel}/bin/llvm-config"),
        &format!(
            "case \"$1\" in --version) echo {version};; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    prefix
}

pub fn gate_lookup_var(env: &ci::StepEnv, name: &str) -> Option<OsString> {
    env.gate_env.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
}

pub fn find_on_path_var(path: &OsStr, name: &str) -> PathBuf {
    std::env::split_paths(path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} not on PATH"))
}

pub fn prepend_gate_path(env: &mut ci::StepEnv, dir: &Path) {
    let sys = gate_lookup_var(env, "PATH").unwrap_or_default();
    let joined =
        std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&sys)))
            .unwrap();
    env.set_gate_var("PATH", joined);
}

/// Runs `ci::run --step preflight` with real `cargo` end-to-end.
pub fn run_real_preflight(env: &ci::StepEnv) -> (bool, String) {
    let cargo = env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok =
        ci::run(&opts, repo_root(), &cargo, Path::new(env!("CARGO_BIN_EXE_xtask")), env, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

/// Runs `ci::run` for `steps` using `fake-cargo` pointing directly at the
/// already-built real `slip` executable ([`host_slip_exe`]), so Kiln's real
/// `slip toolchain --json` AND the real `clang++-19` oracle probes run in
/// `env.gate_env` without re-invoking `cargo build -p slip_cli` or `cargo run
/// xtask ci-env` (WP-278 item 6).
pub fn run_steps_real_slip(
    f: &Fixture,
    steps: Vec<&'static str>,
    env: &ci::StepEnv,
) -> (bool, String) {
    let fake_cargo = write_fake_cargo(
        f,
        "_cached_real_slip_cargo",
        &format!(
            "real_xtask={}\nslip_bin={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            host_slip_exe().display(),
        ),
    );
    let opts = Options { steps, keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        fake_cargo.as_os_str(),
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        env,
        &mut out,
    );
    (ok, String::from_utf8(out).unwrap())
}

/// Runs `ci::run --step preflight` with the real `slip` executable
/// ([`host_slip_exe`]) and real `clang++-19` probes, skipping redundant cargo
/// invocations.
pub fn run_preflight_real_slip(f: &Fixture, env: &ci::StepEnv) -> (bool, String) {
    run_steps_real_slip(f, vec!["preflight"], env)
}

/// Runs `ci::run` for `steps` with the real host's cached `slip toolchain
/// --json` ([`host_slip_toolchain_json`]) and the real `clang++-19` oracle
/// probes in `env.gate_env`, for tests whose perturbation is strictly on the
/// oracle side (Kiln's toolchain on `PATH` is unchanged, WP-278 item 6).
pub fn run_steps_cached_kiln(
    f: &Fixture,
    steps: Vec<&'static str>,
    env: &ci::StepEnv,
) -> (bool, String) {
    let tc_file = f.path("_cached_host_tc.json");
    std::fs::write(&tc_file, host_slip_toolchain_json()).unwrap();
    let fake_cargo = write_fake_cargo(
        f,
        "_cached_kiln_cargo",
        &format!(
            "real_xtask={}\nslip_toolchain_json={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            tc_file.display(),
        ),
    );
    let opts = Options { steps, keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        fake_cargo.as_os_str(),
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        env,
        &mut out,
    );
    (ok, String::from_utf8(out).unwrap())
}

/// Runs `ci::run --step preflight` with the real host's cached Kiln toolchain
/// JSON and real `clang++-19` probes.
pub fn run_preflight_cached_kiln(f: &Fixture, env: &ci::StepEnv) -> (bool, String) {
    run_steps_cached_kiln(f, vec!["preflight"], env)
}
