//! The `metered` lint (`spec/harness.md` §3, §3.2 and §3.3; WP-235,
//! WP-265, designs 265r and 265r2): the kernels behind the digest and
//! inclusion cost meters are the reviewed ones, and they are what their
//! crates compile.
//!
//! The meter's boundary is a type: the guarded data sits in private fields
//! of the types of two kernel files, so the compiler refuses an uncounted
//! read written anywhere else. What the compiler cannot see is whether the
//! kernel is still the reviewed text, and whether its crate compiles it.
//! [`check`] holds that from the repository's text:
//! 1. each kernel file has its pinned BLAKE3 digest ([`KERNELS`]);
//! 2. its crate's `src/lib.rs` mounts it with one bare `mod <name>;` (no
//!    attribute, no visibility, inside no block);
//! 3. no `.rs` file under `crates/` or `xtask/` holds an `extern crate`
//!    item, which could rename a crate root to `std` under a kernel;
//! 4. a kernel whose pin holds carries only the attributes of §3.3 and
//!    defines no trait;
//! 5. the repository's cargo configuration is the pinned one ([`CONFIGS`]).
//!
//! [`check_build`] asks cargo, in the gate, what a manifest means: 6. the
//! kernel crate's library root is its `src/lib.rs`; 7. none of its extern
//! names is `std`, `core`, `alloc` or an identifier of its kernel. And
//! 8. no rustflags variable passes `--extern`. Clauses 5 and 8 are
//! tripwires (§3.3, not claimed 6).
//!
//! It reads Rust only as adjacent tokens of [`super::rust_tokens`] and no
//! manifest at all; it matches no field, type or method name.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use slip_model::hash::content_digest;
use slip_model::json::{self, Value};

use super::Violation;
use super::rust_tokens::{Token, tokens};
use crate::repo::Repo;
use crate::test_runner::command_with_env;

const LINT: &str = "metered";

/// One kernel: a file of a crate, mounted as a module of its crate root.
#[derive(Debug, Clone, Copy)]
pub struct Kernel<'a> {
    /// The crate's directory, relative to the repository root.
    pub krate: &'a str,
    /// The module name; the file is `<krate>/src/<name>.rs`.
    pub name: &'a str,
    /// The BLAKE3 digest of the reviewed file, lowercase hex.
    pub blake3: &'a str,
}

impl Kernel<'_> {
    /// The kernel file, relative to the repository root.
    pub fn file(&self) -> String {
        format!("{}/src/{}.rs", self.krate, self.name)
    }

    fn lib(&self) -> String {
        format!("{}/src/lib.rs", self.krate)
    }
}

/// The kernels (`spec/harness.md` §3.3). A change to a kernel, or to this
/// table, is reviewed against the kernel rules of §3.3 by an independent
/// reviewer before it merges.
pub const KERNELS: &[Kernel<'static>] = &[
    Kernel {
        krate: "crates/slip_digest",
        name: "metered",
        blake3: "5803d8c61f59adf0aded5bdf1aa9b8be7b4364815154f6bcfc4f5cff7b0ae7d2",
    },
    Kernel {
        krate: "crates/slip_kiln",
        name: "metered_record",
        blake3: "42811225e1bc529f46109f7c8f264d49b90f17dc26da90a41876e76246ef176c",
    },
];

/// The repository's cargo configuration files and their BLAKE3 digests
/// (clause 5). A change is reviewed for flags it gives rustc (§3.3).
pub const CONFIGS: &[(&str, &str)] =
    &[(".cargo/config.toml", "e00f877de2712d1b77b27e559f721e8828b8372e3284bddede4774588798744f")];

/// The attributes a kernel may carry (§3.3; clause 4).
const ATTRIBUTES: &[&str] = &["inline", "allow", "expect", "doc", "cfg"];

/// `metered`, clauses 1 to 5, with the committed tables.
pub fn check(repo: &Repo) -> Vec<Violation> {
    check_with(repo, KERNELS)
}

/// Clauses 1 to 5 with the kernel table `kernels` (a test pins a patched
/// kernel through this).
pub fn check_with(repo: &Repo, kernels: &[Kernel<'_>]) -> Vec<Violation> {
    let mut out = Vec::new();
    for k in kernels {
        let lib = k.lib();
        if !repo.is_file(&lib) {
            continue;
        }
        let file = k.file();
        let bytes =
            if repo.is_file(&file) { std::fs::read(repo.root().join(&file)).ok() } else { None };
        let pin = pin_check(&file, bytes.as_deref(), k.blake3);
        // Clause 4 reads only a kernel whose pin holds.
        if pin.is_none()
            && let Some(text) = bytes.as_deref().and_then(|b| std::str::from_utf8(b).ok())
        {
            out.extend(syntax(&file, text));
        }
        out.extend(pin);
        mounted(repo, k, &lib, &mut out);
    }
    for rel in repo.files().filter(|f| f.starts_with("crates/") || f.starts_with("xtask/")) {
        if Path::new(rel).extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let Some(text) = repo.read(rel) else { continue };
        let toks = tokens(&text);
        for w in toks.windows(2) {
            if w[0].text == "extern" && w[1].text == "crate" {
                out.push(Violation::new(
                    rel,
                    Some(w[0].line),
                    LINT,
                    "an `extern crate` item can rename a crate root under a kernel",
                ));
            }
        }
    }
    configs(repo, &mut out);
    out
}

/// Clause 1, a function of `(path, bytes)` alone: the bytes of the kernel
/// file `path` are the ones [`KERNELS`] pins. Nothing for a path that is
/// no kernel's file.
pub fn pinned(path: &str, bytes: &[u8]) -> Option<Violation> {
    let k = KERNELS.iter().find(|k| k.file() == path)?;
    pin_check(path, Some(bytes), k.blake3)
}

/// Clause 1 against the digest `want`; `bytes` is `None` for a missing file.
fn pin_check(path: &str, bytes: Option<&[u8]>, want: &str) -> Option<Violation> {
    let Some(bytes) = bytes else {
        return Some(Violation::new(path, None, LINT, "kernel file missing"));
    };
    let got = content_digest(bytes).to_string();
    (got != want).then(|| {
        Violation::new(
            path,
            None,
            LINT,
            format!(
                "kernel changed: BLAKE3 {got}, pinned {want}; review it against \
                 spec/harness.md §3.3 and re-pin"
            ),
        )
    })
}

/// Clause 2: `lib.rs` mounts the kernel once, with a bare `mod <name>;` at
/// the top level of the file, not as its first item.
fn mounted(repo: &Repo, k: &Kernel<'_>, lib: &str, out: &mut Vec<Violation>) {
    let Some(text) = repo.read(lib) else {
        out.push(Violation::new(lib, None, LINT, format!("mounts `{}` 0 times", k.name)));
        return;
    };
    let toks = tokens(&text);
    let mut depth = 0usize;
    let mut found: Vec<(usize, usize)> = Vec::new(); // (token index, depth)
    for (i, t) in toks.iter().enumerate() {
        match t.text {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth = depth.saturating_sub(1),
            "mod" if toks.get(i + 1).is_some_and(|n| n.text == k.name) => found.push((i, depth)),
            _ => {}
        }
    }
    if found.len() != 1 {
        out.push(Violation::new(
            lib,
            None,
            LINT,
            format!("mounts `{}` {} times", k.name, found.len()),
        ));
        return;
    }
    let (i, depth) = found[0];
    let before = i.checked_sub(1).map(|b| toks[b].text);
    let bare = depth == 0
        && toks.get(i + 2).is_some_and(|t: &Token<'_>| t.text == ";")
        && matches!(before, Some(";" | "}"));
    if !bare {
        out.push(Violation::new(
            lib,
            Some(toks[i].line),
            LINT,
            format!("the kernel `{0}` is mounted by one bare `mod {0};`", k.name),
        ));
    }
}

/// Clause 4: the kernel's attributes are of the closed set of §3.3, none
/// is an inner attribute, and it defines no trait.
fn syntax(file: &str, text: &str) -> Vec<Violation> {
    let toks = tokens(text);
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        match t.text {
            "#" => match toks.get(i + 1).map(|n| n.text) {
                Some("!") => out.push(Violation::new(
                    file,
                    Some(t.line),
                    LINT,
                    "a kernel has no inner attribute",
                )),
                Some("[") => {
                    let name = toks.get(i + 2).map_or("", |n| n.text);
                    if !ATTRIBUTES.contains(&name) {
                        out.push(Violation::new(
                            file,
                            Some(t.line),
                            LINT,
                            format!("a kernel does not carry the attribute `{name}`"),
                        ));
                    }
                }
                other => out.push(Violation::new(
                    file,
                    Some(t.line),
                    LINT,
                    format!("a kernel does not carry the attribute `{}`", other.unwrap_or("")),
                )),
            },
            "trait" => {
                out.push(Violation::new(file, Some(t.line), LINT, "a kernel defines no trait"));
            }
            _ => {}
        }
    }
    out
}

/// Clause 5: each cargo configuration file of the repository is pinned.
fn configs(repo: &Repo, out: &mut Vec<Violation>) {
    for rel in repo.files() {
        let p = Path::new(rel);
        let in_cargo_dir = p.parent().and_then(Path::file_name).is_some_and(|d| d == ".cargo");
        let named = p.file_name().is_some_and(|n| n == "config" || n == "config.toml");
        if !(in_cargo_dir && named) {
            continue;
        }
        let Some(&(_, want)) = CONFIGS.iter().find(|(path, _)| *path == rel) else {
            out.push(Violation::new(rel, None, LINT, "an unpinned cargo configuration file"));
            continue;
        };
        let Ok(bytes) = std::fs::read(repo.root().join(rel)) else { continue };
        let got = content_digest(&bytes).to_string();
        if got != want {
            out.push(Violation::new(
                rel,
                None,
                LINT,
                format!(
                    "cargo configuration changed: BLAKE3 {got}, pinned {want}; check that it \
                     gives rustc no flags (spec/harness.md §3.3) and re-pin"
                ),
            ));
        }
    }
}

/// One kernel crate as clauses 6 and 7 see it: its directory, its kernel's
/// module name, and the kernel file's text (whose tokens are the names an
/// extern name must not take).
#[derive(Debug, Clone, Copy)]
pub struct BuildKernel<'a> {
    pub krate: &'a str,
    pub name: &'a str,
    pub text: &'a str,
}

/// The cargo `cargo xtask lint` asks: `$CARGO`, else `cargo`.
pub fn own_cargo() -> OsString {
    std::env::var_os("CARGO").filter(|c| !c.is_empty()).unwrap_or_else(|| "cargo".into())
}

/// The part of `metered` that asks cargo and reads the environment: asks
/// `cargo`, started with exactly the environment `env`, once (clauses 6
/// and 7, for the kernels whose `lib.rs` is listed), and reads the
/// rustflags variables of `env` (clause 8). `cargo xtask lint` passes
/// [`own_cargo`] and its own environment; the gate's `lint` step passes the
/// gate's cargo and the gate environment (§2), which its builds get.
pub fn check_build(repo: &Repo, cargo: &OsStr, env: &[(OsString, OsString)]) -> Vec<Violation> {
    let texts: Vec<(Kernel<'static>, String)> = KERNELS
        .iter()
        .filter(|k| repo.is_file(&k.lib()))
        .map(|k| (*k, repo.read(&k.file()).unwrap_or_default()))
        .collect();
    let mut out = Vec::new();
    if !texts.is_empty() {
        let kernels: Vec<BuildKernel<'_>> = texts
            .iter()
            .map(|(k, text)| BuildKernel { krate: k.krate, name: k.name, text })
            .collect();
        match cargo_metadata(repo.root(), cargo, env) {
            Ok(meta) => out.extend(build_clauses(repo.root(), &meta, &kernels)),
            Err(e) => out.push(Violation::new(
                "Cargo.toml",
                None,
                LINT,
                format!("cargo metadata failed: {e}"),
            )),
        }
    }
    let vars: Vec<(String, String)> = env
        .iter()
        .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v.to_string_lossy().into_owned())))
        .collect();
    out.extend(rustflags(&vars));
    out
}

/// The lint's question to cargo: `<cargo> metadata --format-version 1
/// --locked --all-features` in `root`, started with exactly the environment
/// `env`, parsed. `Err` holds the first line of its error.
pub fn cargo_metadata(
    root: &Path,
    cargo: &OsStr,
    env: &[(OsString, OsString)],
) -> Result<Value, String> {
    let first_line = |s: &str| s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_owned();
    let got = command_with_env(cargo, env)
        .args(["metadata", "--format-version", "1", "--locked", "--all-features"])
        .current_dir(root)
        .output()
        .map_err(|e| e.to_string())?;
    if !got.status.success() {
        return Err(first_line(&String::from_utf8_lossy(&got.stderr)));
    }
    json::parse(&got.stdout).map_err(|e| e.to_string())
}

/// Clauses 6 and 7, a function of cargo's answer `meta` for the workspace
/// at `root` and of the kernel crates.
pub fn build_clauses(root: &Path, meta: &Value, kernels: &[BuildKernel<'_>]) -> Vec<Violation> {
    let packages = meta.get("packages").and_then(Value::as_array).unwrap_or(&[]);
    let nodes =
        meta.get("resolve").and_then(|r| r.get("nodes")).and_then(Value::as_array).unwrap_or(&[]);
    let mut out = Vec::new();
    for k in kernels {
        let manifest = format!("{}/Cargo.toml", k.krate);
        let want = same_path(&root.join(&manifest));
        let Some(pkg) = packages.iter().find(|p| {
            p.get("manifest_path")
                .and_then(Value::as_str)
                .is_some_and(|m| same_path(Path::new(m)) == want)
        }) else {
            out.push(Violation::new(manifest, None, LINT, "cargo lists no package here"));
            continue;
        };
        // Clause 6: one library target, rooted at `src/lib.rs`.
        let libs: Vec<&str> = pkg
            .get("targets")
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .filter(|t| {
                let kinds = t.get("kind").and_then(Value::as_array).unwrap_or(&[]);
                !kinds
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|k| matches!(k, "bin" | "example" | "test" | "bench" | "custom-build"))
            })
            .filter_map(|t| t.get("src_path").and_then(Value::as_str))
            .collect();
        let lib_rs = want.parent().map(|d| d.join("src").join("lib.rs"));
        let rooted =
            libs.len() == 1 && lib_rs.as_deref() == Some(same_path(Path::new(libs[0])).as_path());
        if !rooted {
            let shown: Vec<String> = libs.iter().map(|p| shown_path(root, p)).collect();
            out.push(Violation::new(
                manifest.as_str(),
                None,
                LINT,
                format!(
                    "cargo compiles `{}` as the crate root; a kernel's crate root is `src/lib.rs`",
                    shown.join("`, `")
                ),
            ));
        }
        // Clause 7: the crate's extern names.
        let id = pkg.get("id").and_then(Value::as_str);
        let deps = nodes
            .iter()
            .find(|n| n.get("id").and_then(Value::as_str) == id)
            .and_then(|n| n.get("deps"))
            .and_then(Value::as_array)
            .unwrap_or(&[]);
        let idents: BTreeSet<&str> = tokens(k.text).into_iter().map(|t| t.text).collect();
        let mut names: Vec<&str> = deps
            .iter()
            .filter_map(|d| d.get("name").and_then(Value::as_str))
            .filter(|n| matches!(*n, "std" | "core" | "alloc") || idents.contains(n))
            .collect();
        names.sort_unstable();
        names.dedup();
        for n in names {
            out.push(Violation::new(
                manifest.as_str(),
                None,
                LINT,
                format!(
                    "cargo gives the crate the extern name `{n}`, which the kernel `{}.rs` uses",
                    k.name
                ),
            ));
        }
    }
    out
}

/// `p` with symbolic links resolved when it exists (cargo may name a path
/// through another spelling than the repository root's).
fn same_path(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// `p` relative to `root` when it lies under it.
fn shown_path(root: &Path, p: &str) -> String {
    let p = same_path(Path::new(p));
    let r = same_path(root);
    p.strip_prefix(&r).map_or_else(|_| p.display().to_string(), |q| q.display().to_string())
}

/// Clause 8 (a tripwire), a function of `(name, value)` pairs: no rustflags
/// variable passes `--extern` to rustc.
pub fn rustflags(vars: &[(String, String)]) -> Vec<Violation> {
    let mut hits: Vec<&str> = vars
        .iter()
        .filter(|(name, value)| is_rustflags(name) && value.contains("--extern"))
        .map(|(name, _)| name.as_str())
        .collect();
    hits.sort_unstable();
    hits.into_iter()
        .map(|name| {
            Violation::new(
                "Cargo.toml",
                None,
                LINT,
                format!("the environment variable `{name}` passes `--extern` to rustc"),
            )
        })
        .collect()
}

fn is_rustflags(name: &str) -> bool {
    matches!(name, "RUSTFLAGS" | "CARGO_ENCODED_RUSTFLAGS" | "CARGO_BUILD_RUSTFLAGS")
        || name
            .strip_prefix("CARGO_TARGET_")
            .is_some_and(|r| r.len() > "_RUSTFLAGS".len() && r.ends_with("_RUSTFLAGS"))
}
