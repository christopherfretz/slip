//! The `kiln-emulation` lint (`spec/harness.md` §3; WP-219, the
//! 2026-11-30 sweep's §4.2): non-test code under `crates/*/src/` that
//! cites a C++ lookup, linkage, overload, definition or template rule, or
//! says Kiln lacks or is mirrored, decides a C++ fact Slip should ask Kiln
//! for. Such a line names the ledger row (`ledger row N`, a row of
//! `docs/requests/kiln-workarounds.md`) that records the workaround, on
//! the line itself or in the comment block it is in or directly under.
//!
//! The sites on `main` when the lint landed are listed one per line in
//! `xtask/src/lint/kiln_emulation_baseline.txt` (`<path>: <the site's
//! line, trimmed>`). The baseline is a ratchet (WP-219 fix round 1): a
//! site it does not list is a violation, and so is an entry that lists no
//! site (the site went away: lower the baseline) or names a file the lint
//! does not check. `cargo xtask lint --kiln-emulation-baseline` prints the
//! baseline the tree derives.
//!
//! Which files are test modules is rustc's answer (WP-219 fix round 3):
//! [`test_module_files`] is a fast path, and the gate's `release` step
//! checks it against rustc's dep-info ([`super::rustc_test_files`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::Violation;
use super::real_path::{is_cfg_test, skip_cfg_test_item};
use super::rust_tokens::{Token, tokens};
use crate::repo::Repo;

const LINT: &str = "kiln-emulation";

/// The ledger whose row numbers allow a site.
pub const LEDGER: &str = "docs/requests/kiln-workarounds.md";

/// The per-file counts of the sites that were there when the lint landed.
pub const BASELINE: &str = "xtask/src/lint/kiln_emulation_baseline.txt";

/// What a site holds: a standard citation of a rule Kiln implements, or
/// a comment that says Slip has its own copy.
pub const PATTERNS: &[&str] = &[
    "[basic.lookup",
    "[namespace.",
    "[over.",
    "[basic.link",
    "[basic.def",
    "[class.member.lookup",
    "[temp.",
    "Kiln has no",
    "mirrors `Sema::",
];

/// Whether `path` is a `.rs` file under `crates/<crate>/src/`. A file only
/// `#[cfg(test)]` code makes a module of is left out ([`test_module_files`]),
/// whatever its name or directory: a file under a `tests/` directory that
/// production code reaches is production code (WP-219 fix round 3, ruling
/// (f)).
pub(super) fn checked_file(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("crates/") else { return false };
    let Some((_, inside)) = rest.split_once('/') else { return false };
    inside.starts_with("src/") && std::path::Path::new(path).extension().is_some_and(|e| e == "rs")
}

/// Whether `path` is a crate root Cargo finds by itself: `src/lib.rs`,
/// `src/main.rs`, `src/bin/<name>.rs` or `src/bin/<name>/main.rs` of a
/// crate under `crates/`.
pub(super) fn crate_root(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("crates/") else { return false };
    let Some((_, inside)) = rest.split_once('/') else { return false };
    match inside.strip_prefix("src/") {
        Some("lib.rs" | "main.rs") => true,
        Some(src) => src.strip_prefix("bin/").is_some_and(|b| {
            b.strip_suffix(".rs").is_some_and(|n| !n.contains('/'))
                || b.strip_suffix("/main.rs").is_some_and(|n| !n.contains('/'))
        }),
        None => false,
    }
}

/// Whether the inner attributes `toks` starts with hold `#![cfg(test)]`:
/// the whole file is then test code (rustc reads the file in every build,
/// so its dep-info lists it, but compiles nothing of it outside `--test`).
fn inner_cfg_test(toks: &[Token<'_>]) -> bool {
    const ATTR: [&str; 8] = ["#", "!", "[", "cfg", "(", "test", ")", "]"];
    let mut i = 0;
    while toks.get(i).is_some_and(|t| t.text == "#")
        && toks.get(i + 1).is_some_and(|t| t.text == "!")
        && toks.get(i + 2).is_some_and(|t| t.text == "[")
    {
        if toks.get(i..i + ATTR.len()).is_some_and(|s| s.iter().zip(ATTR).all(|(t, w)| t.text == w))
        {
            return true;
        }
        let mut depth = 0usize;
        let mut k = i + 2;
        while let Some(t) = toks.get(k) {
            k += 1;
            match t.text {
                "[" => depth += 1,
                "]" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
        i = k;
    }
    false
}

/// The token ranges `#[cfg(test)]` items cover in `toks` (all of them under
/// an inner `#![cfg(test)]`).
fn cfg_test_ranges(toks: &[Token<'_>]) -> Vec<(usize, usize)> {
    if inner_cfg_test(toks) {
        return vec![(0, toks.len())];
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if is_cfg_test(toks, i) {
            let end = skip_cfg_test_item(toks, i);
            out.push((i, end));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// `a/b/../c/./d` as `a/c/d`.
fn normalize(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for c in path.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out.join("/")
}

/// The string literal that starts (after white space) at byte `at` of
/// `src`: `"..."` or a raw `r#"..."#`, without escapes.
fn literal_at(src: &str, at: usize) -> Option<String> {
    let s = src.get(at..)?.trim_start();
    let s = s.strip_prefix('r').map_or(s, |r| r.trim_start_matches('#'));
    let s = s.strip_prefix('"')?;
    Some(s.split('"').next()?.to_owned())
}

/// The byte offset of `tok` in `src` (`tok.text` is a slice of `src`).
fn offset(src: &str, tok: &Token<'_>) -> usize {
    tok.text.as_ptr() as usize - src.as_ptr() as usize
}

/// What the outer attributes and visibility before the `mod` at `toks[j]`
/// say: the value of a `#[path = "..."]`, if any (a doc comment between
/// the attributes and `mod` is not a token, so it does not hide one).
fn mod_path(src: &str, toks: &[Token<'_>], j: usize) -> Option<String> {
    let mut k = j;
    let mut path = None;
    while k > 0 {
        let prev = toks[k - 1].text;
        if prev == "pub" || prev == "unsafe" {
            k -= 1;
        } else if prev == ")" || prev == "]" {
            let open = if prev == ")" { "(" } else { "[" };
            let mut depth = 0usize;
            let mut m = k - 1;
            loop {
                if toks[m].text == prev {
                    depth += 1;
                } else if toks[m].text == open {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                if m == 0 {
                    return path;
                }
                m -= 1;
            }
            if open == "(" {
                // `pub(crate)`, `pub(in path)`.
                if m == 0 || toks[m - 1].text != "pub" {
                    return path;
                }
                k = m - 1;
            } else {
                if m == 0 || toks[m - 1].text != "#" {
                    return path;
                }
                if toks.get(m + 1).is_some_and(|t| t.text == "path")
                    && let Some(eq) = toks.get(m + 2).filter(|t| t.text == "=")
                {
                    path = literal_at(src, offset(src, eq) + 1);
                }
                k = m - 1;
            }
        } else {
            break;
        }
    }
    path
}

/// One `mod <name>;` declaration: the file it makes a module of (among
/// the files given), whether a `#[path]` attribute names that file, and
/// whether the declaration is inside a `#[cfg(test)]` item.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModDecl {
    file: String,
    by_path: bool,
    test: bool,
}

/// The `mod <name>;` declarations of `path` (its text `text`) that name a
/// file of `files`, resolved as rustc does. `owns_dir` says whether `path`
/// is mod-rs-like (a crate root, a `mod.rs`, or a file a `#[path]`
/// attribute loaded): its modules are then in its own directory, else in
/// `<dir>/<stem>/`. A declaration inside an inline `mod m { ... }` resolves
/// in `m`'s directory (or the directory of `m`'s own `#[path]`); a
/// `#[path]` value is relative to the file's directory at file level and
/// to the inline module's directory inside one.
fn declared_modules(
    path: &str,
    text: &str,
    owns_dir: bool,
    files: &BTreeSet<&str>,
) -> Vec<ModDecl> {
    let Some((dir, file)) = path.rsplit_once('/') else { return Vec::new() };
    let Some(stem) = file.strip_suffix(".rs") else { return Vec::new() };
    let top = if owns_dir || stem == "mod" { dir.to_owned() } else { format!("{dir}/{stem}") };
    let toks = tokens(text);
    let tests = cfg_test_ranges(&toks);
    // (the module directory, the directory `#[path]` is relative to, the
    // brace depth the inline module opened at).
    let mut frames: Vec<(String, String, usize)> = vec![(top, dir.to_owned(), usize::MAX)];
    let mut depth = 0usize;
    let mut out = Vec::new();
    let ident = |t: &str| t.bytes().all(|c| c == b'_' || c.is_ascii_alphanumeric());
    for j in 0..toks.len() {
        match toks[j].text {
            "{" => depth += 1,
            "}" => {
                depth = depth.saturating_sub(1);
                if frames.last().is_some_and(|f| f.2 == depth) {
                    frames.pop();
                }
            }
            "mod" => {
                let (Some(name), Some(end)) = (toks.get(j + 1), toks.get(j + 2)) else {
                    continue;
                };
                if !ident(name.text) || !matches!(end.text, ";" | "{") {
                    continue;
                }
                let attr = mod_path(text, &toks, j);
                let (mod_dir, path_dir, _) = frames.last().cloned().unwrap_or_default();
                if end.text == "{" {
                    let inner = match &attr {
                        Some(p) => normalize(&format!("{path_dir}/{p}")),
                        None => format!("{mod_dir}/{}", name.text),
                    };
                    frames.push((inner.clone(), inner, depth));
                    continue;
                }
                let found = match &attr {
                    Some(p) => Some(normalize(&format!("{path_dir}/{p}"))),
                    None => [
                        format!("{mod_dir}/{}.rs", name.text),
                        format!("{mod_dir}/{}/mod.rs", name.text),
                    ]
                    .into_iter()
                    .find(|c| files.contains(c.as_str())),
                };
                if let Some(f) = found.filter(|f| files.contains(f.as_str())) {
                    let in_test = tests.iter().any(|&(a, b)| (a..b).contains(&j));
                    out.push(ModDecl { file: f, by_path: attr.is_some(), test: in_test });
                }
            }
            _ => {}
        }
    }
    out
}

/// The files of `texts` that are test modules: files only test code makes
/// modules of. Starting at the crate roots ([`crate_root`]), a `mod`
/// declaration inside a `#[cfg(test)]` item, or any declaration in a file
/// reached only that way, reaches its file as test code; every other
/// declaration reaches it as production code. A file is a test module when
/// test code reaches it and production code does not, so a file that both
/// a production and a test declaration name is checked. A file nothing
/// reaches is checked too.
fn test_module_files(texts: &BTreeMap<String, String>) -> BTreeSet<String> {
    let files: BTreeSet<&str> = texts.keys().map(String::as_str).collect();
    let mut seen: BTreeSet<(String, bool, bool)> = BTreeSet::new();
    let mut production: BTreeSet<String> = BTreeSet::new();
    let mut by_test: BTreeSet<String> = BTreeSet::new();
    // (file, owns its directory, reached by test code only)
    let mut todo: Vec<(String, bool, bool)> =
        texts.keys().filter(|f| crate_root(f)).map(|f| (f.clone(), true, false)).collect();
    while let Some(item) = todo.pop() {
        if !seen.insert(item.clone()) {
            continue;
        }
        let (f, owns_dir, is_test) = item;
        let Some(text) = texts.get(&f) else { continue };
        for d in declared_modules(&f, text, owns_dir, &files) {
            todo.push((d.file, d.by_path, is_test || d.test));
        }
        if is_test {
            by_test.insert(f);
        } else {
            production.insert(f);
        }
    }
    by_test.difference(&production).cloned().collect()
}

/// The row numbers of the ledger's table (`| N | ...`).
fn ledger_rows(text: &str) -> BTreeSet<u32> {
    text.lines()
        .filter_map(|l| {
            let cell = l.strip_prefix('|')?.split('|').next()?.trim();
            cell.parse().ok()
        })
        .collect()
}

/// Every row number `text` names as `ledger row N` (or `ledger rows N, M
/// and K`).
fn named_rows(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("ledger row") {
        rest = &rest[at + "ledger row".len()..];
        let mut tail = rest.strip_prefix('s').unwrap_or(rest);
        loop {
            tail = tail.trim_start_matches([' ', ',']);
            tail = tail.strip_prefix("and ").unwrap_or(tail);
            let digits = tail.len() - tail.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits == 0 {
                break;
            }
            if let Ok(n) = tail[..digits].parse() {
                out.push(n);
            }
            tail = &tail[digits..];
        }
    }
    out
}

/// Whether line `i` (0-based) of `lines` is a `//` comment.
fn is_comment(lines: &[&str], i: usize) -> bool {
    lines.get(i).is_some_and(|l| l.trim_start().starts_with("//"))
}

/// The lines that may name the ledger row of a site on line `i`: the line,
/// and the comment block it is in (up and down) or, for a line of code,
/// the comment block directly above it.
fn context<'a>(lines: &[&'a str], i: usize) -> Vec<&'a str> {
    let mut lo = i;
    while lo > 0 && is_comment(lines, lo - 1) {
        lo -= 1;
    }
    let mut hi = i;
    if is_comment(lines, i) {
        while is_comment(lines, hi + 1) {
            hi += 1;
        }
    }
    lines[lo..=hi].to_vec()
}

/// The 1-based lines outside `#[cfg(test)]` items of `text` that hold a
/// pattern and name no row of `rows` (none under an inner `#![cfg(test)]`).
pub fn sites(text: &str, rows: &BTreeSet<u32>) -> Vec<usize> {
    let toks = tokens(text);
    if inner_cfg_test(&toks) {
        return Vec::new();
    }
    let test_lines: Vec<(usize, usize)> = cfg_test_ranges(&toks)
        .into_iter()
        .map(|(a, end)| {
            (toks[a].line, toks.get(end.saturating_sub(1)).map_or(usize::MAX, |t| t.line))
        })
        .collect();
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        if !PATTERNS.iter().any(|p| line.contains(p)) {
            continue;
        }
        if test_lines.iter().any(|&(a, b)| (a..=b).contains(&n)) {
            continue;
        }
        let ledgered =
            context(&lines, i).iter().flat_map(|l| named_rows(l)).any(|r| rows.contains(&r));
        if !ledgered {
            out.push(n);
        }
    }
    out
}

/// One entry of the baseline: the file, the site's line trimmed, and the
/// entry's 1-based line in the baseline.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: String,
    site: String,
    at: usize,
}

/// The `<path>: <site>` lines of the baseline (`#` starts a comment).
fn baseline(text: &str) -> Vec<Entry> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|(i, l)| {
            let (p, site) = l.split_once(": ")?;
            Some(Entry { path: p.trim().to_owned(), site: site.trim().to_owned(), at: i + 1 })
        })
        .collect()
}

/// The `.rs` files under `crates/*/src/` of `repo`, with their text.
fn crate_texts(repo: &Repo) -> BTreeMap<String, String> {
    repo.files()
        .filter(|f| checked_file(f))
        .filter_map(|f| Some((f.to_owned(), repo.read(f)?)))
        .collect()
}

/// The files of `repo` the lint leaves out as test modules: its fast path,
/// which the gate checks against rustc's dep-info
/// ([`super::rustc_test_files`]).
pub(super) fn lint_test_files(repo: &Repo) -> BTreeSet<String> {
    test_module_files(&crate_texts(repo))
}

/// The checked files of `repo` with their text, test modules left out.
fn checked_texts(repo: &Repo) -> BTreeMap<String, String> {
    let mut texts = crate_texts(repo);
    for f in test_module_files(&texts) {
        texts.remove(&f);
    }
    texts
}

/// Every unledgered site of `texts`, by file, each as its 1-based line and
/// the line's text trimmed, with no baseline applied.
fn sites_of(
    texts: &BTreeMap<String, String>,
    rows: &BTreeSet<u32>,
) -> BTreeMap<String, Vec<(usize, String)>> {
    let mut out = BTreeMap::new();
    for (path, text) in texts {
        let lines: Vec<&str> = text.lines().collect();
        let found: Vec<(usize, String)> = sites(text, rows)
            .into_iter()
            .map(|n| (n, lines.get(n - 1).map_or("", |l| l.trim()).to_owned()))
            .collect();
        if !found.is_empty() {
            out.insert(path.clone(), found);
        }
    }
    out
}

/// The baseline `repo`'s tree derives: one `<path>: <site>` line per
/// unledgered site, by path and line, under the file's header.
pub fn derived_baseline(repo: &Repo) -> String {
    let rows = repo.read(LEDGER).map_or_else(BTreeSet::new, |t| ledger_rows(&t));
    let mut out = String::from(HEADER);
    for (path, found) in sites_of(&checked_texts(repo), &rows) {
        for (_, site) in found {
            let _ = writeln!(out, "{path}: {site}");
        }
    }
    out
}

/// The comment the baseline starts with.
const HEADER: &str = "\
# kiln-emulation (spec/harness.md §3.2): the unledgered sites, one per line as
# `<path>: <the site's line, trimmed>`, when the lint landed (WP-219). A ratchet:
# when a site goes away its line goes with it; never add one. Re-derive with
# `cargo xtask lint --kiln-emulation-baseline`.
";

/// `kiln-emulation` over the sites `found` (by checked file) against
/// `base`: every site the baseline does not list, every entry that lists
/// no site of its file, and every entry whose file is not in `checked`.
fn judge(
    found: &BTreeMap<String, Vec<(usize, String)>>,
    checked: &BTreeSet<&str>,
    base: &[Entry],
) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut listed: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
    for e in base {
        if checked.contains(e.path.as_str()) {
            listed.entry(e.path.as_str()).or_default().push(e);
        } else {
            out.push(Violation::new(
                BASELINE,
                Some(e.at),
                LINT,
                format!(
                    "names {}, which is not a file the lint checks (it no longer exists, or is \
                     a test module or outside crates/*/src/); remove the line",
                    e.path
                ),
            ));
        }
    }
    let none = Vec::new();
    for path in
        found.keys().map(String::as_str).chain(listed.keys().copied()).collect::<BTreeSet<_>>()
    {
        let sites = found.get(path).unwrap_or(&none);
        let mut unmatched: Vec<&Entry> = listed.get(path).cloned().unwrap_or_default();
        let mut new = Vec::new();
        for (line, text) in sites {
            match unmatched.iter().position(|e| &e.site == text) {
                Some(k) => {
                    unmatched.remove(k);
                }
                None => new.push(*line),
            }
        }
        let allowed = listed.get(path).map_or(0, Vec::len);
        for line in new {
            out.push(Violation::new(
                path,
                Some(line),
                LINT,
                format!(
                    "cites a C++ rule Kiln implements, or says Kiln lacks or is mirrored, with \
                     no `ledger row N` of {LEDGER} on the line or in its comment block, and \
                     {BASELINE} does not list it ({} such sites in the file, {allowed} listed); \
                     ask Kiln, or ledger it",
                    sites.len()
                ),
            ));
        }
        let lowered = allowed - unmatched.len();
        for e in unmatched {
            out.push(Violation::new(
                BASELINE,
                Some(e.at),
                LINT,
                format!(
                    "lists `{}`, which is no longer a site of {path}; lower the baseline for \
                     {path} to {lowered} (remove the line)",
                    e.site
                ),
            ));
        }
    }
    out
}

/// `kiln-emulation`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let rows = repo.read(LEDGER).map_or_else(BTreeSet::new, |t| ledger_rows(&t));
    let base = repo.read(BASELINE).map_or_else(Vec::new, |t| baseline(&t));
    let texts = checked_texts(repo);
    let checked: BTreeSet<&str> = texts.keys().map(String::as_str).collect();
    judge(&sites_of(&texts, &rows), &checked, &base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> BTreeSet<u32> {
        [11, 63].into_iter().collect()
    }

    #[test]
    fn a_citation_needs_a_ledger_row() {
        let text = "/// Decides [basic.link]/3 itself.\nfn f() {}\n";
        assert_eq!(sites(text, &rows()), [1]);
        let text = "/// Decides [basic.link]/3 itself.\n/// See ledger row 63.\nfn f() {}\n";
        assert!(sites(text, &rows()).is_empty());
        let text = "/// Decides [basic.link]/3 itself (ledger row 99).\nfn f() {}\n";
        assert_eq!(sites(text, &rows()), [1], "row 99 is no row of the ledger");
    }

    #[test]
    fn code_takes_the_comment_block_above() {
        let text = "// ledger rows 11 and 63\nlet x = \"[temp.res]\";\n";
        assert!(sites(text, &rows()).is_empty());
        let text = "// ledger row 63\n\nlet x = \"[temp.res]\";\n";
        assert_eq!(sites(text, &rows()), [3], "a blank line ends the block");
    }

    #[test]
    fn comments_that_say_kiln_lacks_or_is_mirrored() {
        let text = "// Kiln has no query.\n// This mirrors `Sema::f`.\n";
        assert_eq!(sites(text, &rows()), [1, 2]);
    }

    #[test]
    fn test_code_is_not_checked() {
        let text = "#[cfg(test)]\nmod tests {\n    // [over.match]\n}\n// [over.match]\n";
        assert_eq!(sites(text, &rows()), [5]);
        assert!(!checked_file("crates/slip_digest/tests/a.rs"));
        assert!(checked_file("crates/slip_digest/src/keys.rs"));
        // WP-219 FR3, ruling (f): directory names never decide; a file
        // under `src/tests/` is a test module only when only test code
        // reaches it.
        assert!(checked_file("crates/slip_digest/src/tests/a.rs"));
        // WP-219 FR1 (N2): a file is a test module by its declaration, not
        // its name, so a production file named `*tests.rs` is checked.
        assert!(checked_file("crates/slip_digest/src/expr_profile_tests.rs"));
    }

    // WP-219 FR3 (re-check c, OC-1): a file whose inner attributes hold
    // `#![cfg(test)]` is test code throughout: its lines are not sites, and
    // the modules it declares are test modules. Another inner attribute
    // before it does not hide it; `#![cfg(not(test))]` is not it.
    #[test]
    fn an_inner_cfg_test_makes_the_file_test_code() {
        let text = "#![allow(dead_code)]\n#![cfg(test)]\nmod deep;\n// [over.match]\n";
        assert!(sites(text, &rows()).is_empty());
        let text = "#![cfg(not(test))]\n// [over.match]\n";
        assert_eq!(sites(text, &rows()), [2]);
        let t = texts(&[
            ("crates/c/src/lib.rs", "mod helpers;\n"),
            ("crates/c/src/helpers.rs", "#![allow(dead_code)]\n#![cfg(test)]\nmod deep;\n"),
            ("crates/c/src/helpers/deep.rs", "// [over.match]\n"),
        ]);
        assert_eq!(test_modules(&t), ["crates/c/src/helpers/deep.rs"]);
    }

    /// The texts of `files`, as a crate's sources.
    fn texts(files: &[(&str, &str)]) -> BTreeMap<String, String> {
        files.iter().map(|&(p, t)| (p.to_owned(), t.to_owned())).collect()
    }

    // WP-219 FR1 (N2): the files `#[cfg(test)] mod` declarations make
    // modules of are left out, whatever their names (a `#[path]`
    // attribute above or below `#[cfg(test)]`, `<name>.rs` beside
    // `lib.rs`, `<stem>/<name>.rs` beside another file, and the modules
    // such a file declares in turn); a production file named `*tests.rs`
    // is not.
    #[test]
    fn test_modules_are_found_by_their_declarations() {
        let t = texts(&[
            (
                "crates/c/src/lib.rs",
                "mod keys;\nmod walk;\nmod prod_tests;\n#[cfg(test)]\nmod wp_tests;\n\
                 #[cfg(test)]\n#[path = \"x_tests.rs\"]\npub(crate) mod tests;\n",
            ),
            ("crates/c/src/keys.rs", "#[path = \"k_tests.rs\"]\n#[cfg(test)]\nmod tests;\n"),
            ("crates/c/src/walk.rs", "#[cfg(test)] mod late;\n"),
            ("crates/c/src/walk/late.rs", "mod deeper;\n"),
            ("crates/c/src/walk/late/deeper.rs", "// [over.match]\n"),
            ("crates/c/src/prod_tests.rs", "// [over.match]\n"),
            ("crates/c/src/wp_tests.rs", "// [over.match]\n"),
            ("crates/c/src/x_tests.rs", "// [over.match]\n"),
            ("crates/c/src/k_tests.rs", "// [over.match]\n"),
        ]);
        let got = test_module_files(&t);
        let want: BTreeSet<String> = [
            "crates/c/src/wp_tests.rs",
            "crates/c/src/x_tests.rs",
            "crates/c/src/k_tests.rs",
            "crates/c/src/walk/late.rs",
            "crates/c/src/walk/late/deeper.rs",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        assert_eq!(got, want);
        assert_eq!(normalize("crates/c/src/a/../b/./c.rs"), "crates/c/src/b/c.rs");
    }

    /// The sites `found` of one file `crates/a/src/x.rs`.
    fn found(sites: &[(usize, &str)]) -> BTreeMap<String, Vec<(usize, String)>> {
        let v = sites.iter().map(|&(n, t)| (n, t.to_owned())).collect();
        [("crates/a/src/x.rs".to_owned(), v)].into_iter().collect()
    }

    fn checked() -> BTreeSet<&'static str> {
        ["crates/a/src/x.rs"].into_iter().collect()
    }

    fn messages(v: &[Violation]) -> Vec<String> {
        v.iter().map(ToString::to_string).collect()
    }

    // WP-219 FR1 (SF-1): the baseline is a ratchet. A file with fewer sites
    // than the baseline lists is a violation that says how far to lower it
    // (the reviewer's mutant L3: a site removed, the baseline left alone).
    #[test]
    fn a_site_that_went_away_lowers_the_baseline() {
        let base =
            baseline("# c\ncrates/a/src/x.rs: // [over.a]\ncrates/a/src/x.rs: // [temp.b]\n");
        assert!(
            judge(&found(&[(3, "// [over.a]"), (9, "// [temp.b]")]), &checked(), &base).is_empty()
        );
        let v = judge(&found(&[(3, "// [over.a]")]), &checked(), &base);
        assert_eq!(
            messages(&v),
            [format!(
                "{BASELINE}:3: kiln-emulation: lists `// [temp.b]`, which is no longer a site of \
                 crates/a/src/x.rs; lower the baseline for crates/a/src/x.rs to 1 (remove the \
                 line)"
            )]
        );
        // No site left at all.
        let v = judge(&BTreeMap::new(), &checked(), &base);
        assert_eq!(v.len(), 2);
        assert!(
            v[1].message
                .ends_with("lower the baseline for crates/a/src/x.rs to 0 (remove the line)")
        );
    }

    // WP-219 FR1 (SF-1): an entry for a file the lint does not check (it
    // was deleted or renamed) is a violation.
    #[test]
    fn an_entry_for_a_missing_file_is_a_violation() {
        let base = baseline("crates/a/src/gone.rs: // [over.a]\n");
        let v = judge(&BTreeMap::new(), &checked(), &base);
        assert_eq!(
            messages(&v),
            [format!(
                "{BASELINE}:1: kiln-emulation: names crates/a/src/gone.rs, which is not a file \
                 the lint checks (it no longer exists, or is a test module or outside \
                 crates/*/src/); remove the line"
            )]
        );
    }

    // WP-219 FR1 (SF-1): a site the baseline does not list is a violation,
    // also when another site of the file went away, so the count is
    // unchanged (the reviewer's mutant L2), and when the file has more
    // sites than it lists (as before the ratchet).
    #[test]
    fn a_site_the_baseline_does_not_list_is_a_violation() {
        let base = baseline("crates/a/src/x.rs: // [namespace.memdef]\n");
        let v = judge(&found(&[(5, "// Decides [over.match.funcs] itself")]), &checked(), &base);
        let m = messages(&v);
        assert_eq!(m.len(), 2, "{m:#?}");
        assert!(
            m[0].starts_with("crates/a/src/x.rs:5: kiln-emulation: cites a C++ rule"),
            "{m:#?}"
        );
        assert!(m[0].contains("(1 such sites in the file, 1 listed)"), "{m:#?}");
        assert!(m[1].contains("lower the baseline for crates/a/src/x.rs to 0"), "{m:#?}");
        let v = judge(
            &found(&[(2, "// [namespace.memdef]"), (5, "// [namespace.memdef]")]),
            &checked(),
            &base,
        );
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].line, Some(5));
        assert!(v[0].message.contains("(2 such sites in the file, 1 listed)"));
    }

    #[test]
    fn rows_and_baseline_parse() {
        assert_eq!(ledger_rows("| # | x |\n|---|\n| 11 | a |\n| 63 | b |\n"), rows());
        assert_eq!(named_rows("ledger rows 63, 64 and 70; ledger row 11"), [63, 64, 70, 11]);
        let b = baseline("# comment\n\ncrates/a/src/x.rs:   // [over.a]: x  \n");
        assert_eq!(
            b,
            [Entry { path: "crates/a/src/x.rs".into(), site: "// [over.a]: x".into(), at: 3 }]
        );
    }

    /// The violations of the texts `t`, test modules left out, against the
    /// baseline text `base` (no ledger rows).
    fn judge_texts(t: &BTreeMap<String, String>, base: &str) -> Vec<String> {
        let mut t = t.clone();
        for f in test_module_files(&t) {
            t.remove(&f);
        }
        let checked: BTreeSet<&str> = t.keys().map(String::as_str).collect();
        messages(&judge(&sites_of(&t, &BTreeSet::new()), &checked, &baseline(base)))
    }

    /// The test modules of `t`, as a sorted list.
    fn test_modules(t: &BTreeMap<String, String>) -> Vec<String> {
        test_module_files(t).into_iter().collect()
    }

    // WP-219 FR2 (re-check b, Q3; spec/harness.md §3.2): reformatting a
    // site's line changes its trimmed text, so the ratchet reports one new
    // site and one stale entry: the baseline is edited by hand.
    #[test]
    fn a_reformatted_site_is_one_new_site_and_one_stale_entry() {
        let before =
            texts(&[("crates/a/src/x.rs", "fn f() {\n    let v = g(\"[temp.res]\", 1);\n}\n")]);
        let base = "crates/a/src/x.rs: let v = g(\"[temp.res]\", 1);\n";
        assert!(judge_texts(&before, base).is_empty());
        let after = texts(&[(
            "crates/a/src/x.rs",
            "fn f() {\n    let v = g(\n        \"[temp.res]\",\n        1,\n    );\n}\n",
        )]);
        let m = judge_texts(&after, base);
        assert_eq!(m.len(), 2, "{m:#?}");
        assert!(m.iter().any(|v| v.starts_with("crates/a/src/x.rs:3:")), "{m:#?}");
        assert!(m.iter().any(|v| v.contains("lower the baseline")), "{m:#?}");
    }

    // WP-219 FR2 (re-check b, Q3): a site moved to another file is a new
    // site of that file and a stale entry of the old one.
    #[test]
    fn a_site_moved_to_another_file_is_one_new_site_and_one_stale_entry() {
        let t =
            texts(&[("crates/a/src/x.rs", "fn f() {}\n"), ("crates/a/src/y.rs", "// [over.a]\n")]);
        let m = judge_texts(&t, "crates/a/src/x.rs: // [over.a]\n");
        assert_eq!(m.len(), 2, "{m:#?}");
        assert!(m.iter().any(|v| v.starts_with("crates/a/src/y.rs:1:")), "{m:#?}");
        assert!(m.iter().any(|v| v.contains("lower the baseline for crates/a/src/x.rs to 0")));
    }

    // WP-219 FR2 (re-check b, Q3): identical site lines match the baseline
    // as a multiset, and a site inside a macro is a site.
    #[test]
    fn identical_site_lines_match_as_a_multiset() {
        let t = texts(&[(
            "crates/a/src/x.rs",
            "// [over.a]\nfn f() {}\n// [over.a]\nmacro_rules! m { () => { \"[temp.x]\" }; }\n",
        )]);
        let two = "crates/a/src/x.rs: // [over.a]\ncrates/a/src/x.rs: // [over.a]\n";
        let m = judge_texts(
            &t,
            &format!("{two}crates/a/src/x.rs: macro_rules! m {{ () => {{ \"[temp.x]\" }}; }}\n"),
        );
        assert!(m.is_empty(), "{m:#?}");
        let m = judge_texts(&t, "crates/a/src/x.rs: // [over.a]\n");
        assert_eq!(m.len(), 2, "{m:#?}");
    }

    // WP-219 FR2 (re-check b, Q3 note): a `#[path]` with a doc comment
    // between it and `mod`, and one on the declaration's own line, both
    // name the file (the doc comment hid the first before FR2).
    #[test]
    fn a_path_attribute_is_read_across_doc_comments_and_on_one_line() {
        let t = texts(&[
            (
                "crates/c/src/lib.rs",
                "#[cfg(test)]\n#[path = \"a_t.rs\"]\n/// The tests.\nmod t;\n\
                 #[cfg(test)] #[path = \"b_t.rs\"] mod u;\n\
                 #[cfg(test)]\n#[path =\n    r\"c_t.rs\"]\npub(crate) mod v;\n",
            ),
            ("crates/c/src/a_t.rs", "// [over.match]\n"),
            ("crates/c/src/b_t.rs", "// [over.match]\n"),
            ("crates/c/src/c_t.rs", "// [over.match]\n"),
        ]);
        assert_eq!(
            test_modules(&t),
            ["crates/c/src/a_t.rs", "crates/c/src/b_t.rs", "crates/c/src/c_t.rs"]
        );
    }

    // WP-219 FR2 (re-check b, Q3 note): a crate root under `src/bin/` owns
    // its directory, as `main.rs` does. `src/bin/t.rs` is a binary of its
    // own (Cargo finds it), so it is production code even when a root's
    // `#[cfg(test)] mod t;` also names it.
    #[test]
    fn a_bin_root_declares_modules_beside_it() {
        assert!(checked_file("crates/c/src/bin/tool.rs"));
        let t = texts(&[
            ("crates/c/src/bin/tool.rs", "#[cfg(test)]\nmod t;\nfn main() {}\n"),
            ("crates/c/src/bin/t.rs", "// [over.match]\n"),
            ("crates/c/src/bin/other/main.rs", "#[cfg(test)]\nmod u;\nfn main() {}\n"),
            ("crates/c/src/bin/other/u.rs", "// [over.match]\n"),
            ("crates/c/src/bin/tool/t.rs", "// [over.match]\n"),
        ]);
        assert_eq!(test_modules(&t), ["crates/c/src/bin/other/u.rs"]);
    }

    // WP-219 FR2 (re-check b, Q4 a and b; variant): only `#[cfg(test)]`
    // exempts. `mod tests;` with no cfg, `cfg(any(test, ...))`,
    // `cfg(not(test))` and (conservatively) `cfg(all(test, ...))` do not.
    #[test]
    fn only_cfg_test_makes_a_test_module() {
        let t = texts(&[
            (
                "crates/c/src/lib.rs",
                "mod tests;\n#[cfg(any(test, feature = \"x\"))]\nmod helpers;\n\
                 #[cfg(not(test))]\nmod real;\n#[cfg(all(test, feature = \"x\"))]\nmod both;\n",
            ),
            ("crates/c/src/tests.rs", "// [over.match]\n"),
            ("crates/c/src/helpers.rs", "// [over.match]\n"),
            ("crates/c/src/real.rs", "// [over.match]\n"),
            ("crates/c/src/both.rs", "// [over.match]\n"),
        ]);
        assert!(test_modules(&t).is_empty(), "{:?}", test_modules(&t));
    }

    // WP-219 FR2 (SF-1, re-check b Q4 c): a file that a production `mod`
    // and a `#[cfg(test)] #[path]` declaration both name is production code:
    // it is checked.
    #[test]
    fn a_file_production_code_also_declares_is_checked() {
        let t = texts(&[
            (
                "crates/c/src/lib.rs",
                "mod keys;\n#[cfg(test)]\n#[path = \"keys.rs\"]\nmod keys_again;\n",
            ),
            ("crates/c/src/keys.rs", "// Decides [over.match.funcs] itself\n"),
        ]);
        assert!(test_modules(&t).is_empty());
        let m = judge_texts(&t, "");
        assert_eq!(m.len(), 1, "a production file must be checked: {m:#?}");
        // The test declaration first, and a production one under another cfg.
        let t = texts(&[
            (
                "crates/c/src/lib.rs",
                "#[cfg(test)]\n#[path = \"keys.rs\"]\nmod keys_again;\n\
                 #[cfg(feature = \"x\")]\nmod keys;\n",
            ),
            ("crates/c/src/keys.rs", "// Decides [over.match.funcs] itself\n"),
        ]);
        assert!(test_modules(&t).is_empty());
    }

    // WP-219 FR2 (SF-1 variant): `cfg(all(test, ...))` on the second
    // declaration of a production file leaves it checked too.
    #[test]
    fn a_file_declared_under_cfg_all_test_and_by_production_is_checked() {
        let t = texts(&[
            (
                "crates/c/src/lib.rs",
                "mod keys;\n#[cfg(all(test, feature = \"x\"))]\n#[path = \"keys.rs\"]\n\
                 mod keys_again;\n",
            ),
            ("crates/c/src/keys.rs", "// Decides [over.match.funcs] itself\n"),
        ]);
        assert_eq!(judge_texts(&t, "").len(), 1);
    }

    // WP-219 FR2 (SF-1 variant): a test module's own submodule that a
    // production `mod` also names is checked, while one only the test
    // module names is not.
    #[test]
    fn a_test_modules_submodule_production_also_declares_is_checked() {
        let t = texts(&[
            ("crates/c/src/lib.rs", "mod shared;\n#[cfg(test)]\nmod t;\n"),
            ("crates/c/src/t.rs", "#[path = \"shared.rs\"]\nmod shared;\nmod only;\n"),
            ("crates/c/src/shared.rs", "// [over.match]\n"),
            ("crates/c/src/t/only.rs", "// [over.match]\n"),
        ]);
        assert_eq!(test_modules(&t), ["crates/c/src/t.rs", "crates/c/src/t/only.rs"]);
    }

    // WP-219 FR2 (SF-1, re-check b Q4 d): a `mod` inside an inline module
    // resolves in that module's directory (rustc reads
    // `src/keys/tests/helpers.rs`), not as if it were at file level, so the
    // production `src/keys/helpers.rs` is checked.
    #[test]
    fn a_mod_in_an_inline_module_resolves_in_its_directory() {
        let t = texts(&[
            ("crates/c/src/lib.rs", "mod keys;\n"),
            (
                "crates/c/src/keys.rs",
                "mod helpers;\n#[cfg(test)]\nmod tests {\n    mod helpers;\n}\n",
            ),
            ("crates/c/src/keys/helpers.rs", "// Decides [over.match.funcs] itself\n"),
            ("crates/c/src/keys/tests/helpers.rs", "// test helpers\n"),
        ]);
        let m = judge_texts(&t, "");
        assert_eq!(m.len(), 1, "a production file must be checked: {m:#?}");
        assert!(m[0].starts_with("crates/c/src/keys/helpers.rs:1:"), "{m:#?}");
        // Without the production declaration, `keys/helpers.rs` is an
        // orphan, still checked; the test one is under `tests/`.
        let t = texts(&[
            ("crates/c/src/lib.rs", "mod keys;\n"),
            ("crates/c/src/keys.rs", "#[cfg(test)]\nmod tests {\n    mod helpers;\n}\n"),
            ("crates/c/src/keys/helpers.rs", "// Decides [over.match.funcs] itself\n"),
        ]);
        assert!(test_modules(&t).is_empty());
    }

    // WP-219 FR2 (SF-1 variants): inline modules nested two deep, and a
    // `#[path]` on an inline test module (relative to the file's directory
    // at file level) and on a declaration inside one (relative to the
    // inline module's directory).
    #[test]
    fn inline_modules_nest_and_take_their_path_attributes() {
        let t = texts(&[
            (
                "crates/c/src/lib.rs",
                "mod keys;\nmod outer {\n    mod h;\n    #[cfg(test)]\n    mod inner {\n        \
                 mod h;\n    }\n}\n",
            ),
            (
                "crates/c/src/keys.rs",
                "mod helpers;\nmod h;\n#[cfg(test)]\n#[path = \"fixtures\"]\nmod tests {\n    \
                 mod helpers;\n}\n#[cfg(test)]\nmod t {\n    #[path = \"h.rs\"]\n    mod h;\n}\n",
            ),
            ("crates/c/src/outer/h.rs", "// [over.match]\n"),
            ("crates/c/src/outer/inner/h.rs", "// [over.match]\n"),
            ("crates/c/src/keys/helpers.rs", "// [over.match]\n"),
            ("crates/c/src/keys/h.rs", "// [over.match]\n"),
            ("crates/c/src/fixtures/helpers.rs", "// [over.match]\n"),
            ("crates/c/src/keys/t/h.rs", "// [over.match]\n"),
        ]);
        assert_eq!(
            test_modules(&t),
            [
                "crates/c/src/fixtures/helpers.rs",
                "crates/c/src/keys/t/h.rs",
                "crates/c/src/outer/inner/h.rs",
            ]
        );
    }

    // WP-219 FR2 (re-check b, Q3 and Q4 on the real tree): the derived
    // baseline is deterministic and is the committed one, and the tree's
    // `#[cfg(test)]` modules are still found.
    #[test]
    fn the_committed_baseline_is_the_one_the_tree_derives() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let repo = Repo::open(&root).expect("repo");
        let a = derived_baseline(&repo);
        assert_eq!(a, derived_baseline(&repo));
        assert_eq!(a, repo.read(BASELINE).expect("baseline"), "derived differs from committed");
        let texts: BTreeMap<String, String> = repo
            .files()
            .filter(|f| checked_file(f))
            .filter_map(|f| Some((f.to_owned(), repo.read(f)?)))
            .collect();
        assert!(!test_module_files(&texts).is_empty());
    }
}
