//! Which files are test code is rustc's answer (spec/harness.md §3.2;
//! WP-219 fix round 3). The `kiln-emulation` lint leaves out the files only
//! `#[cfg(test)]` code makes modules of, found by its own walk of the `mod`
//! declarations ([`super::kiln_emulation`]): a fast path. The gate checks
//! that walk against the dep-info rustc writes for the build it already
//! does (`cargo check --workspace --release --all-targets`, the `release`
//! step): a file is test code when a unit compiled with `--test` lists it
//! and no other unit does (a library, binary, example, build script or
//! proc-macro). Every file the two answers disagree on is a violation that
//! names it, either way round. Slip does not grow its walk to chase rustc's
//! module resolution ("no second reader"): a shape the walk misses fails the
//! gate, and the declaration is then written in a shape it follows.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use slip_model::json::{self, Value};

use super::Violation;
use super::kiln_emulation::{checked_file, crate_root, lint_test_files};
use crate::repo::Repo;

const LINT: &str = "kiln-emulation";

/// One unit cargo compiled: a target, with or without `--test`, and the
/// dep-info file rustc wrote for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// The label: `<package directory>: <kind>`, the target's name in backticks,
    /// and ` (--test)` for a test unit.
    pub name: String,
    /// Compiled with `--test` (cargo's `profile.test`).
    pub test: bool,
    pub dep_info: PathBuf,
}

/// The outcome of [`cross_check`].
#[derive(Debug, Clone, Default)]
pub struct CrossCheck {
    /// The units read.
    pub units: usize,
    /// The test files by rustc: listed by a test unit and by no other.
    pub rustc: BTreeSet<String>,
    /// The test files by the lint's walk.
    pub lint: BTreeSet<String>,
    /// A file the two disagree on, and a crate root the lint starts from
    /// that no unit compiles.
    pub violations: Vec<Violation>,
}

/// The dep-info file of an artifact `file` of target `target` (its name):
/// `<dir>/<crate>-<hash>.d` beside `lib<crate>-<hash>.rmeta` (or `.rlib`, or
/// an executable `<crate>-<hash>`), and for a build script, whose artifact
/// is `<dir>/build-script-build` in a directory `<package>-<hash>`,
/// `<dir>/build_script_build-<hash>.d`.
fn dep_info_of(target: &str, file: &Path) -> Option<PathBuf> {
    let dir = file.parent()?;
    let name = file.file_name()?.to_str()?;
    let krate = target.replace('-', "_");
    let stem = name.split_once('.').map_or(name, |(s, _)| s);
    let stem =
        stem.strip_prefix("lib").filter(|s| s.starts_with(&format!("{krate}-"))).unwrap_or(stem);
    let mut candidates = vec![dir.join(format!("{stem}.d"))];
    if let Some((_, hash)) =
        dir.file_name().and_then(|d| d.to_str()).and_then(|d| d.rsplit_once('-'))
    {
        candidates.push(dir.join(format!("{krate}-{hash}.d")));
    }
    candidates.into_iter().find(|c| c.is_file())
}

/// The units of cargo's `--message-format=json` stream `stream`: one per
/// `compiler-artifact` message. `Err` when a message is malformed or a
/// unit's dep-info file is not found (the check fails closed).
pub fn units(stream: &str) -> Result<Vec<Unit>, String> {
    let mut out = Vec::new();
    for (i, line) in stream.lines().enumerate() {
        let line = line.trim();
        if !line.starts_with('{') {
            continue;
        }
        let bad = |what: &str| format!("cargo JSON line {}: {what}", i + 1);
        let v = json::parse(line.as_bytes()).map_err(|e| bad(&format!("malformed: {e}")))?;
        if v.get("reason").and_then(Value::as_str) != Some("compiler-artifact") {
            continue;
        }
        let target = v.get("target").ok_or_else(|| bad("no `target`"))?;
        let name =
            target.get("name").and_then(Value::as_str).ok_or_else(|| bad("no target name"))?;
        let kind = target
            .get("kind")
            .and_then(Value::as_array)
            .and_then(|k| k.first())
            .and_then(Value::as_str)
            .ok_or_else(|| bad("no target kind"))?;
        let test = v
            .get("profile")
            .and_then(|p| p.get("test"))
            .and_then(Value::as_bool)
            .ok_or_else(|| bad("no `profile.test`"))?;
        let package = v
            .get("manifest_path")
            .and_then(Value::as_str)
            .and_then(|m| Path::new(m).parent()?.file_name()?.to_str())
            .unwrap_or("?");
        let label = format!("{package}: {kind} `{name}`{}", if test { " (--test)" } else { "" });
        let files: Vec<&str> = v
            .get("filenames")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("no `filenames`"))?
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let dep_info = files
            .iter()
            .find_map(|f| dep_info_of(name, Path::new(f)))
            .ok_or_else(|| format!("no dep-info file beside {files:?} ({label})"))?;
        out.push(Unit { name: label, test, dep_info });
    }
    Ok(out)
}

/// The prerequisites of the first rule of a dep-info file (`<out>: <file>
/// <file> …`, a space in a path written `\ `).
pub fn dep_info_files(text: &str) -> Vec<String> {
    let Some(rule) = text.lines().find(|l| !l.trim().is_empty() && !l.starts_with('#')) else {
        return Vec::new();
    };
    let Some((_, deps)) = rule.split_once(": ") else { return Vec::new() };
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = deps.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(' ') => cur.push(' '),
                Some(n) => {
                    cur.push('\\');
                    cur.push(n);
                }
                None => cur.push('\\'),
            },
            ' ' => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `dep`, a path in a dep-info file, relative to the repository `root`
/// (`/`-separated): as written when relative (rustc runs at the workspace
/// root), else with `root` (or its canonical form) stripped.
fn relative(root: &Path, canonical: Option<&Path>, dep: &str) -> Option<String> {
    let p = Path::new(dep);
    let rel = if p.is_absolute() {
        p.strip_prefix(root).ok().or_else(|| canonical.and_then(|c| p.strip_prefix(c).ok()))?
    } else {
        p
    };
    // rustc writes a `#[path = "../x.rs"]` file as the joined path, `..`
    // and all; a `..` above the root is no file of the repository.
    let mut parts: Vec<&str> = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_str()?),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

fn join(names: &[&str]) -> String {
    names.join("; ")
}

/// The lint's test modules of `repo` checked against rustc's: `stream` is
/// cargo's JSON output of the build whose dep-info is read.
pub fn cross_check(repo: &Repo, stream: &str) -> Result<CrossCheck, String> {
    let units = units(stream)?;
    if units.is_empty() {
        return Err("cargo reported no compiled unit, so rustc's dep-info gives no answer".into());
    }
    let root = repo.root();
    let canonical = root.canonicalize().ok();
    // file → (production units, test units)
    let mut by_file: BTreeMap<String, (Vec<&str>, Vec<&str>)> = BTreeMap::new();
    for u in &units {
        let text = std::fs::read_to_string(&u.dep_info)
            .map_err(|e| format!("cannot read {} ({}): {e}", u.dep_info.display(), u.name))?;
        for dep in dep_info_files(&text) {
            let Some(rel) = relative(root, canonical.as_deref(), &dep) else { continue };
            if !checked_file(&rel) || !repo.is_file(&rel) {
                continue;
            }
            let e = by_file.entry(rel).or_default();
            if u.test { &mut e.1 } else { &mut e.0 }.push(u.name.as_str());
        }
    }
    let rustc: BTreeSet<String> = by_file
        .iter()
        .filter(|(_, (prod, test))| prod.is_empty() && !test.is_empty())
        .map(|(f, _)| f.clone())
        .collect();
    let lint = lint_test_files(repo);
    let none = (Vec::new(), Vec::new());
    let mut violations = Vec::new();
    for f in lint.difference(&rustc) {
        let (prod, _) = by_file.get(f).unwrap_or(&none);
        let why = if prod.is_empty() {
            "no unit compiles it".to_owned()
        } else {
            format!("it is compiled into {}", join(prod))
        };
        violations.push(Violation::new(
            f.as_str(),
            None,
            LINT,
            format!(
                "the lint leaves this file out as a test module, but by rustc's dep-info it is \
                 not test code ({why}): a production file treated as test code. rustc decides \
                 (spec/harness.md §3.2): declare the module in a shape the lint's walk follows"
            ),
        ));
    }
    for f in rustc.difference(&lint) {
        let (_, test) = by_file.get(f).unwrap_or(&none);
        violations.push(Violation::new(
            f.as_str(),
            None,
            LINT,
            format!(
                "by rustc's dep-info this file is test code (only {} compile it), but the lint \
                 checks it as production code: a test file treated as production code. rustc \
                 decides (spec/harness.md §3.2): declare the module in a shape the lint's walk \
                 follows",
                join(test)
            ),
        ));
    }
    for r in repo.files().filter(|f| crate_root(f)) {
        if !by_file.contains_key(r) {
            violations.push(Violation::new(
                r,
                None,
                LINT,
                "the lint walks the modules from this crate root, but no unit cargo compiled \
                 lists it in its dep-info, so rustc gives no answer for its files"
                    .to_owned(),
            ));
        }
    }
    Ok(CrossCheck { units: units.len(), rustc, lint, violations })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dep_info_prerequisites_parse() {
        let d = "/t/deps/x-1.d: crates/x/src/lib.rs crates/x/src/a\\ b.rs /abs/k.rs\n\n\
                 /t/deps/libx-1.rmeta: crates/x/src/lib.rs\n\ncrates/x/src/lib.rs:\n";
        assert_eq!(dep_info_files(d), ["crates/x/src/lib.rs", "crates/x/src/a b.rs", "/abs/k.rs"]);
        assert!(dep_info_files("").is_empty());
        let root = Path::new("/w/slip");
        assert_eq!(
            relative(root, None, "/w/slip/crates/x/src/a.rs").as_deref(),
            Some("crates/x/src/a.rs")
        );
        assert_eq!(
            relative(root, None, "./crates/x/src/a.rs").as_deref(),
            Some("crates/x/src/a.rs")
        );
        assert_eq!(relative(root, None, "/home/.cargo/registry/x.rs"), None);
        // WP-219 FR3 (variants V4 and V6): `#[path = "../…"]` files.
        assert_eq!(
            relative(root, None, "crates/x/examples/../src/e.rs").as_deref(),
            Some("crates/x/src/e.rs")
        );
        assert_eq!(
            relative(root, None, "/w/slip/crates/x/src/a/../c.rs").as_deref(),
            Some("crates/x/src/c.rs")
        );
        assert_eq!(relative(root, None, "../outside.rs"), None);
        assert_eq!(
            relative(root, Some(Path::new("/real/slip")), "/real/slip/crates/x/src/a.rs")
                .as_deref(),
            Some("crates/x/src/a.rs")
        );
    }

    #[test]
    fn a_unit_without_dep_info_fails_closed() {
        let line = r#"{"reason":"compiler-artifact","manifest_path":"/w/crates/x/Cargo.toml","target":{"kind":["lib"],"name":"x"},"profile":{"test":false},"filenames":["/nonexistent/deps/libx-1.rmeta"]}"#;
        let e = units(line).unwrap_err();
        assert!(e.starts_with("no dep-info file beside"), "{e}");
        assert!(e.ends_with("(x: lib `x`)"), "{e}");
        assert!(units("{\"reason\":\"build-finished\",\"success\":true}\n").unwrap().is_empty());
        assert!(units("{not json\n").is_err());
    }
}
