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

/// Whether `path` is a `.rs` file under `crates/<crate>/src/` that is not
/// under a `tests/` directory. A file a `#[cfg(test)]` module declaration
/// makes a module of is left out as well ([`test_module_files`]), whatever
/// its name.
fn checked_file(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("crates/") else { return false };
    let Some((_, inside)) = rest.split_once('/') else { return false };
    let Some(src) = inside.strip_prefix("src/") else { return false };
    std::path::Path::new(path).extension().is_some_and(|e| e == "rs")
        && !src.split('/').any(|c| c == "tests")
}

/// The token ranges `#[cfg(test)]` items cover in `toks`.
fn cfg_test_ranges(toks: &[Token<'_>]) -> Vec<(usize, usize)> {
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

/// The `#[path = "..."]` value on the attribute lines of the module
/// declaration on 0-based line `at` of `lines`: the line itself, before
/// `mod`, and the lines directly above it that start with `#[`.
fn path_attribute(lines: &[&str], at: usize) -> Option<String> {
    let mut texts: Vec<&str> = Vec::new();
    if let Some(l) = lines.get(at) {
        texts.push(l.split(" mod ").next().unwrap_or(l));
    }
    let mut i = at;
    while i > 0 && lines[i - 1].trim_start().starts_with("#[") {
        i -= 1;
        texts.push(lines[i]);
    }
    texts.iter().find_map(|t| {
        let after = t.split("#[path").nth(1)?;
        let value = after.split('"').nth(1)?;
        Some(value.to_owned())
    })
}

/// The files that the file-level `mod <name>;` declarations of `path`
/// make modules of (only those inside a `#[cfg(test)]` item when
/// `only_test`), among `files`: a `#[path = "..."]` value relative to
/// `path`'s directory, else `<name>.rs` or `<name>/mod.rs` in the
/// directory of `path`'s module (`path`'s own directory for `lib.rs`,
/// `main.rs` and `mod.rs`). A declaration inside an inline module is
/// resolved as if it were at file level.
fn declared_modules(
    path: &str,
    text: &str,
    only_test: bool,
    files: &BTreeSet<&str>,
) -> Vec<String> {
    let Some((dir, file)) = path.rsplit_once('/') else { return Vec::new() };
    let Some(stem) = file.strip_suffix(".rs") else { return Vec::new() };
    let base = if matches!(stem, "lib" | "main" | "mod") {
        dir.to_owned()
    } else {
        format!("{dir}/{stem}")
    };
    let toks = tokens(text);
    let tests = cfg_test_ranges(&toks);
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (j, w) in toks.windows(3).enumerate() {
        if w[0].text != "mod" || w[2].text != ";" {
            continue;
        }
        if only_test && !tests.iter().any(|&(a, b)| (a..b).contains(&j)) {
            continue;
        }
        let name = w[1].text;
        let found = match path_attribute(&lines, w[0].line - 1) {
            Some(p) => Some(normalize(&format!("{dir}/{p}"))),
            None => [format!("{base}/{name}.rs"), format!("{base}/{name}/mod.rs")]
                .into_iter()
                .find(|c| files.contains(c.as_str())),
        };
        out.extend(found.filter(|f| files.contains(f.as_str())));
    }
    out
}

/// The files of `texts` that are test modules: made modules of by a
/// `#[cfg(test)] mod <name>;` declaration in another file of `texts`, or
/// by any `mod <name>;` declaration in such a file.
fn test_module_files(texts: &BTreeMap<String, String>) -> BTreeSet<String> {
    let files: BTreeSet<&str> = texts.keys().map(String::as_str).collect();
    let mut out: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = Vec::new();
    for (path, text) in texts {
        todo.extend(declared_modules(path, text, true, &files));
    }
    while let Some(f) = todo.pop() {
        if out.insert(f.clone())
            && let Some(text) = texts.get(&f)
        {
            todo.extend(declared_modules(&f, text, false, &files));
        }
    }
    out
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
/// pattern and name no row of `rows`.
pub fn sites(text: &str, rows: &BTreeSet<u32>) -> Vec<usize> {
    let toks = tokens(text);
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

/// The checked files of `repo` with their text, test modules left out.
fn checked_texts(repo: &Repo) -> BTreeMap<String, String> {
    let mut texts: BTreeMap<String, String> = repo
        .files()
        .filter(|f| checked_file(f))
        .filter_map(|f| Some((f.to_owned(), repo.read(f)?)))
        .collect();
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
        assert!(!checked_file("crates/slip_digest/src/tests/a.rs"));
        assert!(checked_file("crates/slip_digest/src/keys.rs"));
        // WP-219 FR1 (N2): a file is a test module by its declaration, not
        // its name, so a production file named `*tests.rs` is checked.
        assert!(checked_file("crates/slip_digest/src/expr_profile_tests.rs"));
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
                "mod keys;\nmod prod_tests;\n#[cfg(test)]\nmod wp_tests;\n\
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
}
