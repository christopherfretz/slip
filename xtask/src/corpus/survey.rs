//! `cargo xtask corpus survey` (`spec/harness.md` §8, `docs/wp/WP-192.md`):
//! runs `slip migrate survey` over a configured corpus (defaulting to LLVM
//! rung 1 of `docs/design/09-namespace-migration.md` §13.1).
//!
//! ```text
//! cargo xtask corpus survey <corpus> [--rung <n>] [--from <name>] [--to <name>]
//!         [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
//!         [--unlisted-readonly]
//!         [--policy <file>] [--only <substring>]… [--limit <n>]
//!         [--format text|json] [-j <n>] [--slip <path>]
//! ```
//!
//! For `llvm` at `--rung 1` (the default), the owned set is `09` §13.1's rung-1
//! directories with `llvm/unittests/ObjCopy` explicitly left out until M4-V3:
//!
//! - `src/llvm/include/llvm/ObjCopy`
//! - `src/llvm/lib/ObjCopy`
//! - `src/llvm/tools/llvm-objcopy`
//! - `src/llvm/tools/llvm-dwarfutil`
//!
//! Relative paths given to `--owned`, `--readonly`, and `--rebuilt` all resolve
//! under `<corpus>` (`layout.dir`, containing `src/` and `build/`); absolute
//! paths are used as-is. When `--rebuilt` is omitted, `<corpus>/build` is added
//! iff it exists on disk.

use crate::corpus::{self, Layout, rows};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

pub const USAGE: &str = "\
usage: cargo xtask corpus survey <corpus> [--rung <n>] [--from <name>] [--to <name>]
               [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
               [--unlisted-readonly] [--policy <file>] [--only <substring>]… [--limit <n>]
               [--format text|json] [-j <n>] [--slip <path>]

Relative paths given to --owned, --readonly, and --rebuilt all resolve under
the corpus directory (<corpus>, containing src/ and build/); absolute paths
are used as-is. When --rebuilt is omitted, <corpus>/build is added iff it
exists on disk.";

/// Rung 1 owned directories for the `llvm` corpus (`09` §13.1), relative to
/// `<corpus>`: `src/llvm/unittests/ObjCopy` is intentionally excluded until M4-V3.
pub const LLVM_RUNG1_OWNED: [&str; 4] = [
    "src/llvm/include/llvm/ObjCopy",
    "src/llvm/lib/ObjCopy",
    "src/llvm/tools/llvm-objcopy",
    "src/llvm/tools/llvm-dwarfutil",
];

/// Default `--from` / `--to` namespaces for the `llvm` corpus migration survey.
pub const LLVM_DEFAULT_FROM: &str = "llvm";
pub const LLVM_DEFAULT_TO: &str = "mason";

/// Output format for `cargo xtask corpus survey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Text,
    Json,
}

impl Format {
    pub const fn name(self) -> &'static str {
        match self {
            Format::Text => "text",
            Format::Json => "json",
        }
    }
}

/// Parsed options for `cargo xtask corpus survey <corpus> ...`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub rung: u32,
    pub from: Option<String>,
    pub to: Option<String>,
    /// Paths relative to `<corpus>` (or absolute). Empty => rung default.
    pub owned: Vec<PathBuf>,
    /// Paths relative to `<corpus>` (or absolute).
    pub readonly: Vec<PathBuf>,
    /// Paths relative to `<corpus>` (or absolute). Empty => `<corpus>/build` if it exists (OWN-G1).
    pub rebuilt: Vec<PathBuf>,
    pub unlisted_readonly: bool,
    pub policy: Option<PathBuf>,
    pub only: Vec<String>,
    pub limit: Option<u64>,
    pub format: Format,
    pub jobs: Option<usize>,
    pub slip: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            rung: 1,
            from: None,
            to: None,
            owned: Vec::new(),
            readonly: Vec::new(),
            rebuilt: Vec::new(),
            unlisted_readonly: false,
            policy: None,
            only: Vec::new(),
            limit: None,
            format: Format::Text,
            jobs: None,
            slip: None,
        }
    }
}

/// Parses arguments after `corpus survey`.
pub fn parse_args(args: &[String]) -> Result<(String, Options), String> {
    let (corpus, rest) = match args {
        [c, rest @ ..] if !c.starts_with('-') => (c.clone(), rest),
        _ => return Err("missing corpus".to_owned()),
    };
    let mut o = Options::default();
    let mut rung_seen = false;
    let mut format_seen = false;
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("`{arg}` needs a value"));
        let twice = || format!("`{arg}` is given twice");
        match arg.as_str() {
            "--rung" if !rung_seen => {
                let v = value()?;
                let n = v
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| format!("--rung: `{v}` is not a positive integer"))?;
                o.rung = n;
                rung_seen = true;
            }
            "--from" if o.from.is_none() => o.from = Some(value()?),
            "--to" if o.to.is_none() => o.to = Some(value()?),
            "--owned" => o.owned.push(PathBuf::from(value()?)),
            "--readonly" => o.readonly.push(PathBuf::from(value()?)),
            "--rebuilt" => o.rebuilt.push(PathBuf::from(value()?)),
            "--unlisted-readonly" if !o.unlisted_readonly => o.unlisted_readonly = true,
            "--policy" if o.policy.is_none() => o.policy = Some(PathBuf::from(value()?)),
            "--only" => o.only.push(value()?),
            "--limit" if o.limit.is_none() => {
                let v = value()?;
                let n = v
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| format!("--limit: `{v}` is not a positive integer"))?;
                o.limit = Some(n);
            }
            "--format" if !format_seen => {
                let v = value()?;
                o.format = match v.as_str() {
                    "text" => Format::Text,
                    "json" => Format::Json,
                    _ => return Err(format!("--format: `{v}` is not `text` or `json`")),
                };
                format_seen = true;
            }
            "-j" if o.jobs.is_none() => {
                let v = value()?;
                let n = v
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| format!("-j: `{v}` is not a positive integer"))?;
                o.jobs = Some(n);
            }
            "--slip" if o.slip.is_none() => o.slip = Some(PathBuf::from(value()?)),
            "--rung"
            | "--from"
            | "--to"
            | "--unlisted-readonly"
            | "--policy"
            | "--limit"
            | "--format"
            | "-j"
            | "--slip" => return Err(twice()),
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok((corpus, o))
}

/// Resolves the default owned directories (relative to `<corpus>`) and
/// `(from, to)` namespaces for `(corpus, options)`.
pub fn resolve_defaults(
    corpus: &str,
    opts: &Options,
) -> Result<(String, String, Vec<PathBuf>), String> {
    let (default_from, default_to, default_owned): (Option<&str>, Option<&str>, Vec<PathBuf>) =
        match (corpus, opts.rung) {
            ("llvm", 1) => (
                Some(LLVM_DEFAULT_FROM),
                Some(LLVM_DEFAULT_TO),
                LLVM_RUNG1_OWNED.iter().map(PathBuf::from).collect(),
            ),
            ("llvm", r) => {
                return Err(format!(
                    "llvm rung {r} has no built-in owned set yet (pass --owned explicitly or use --rung 1)"
                ));
            }
            _ => (None, None, Vec::new()),
        };

    let from = opts
        .from
        .clone()
        .or_else(|| default_from.map(str::to_owned))
        .ok_or_else(|| format!("corpus `{corpus}` needs `--from <namespace>`"))?;
    let to = opts
        .to
        .clone()
        .or_else(|| default_to.map(str::to_owned))
        .ok_or_else(|| format!("corpus `{corpus}` needs `--to <namespace>`"))?;
    let owned = if opts.owned.is_empty() { default_owned } else { opts.owned.clone() };
    if owned.is_empty() {
        return Err(format!("corpus `{corpus}` needs at least one `--owned <path>`"));
    }
    Ok((from, to, owned))
}

fn resolve_under(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { base.join(p) }
}

/// Builds the `slip migrate survey` argument vector for `layout` and `opts`.
pub fn build_slip_args(
    corpus: &str,
    layout: &Layout,
    opts: &Options,
) -> Result<Vec<OsString>, String> {
    let (from, to, owned_rel) = resolve_defaults(corpus, opts)?;
    let store = layout.dir.join("survey-store");
    let mut a: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        layout.database().into(),
        "--from".into(),
        from.into(),
        "--to".into(),
        to.into(),
        "--store".into(),
        store.into(),
        "--relative-to".into(),
        layout.src.clone().into(),
        "--format".into(),
        opts.format.name().into(),
    ];
    for p in &owned_rel {
        a.push("--owned".into());
        a.push(resolve_under(&layout.dir, p).into());
    }
    if opts.readonly.is_empty() && corpus == "llvm" && opts.rung == 1 && opts.owned.is_empty() {
        // OWN-G2: on LLVM rung 1 (ObjCopy slice), the rest of `src/llvm` is an explicit
        // read-only dependency while the longer `--owned` ObjCopy paths win by longest-match.
        a.push("--readonly".into());
        a.push(layout.src.join("llvm").into());
    } else {
        for p in &opts.readonly {
            a.push("--readonly".into());
            a.push(resolve_under(&layout.dir, p).into());
        }
    }
    if opts.rebuilt.is_empty() {
        // OWN-G1 / SF4: list `<corpus>/build` as `--rebuilt` only when it exists on disk
        // (passing a nonexistent directory to `slip` is an input error).
        if layout.build.is_dir() {
            a.push("--rebuilt".into());
            a.push(layout.build.clone().into());
        }
    } else {
        for p in &opts.rebuilt {
            a.push("--rebuilt".into());
            a.push(resolve_under(&layout.dir, p).into());
        }
    }
    if opts.unlisted_readonly {
        a.push("--unlisted-readonly".into());
    }
    if let Some(policy) = &opts.policy {
        a.push("--policy".into());
        a.push(policy.clone().into());
    }
    for only in &opts.only {
        a.push("--only".into());
        a.push(only.into());
    }
    if let Some(limit) = opts.limit {
        a.push("--limit".into());
        a.push(limit.to_string().into());
    }
    if let Some(jobs) = opts.jobs {
        a.push("-j".into());
        a.push(jobs.to_string().into());
    }
    Ok(a)
}

/// Entry point for `cargo xtask corpus survey ...`.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let (name, opts) = match parse_args(args) {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("xtask corpus survey: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let corpora = match rows::load(repo) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("xtask corpus survey: {e}");
            return ExitCode::from(1);
        }
    };
    let c = match rows::find(&corpora, &name) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("xtask corpus survey: {e}");
            return ExitCode::from(1);
        }
    };
    let root = match corpus::corpus_root(repo, std::env::var_os("SLIP_CORPUS_DIR").as_deref()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("xtask corpus survey: {e}");
            return ExitCode::from(1);
        }
    };
    let layout = Layout::new(&root, &c.name);
    if !layout.database().is_file() {
        eprintln!(
            "xtask corpus survey: {} does not exist: run `cargo xtask corpus configure {}`",
            layout.database().display(),
            c.name
        );
        return ExitCode::from(1);
    }
    let slip_args = match build_slip_args(&c.name, &layout, &opts) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("xtask corpus survey: {e}");
            return ExitCode::from(2);
        }
    };
    let slip = match crate::slip_run::find_slip(
        repo,
        opts.slip.as_deref(),
        std::env::var_os("CARGO_TARGET_DIR").as_deref(),
    ) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("xtask corpus survey: {e}");
            return ExitCode::from(1);
        }
    };
    let mut cmd = Command::new(&slip);
    cmd.args(&slip_args);
    let status = match slip_exec::process::Child::spawn(
        &cmd,
        slip_exec::process::Io {
            stdin: Stdio::null(),
            stdout: Stdio::inherit(),
            stderr: Stdio::inherit(),
        },
        &slip_exec::process::Limits::default(),
    )
    .and_then(|mut c| c.wait())
    {
        Ok(s) => s,
        Err(e) => {
            eprintln!("xtask corpus survey: cannot run `{}`: {e}", slip.display());
            return ExitCode::from(1);
        }
    };
    match status.code() {
        Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        None => ExitCode::from(1),
    }
}
