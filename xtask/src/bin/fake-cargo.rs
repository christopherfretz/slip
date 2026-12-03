//! TEST FIXTURE, not part of Slip: a compiled stand-in for `cargo` and an
//! exact pre-shell environment dumper for `xtask/tests/ci.rs`.
//!
//! Unlike a `#!/bin/sh` script, a compiled binary does not synthesize `PWD` or
//! `SHLVL` in its own environment, so tests observe the exact process
//! environment `ci` passed without any `unset PWD` workaround (WP-246 FR3 H1).
//!
//! Configuration lives in `<argv[0]>.cfg` (one `key=value` per line):
//! - `real_xtask=<path>`: executable invoked for `run --quiet --package xtask -- ci-env`
//!   (through any `CARGO_TARGET_*_RUNNER` env var if set, just like real cargo).
//! - `ci_env_exit=<code>`: exit `ci-env` with `<code>` (after optional `ci_env_stdout`).
//! - `ci_env_stdout=<escaped>`: emit exact bytes (`\0`, `\n`, `\\` unescaped) for `ci-env`.
//! - `dump_env=<path>`: write this process's own NUL-terminated env to `<path>`
//!   before running `exec`.
//! - `dump_env_cargo_dir=<dir>`: write `<dir>/<cargo-tag>.env` (for non-`ci-env`
//!   invocations) before running `exec`.
//! - `dump_env_by_arg1=<dir>:<arg1>:<name>`: write `<dir>/<name>` when `argv[1] == arg1`,
//!   else `dump_env_default=<dir>:<name>`.
//! - `env.<NAME>=<VALUE>`: extra environment variable set ONLY when spawning `exec`
//!   (never on `ci-env`).
//! - `exec=<path>`: delegate executable spawned for non-`ci-env` invocations.

#![forbid(unsafe_code)]

use slip_model::json::{self, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

fn write_nul_env(out: &mut dyn std::io::Write) -> std::io::Result<()> {
    for (k, v) in std::env::vars_os() {
        #[cfg(unix)]
        let (kb, vb) = {
            use std::os::unix::ffi::OsStrExt as _;
            (k.as_bytes(), v.as_bytes())
        };
        #[cfg(not(unix))]
        let (ks, vs) = (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned());
        #[cfg(not(unix))]
        let (kb, vb) = (ks.as_bytes(), vs.as_bytes());
        out.write_all(kb)?;
        out.write_all(b"=")?;
        out.write_all(vb)?;
        out.write_all(b"\0")?;
    }
    out.flush()
}

fn unescape_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('0') => out.push(0),
                Some('n') => out.push(b'\n'),
                Some('r') => out.push(b'\r'),
                Some('\\') | None => out.push(b'\\'),
                Some(other) => {
                    out.push(b'\\');
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
                }
            }
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

fn dump_env_to(path: &Path) -> Result<(), String> {
    let mut f = std::fs::File::create(path)
        .map_err(|e| format!("fake-cargo: cannot create {}: {e}", path.display()))?;
    write_nul_env(&mut f).map_err(|e| format!("fake-cargo: cannot write {}: {e}", path.display()))
}

fn find_runner_env() -> Option<String> {
    let mut runners: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| {
            let ks = k.into_string().ok()?;
            if ks.starts_with("CARGO_TARGET_") && ks.ends_with("_RUNNER") {
                Some((ks, v.into_string().ok()?))
            } else {
                None
            }
        })
        .collect();
    runners.sort_by(|a, b| a.0.cmp(&b.0));
    runners.into_iter().next().map(|(_, v)| v)
}

fn run_ci_env(
    real_xtask: Option<&Path>,
    ci_env_exit: Option<u8>,
    ci_env_stdout: Option<&str>,
    ci_env_print_own_env: bool,
) -> ExitCode {
    if ci_env_print_own_env {
        let stdout = std::io::stdout();
        let mut handle = stdout.lock();
        if write_nul_env(&mut handle).is_err() {
            return ExitCode::from(1);
        }
        return ExitCode::from(ci_env_exit.unwrap_or(0));
    }
    if let Some(raw) = ci_env_stdout {
        let bytes = unescape_bytes(raw);
        let stdout = std::io::stdout();
        let mut handle = stdout.lock();
        if handle.write_all(&bytes).is_err() || handle.flush().is_err() {
            return ExitCode::from(1);
        }
        return ExitCode::from(ci_env_exit.unwrap_or(0));
    }
    if let Some(code) = ci_env_exit {
        return ExitCode::from(code);
    }
    if let Some(xtask) = real_xtask {
        let mut cmd = if let Some(runner) = find_runner_env() {
            let parts: Vec<&str> = runner.split_ascii_whitespace().collect();
            if parts.is_empty() {
                eprintln!("fake-cargo: empty CARGO_TARGET_*_RUNNER");
                return ExitCode::from(1);
            }
            let mut c = Command::new(parts[0]);
            c.args(&parts[1..]).arg(xtask).arg("ci-env");
            c
        } else {
            let mut c = Command::new(xtask);
            c.arg("ci-env");
            c
        };
        return match cmd.status() {
            Ok(s) => ExitCode::from(u8::try_from(s.code().unwrap_or(1)).unwrap_or(1)),
            Err(e) => {
                eprintln!("fake-cargo: cannot run ci-env: {e}");
                ExitCode::from(1)
            }
        };
    }
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    if write_nul_env(&mut handle).is_err() { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

#[derive(Default)]
struct Config {
    real_xtask: Option<PathBuf>,
    ci_env_exit: Option<u8>,
    ci_env_stdout: Option<String>,
    ci_env_print_own_env: bool,
    dump_env: Option<PathBuf>,
    dump_env_cargo_dir: Option<PathBuf>,
    dump_env_by_arg1: Vec<(PathBuf, String, String)>,
    dump_env_default: Option<(PathBuf, String)>,
    exec_path: Option<PathBuf>,
    exec_argv: bool,
    capture_test_runner: bool,
    extra_env: Vec<(String, String)>,
}

impl Config {
    fn parse(cfg_text: &str) -> Self {
        let mut cfg = Self::default();
        for line in cfg_text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k {
                "real_xtask" => cfg.real_xtask = Some(PathBuf::from(v)),
                "ci_env_exit" => cfg.ci_env_exit = v.parse().ok(),
                "ci_env_stdout" => cfg.ci_env_stdout = Some(v.to_owned()),
                "ci_env_print_own_env" => cfg.ci_env_print_own_env = v == "1",
                "dump_env" => cfg.dump_env = Some(PathBuf::from(v)),
                "dump_env_cargo_dir" => cfg.dump_env_cargo_dir = Some(PathBuf::from(v)),
                "dump_env_by_arg1" => {
                    let mut parts = v.splitn(3, '|');
                    if let (Some(dir), Some(arg1), Some(name)) =
                        (parts.next(), parts.next(), parts.next())
                    {
                        cfg.dump_env_by_arg1.push((
                            PathBuf::from(dir),
                            arg1.to_owned(),
                            name.to_owned(),
                        ));
                    }
                }
                "dump_env_default" => {
                    if let Some((dir, name)) = v.split_once('|') {
                        cfg.dump_env_default = Some((PathBuf::from(dir), name.to_owned()));
                    }
                }
                "exec" => cfg.exec_path = Some(PathBuf::from(v)),
                "exec_argv" => cfg.exec_argv = v == "1",
                "capture_test_runner" => cfg.capture_test_runner = v == "1",
                other if other.starts_with("env.") => {
                    cfg.extra_env.push((other["env.".len()..].to_owned(), v.to_owned()));
                }
                _ => {}
            }
        }
        cfg
    }
}

fn maybe_dump_envs(cfg: &Config, str_args: &[String]) -> Result<(), String> {
    if let Some(ref p) = cfg.dump_env {
        dump_env_to(p)?;
    }
    if let Some(ref dir) = cfg.dump_env_cargo_dir {
        let a1 = str_args.first().map_or("none", String::as_str);
        let a2 = str_args.get(1).map_or("none", String::as_str);
        let mut tag = format!("cargo-{a1}-{a2}");
        if str_args.windows(2).any(|w| w[0] == "-p" && w[1] == "slip_kiln") {
            tag.push_str("-kiln");
        }
        dump_env_to(&dir.join(format!("{tag}.env")))?;
    }
    if !cfg.dump_env_by_arg1.is_empty() || cfg.dump_env_default.is_some() {
        let a1 = str_args.first().map_or("", String::as_str);
        let target = cfg
            .dump_env_by_arg1
            .iter()
            .find(|(_, expected, _)| expected == a1)
            .map(|(dir, _, name)| dir.join(name))
            .or_else(|| cfg.dump_env_default.as_ref().map(|(dir, name)| dir.join(name)));
        if let Some(p) = target {
            dump_env_to(&p)?;
        }
    }
    Ok(())
}

struct FakeCapturedTests {
    build_out_dir: BTreeMap<String, String>,
    build_env: BTreeMap<String, Vec<(String, String)>>,
    tests: Vec<(String, String, String)>,
}

fn parse_fake_test_jsonl(text: &str) -> Option<FakeCapturedTests> {
    let mut out = FakeCapturedTests {
        build_out_dir: BTreeMap::new(),
        build_env: BTreeMap::new(),
        tests: Vec::new(),
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val = json::parse(trimmed.as_bytes()).ok()?;
        let reason = val.get("reason").and_then(Value::as_str)?;
        match reason {
            "build-script-executed" => {
                if let Some(pkg) = val.get("package_id").and_then(Value::as_str) {
                    if let Some(od) =
                        val.get("out_dir").and_then(Value::as_str).filter(|s| !s.is_empty())
                    {
                        out.build_out_dir.insert(pkg.to_owned(), od.to_owned());
                    }
                    if let Some(arr) = val.get("env").and_then(Value::as_array) {
                        let pairs: Vec<(String, String)> = arr
                            .iter()
                            .filter_map(|e| {
                                let a = e.as_array()?;
                                if a.len() == 2 {
                                    Some((a[0].as_str()?.to_owned(), a[1].as_str()?.to_owned()))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        out.build_env.insert(pkg.to_owned(), pairs);
                    }
                }
            }
            "compiler-artifact" => {
                if val.get("profile").and_then(|p| p.get("test")).and_then(Value::as_bool)
                    == Some(true)
                    && let (Some(exe), Some(manifest), Some(pkg)) = (
                        val.get("executable").and_then(Value::as_str).filter(|s| !s.is_empty()),
                        val.get("manifest_path").and_then(Value::as_str),
                        val.get("package_id").and_then(Value::as_str),
                    )
                {
                    out.tests.push((exe.to_owned(), manifest.to_owned(), pkg.to_owned()));
                }
            }
            _ => {}
        }
    }
    Some(out)
}

fn parse_config_runner(str_args: &[String]) -> Option<Vec<String>> {
    for pair in str_args.windows(2) {
        if pair[0] != "--config" {
            continue;
        }
        let val = pair[1].as_str();
        let Some((_, rhs)) = val.split_once(".runner=[") else {
            continue;
        };
        let Some(inner) = rhs.strip_suffix(']') else {
            continue;
        };
        let mut parts = Vec::new();
        for item in inner.split(',') {
            let trimmed = item.trim();
            if let Some(s) = trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
                parts.push(s.to_owned());
            } else if let Some(s) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                parts.push(s.to_owned());
            }
        }
        if !parts.is_empty() {
            return Some(parts);
        }
    }
    None
}

fn run_captured_test_exec(
    prog: &Path,
    args: &[OsString],
    str_args: &[String],
    extra_env: &[(String, String)],
) -> ExitCode {
    let mut cmd = Command::new(prog);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::inherit());
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let out = match cmd.output() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("fake-cargo: cannot exec {}: {e}", prog.display());
            return ExitCode::from(1);
        }
    };
    if !out.status.success() {
        let stdout = std::io::stdout();
        let mut handle = stdout.lock();
        let _ = handle.write_all(&out.stdout);
        let _ = handle.flush();
        return ExitCode::from(u8::try_from(out.status.code().unwrap_or(1)).unwrap_or(1));
    }
    let parsed_opt = std::str::from_utf8(&out.stdout)
        .ok()
        .and_then(parse_fake_test_jsonl)
        .filter(|p| !p.tests.is_empty());
    let Some(parsed) = parsed_opt else {
        let stdout = std::io::stdout();
        let mut handle = stdout.lock();
        if handle.write_all(&out.stdout).is_err() || handle.flush().is_err() {
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    };

    let runner_parts: Vec<String> = if let Some(runner) = find_runner_env() {
        let parts: Vec<String> = runner.split_whitespace().map(str::to_owned).collect();
        if parts.is_empty() {
            eprintln!("fake-cargo: empty CARGO_TARGET_*_RUNNER");
            return ExitCode::from(1);
        }
        parts
    } else {
        parse_config_runner(str_args).unwrap_or_default()
    };

    let extra_args: &[OsString] = match args.iter().position(|a| a == "--") {
        Some(idx) => &args[idx + 1..],
        None => &[],
    };

    let mut first_fail: Option<u8> = None;
    for (exe, manifest, pkg) in parsed.tests {
        let mut rcmd = if let Some((first, rest)) = runner_parts.split_first() {
            let mut c = Command::new(first);
            c.args(rest).arg(&exe);
            c
        } else {
            Command::new(&exe)
        };
        rcmd.args(extra_args);
        if let Some(dir) = Path::new(&manifest).parent()
            && dir.is_dir()
        {
            rcmd.current_dir(dir);
        }
        if let Some(od) = parsed.build_out_dir.get(&pkg) {
            rcmd.env("OUT_DIR", od);
        }
        if let Some(pairs) = parsed.build_env.get(&pkg) {
            for (k, v) in pairs {
                rcmd.env(k, v);
            }
        }
        match rcmd.status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                first_fail.get_or_insert_with(|| u8::try_from(s.code().unwrap_or(1)).unwrap_or(1));
            }
            Err(e) => {
                eprintln!("fake-cargo: cannot run test binary/runner: {e}");
                first_fail.get_or_insert(1);
            }
        }
    }
    match first_fail {
        Some(code) => ExitCode::from(code),
        None => ExitCode::SUCCESS,
    }
}

fn spawn_with_env(prog: &Path, args: &[OsString], extra_env: &[(String, String)]) -> ExitCode {
    let mut cmd = Command::new(prog);
    cmd.args(args);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    match cmd.status() {
        Ok(s) => ExitCode::from(u8::try_from(s.code().unwrap_or(1)).unwrap_or(1)),
        Err(e) => {
            eprintln!("fake-cargo: cannot exec {}: {e}", prog.display());
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    let mut args_iter = std::env::args_os();
    let Some(argv0) = args_iter.next() else {
        return ExitCode::from(2);
    };
    let args: Vec<OsString> = args_iter.collect();
    if args.len() == 1 && args[0] == "--probe" {
        return ExitCode::SUCCESS;
    }

    let mut cfg_path = argv0;
    cfg_path.push(".cfg");
    let cfg_text = match std::fs::read_to_string(&cfg_path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("fake-cargo: cannot read {}: {e}", Path::new(&cfg_path).display());
            return ExitCode::from(2);
        }
    };
    let cfg = Config::parse(&cfg_text);

    let str_args: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let is_ci_env = str_args.len() == 6
        && str_args[0] == "run"
        && str_args[1] == "--quiet"
        && str_args[2] == "--package"
        && str_args[3] == "xtask"
        && str_args[4] == "--"
        && str_args[5] == "ci-env";
    if is_ci_env {
        return run_ci_env(
            cfg.real_xtask.as_deref(),
            cfg.ci_env_exit,
            cfg.ci_env_stdout.as_deref(),
            cfg.ci_env_print_own_env,
        );
    }

    if let Err(e) = maybe_dump_envs(&cfg, &str_args) {
        eprintln!("{e}");
        return ExitCode::from(1);
    }

    if cfg.exec_argv {
        let Some((prog, rest)) = args.split_first() else {
            return ExitCode::SUCCESS;
        };
        return spawn_with_env(Path::new(prog), rest, &cfg.extra_env);
    }

    let Some(ref exec) = cfg.exec_path else {
        return ExitCode::SUCCESS;
    };
    if cfg.capture_test_runner
        && str_args.first().map(String::as_str) == Some("test")
        && str_args.get(1).map(String::as_str) == Some("--no-fail-fast")
    {
        return run_captured_test_exec(exec, &args, &str_args, &cfg.extra_env);
    }
    spawn_with_env(exec, &args, &cfg.extra_env)
}
