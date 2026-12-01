//! The `kiln-emulation` lint (`spec/harness.md` §3; WP-219, the
//! 2026-11-30 sweep's §4.2): non-test code under `crates/*/src/` that
//! cites a C++ lookup, linkage, overload, definition or template rule, or
//! says Kiln lacks or is mirrored, decides a C++ fact Slip should ask Kiln
//! for. Such a line names the ledger row (`ledger row N`, a row of
//! `docs/requests/kiln-workarounds.md`) that records the workaround, on
//! the line itself or in the comment block it is in or directly under.
//!
//! The sites on `main` when the lint landed are counted per file in
//! `xtask/src/lint/kiln_emulation_baseline.txt` (`<count> <path>`): a file
//! may hold at most that many unledgered sites. The baseline is never
//! raised; a new site needs a ledger row.

use std::collections::{BTreeMap, BTreeSet};

use super::Violation;
use super::real_path::{is_cfg_test, skip_cfg_test_item};
use super::rust_tokens::tokens;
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
/// a test module by its name (`tests.rs`, `*_tests.rs`, under `tests/`).
fn checked_file(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("crates/") else { return false };
    let Some((_, inside)) = rest.split_once('/') else { return false };
    let Some(src) = inside.strip_prefix("src/") else { return false };
    let name = src.rsplit('/').next().unwrap_or(src);
    std::path::Path::new(path).extension().is_some_and(|e| e == "rs")
        && !name.ends_with("tests.rs")
        && !src.split('/').any(|c| c == "tests")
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
    let mut test_lines: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if is_cfg_test(&toks, i) {
            let end = skip_cfg_test_item(&toks, i);
            let last = toks.get(end.saturating_sub(1)).map_or(usize::MAX, |t| t.line);
            test_lines.push((toks[i].line, last));
            i = end;
        } else {
            i += 1;
        }
    }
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

/// `<count> <path>` lines of the baseline.
fn baseline(text: &str) -> BTreeMap<String, usize> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (n, p) = l.trim().split_once(' ')?;
            Some((p.trim().to_owned(), n.parse().ok()?))
        })
        .collect()
}

/// Every unledgered site in `repo`, by file, with no baseline applied.
pub fn all_sites(repo: &Repo) -> BTreeMap<String, Vec<usize>> {
    let rows = repo.read(LEDGER).map_or_else(BTreeSet::new, |t| ledger_rows(&t));
    let mut out = BTreeMap::new();
    for path in repo.files().filter(|f| checked_file(f)) {
        let Some(text) = repo.read(path) else { continue };
        let found = sites(&text, &rows);
        if !found.is_empty() {
            out.insert(path.to_owned(), found);
        }
    }
    out
}

/// `kiln-emulation`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let base = repo.read(BASELINE).map_or_else(BTreeMap::new, |t| baseline(&t));
    let mut out = Vec::new();
    for (path, found) in all_sites(repo) {
        let allowed = base.get(&path).copied().unwrap_or(0);
        let count = found.len();
        if count <= allowed {
            continue;
        }
        for line in found {
            out.push(Violation::new(
                path.clone(),
                Some(line),
                LINT,
                format!(
                    "cites a C++ rule Kiln implements, or says Kiln lacks or is mirrored, with \
                     no `ledger row N` of {LEDGER} on the line or in its comment block \
                     ({count} such sites in the file, {allowed} in {BASELINE}); ask Kiln, or \
                     ledger it"
                ),
            ));
        }
    }
    out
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
        assert!(!checked_file("crates/slip_digest/src/expr_profile_tests.rs"));
        assert!(!checked_file("crates/slip_digest/tests/a.rs"));
        assert!(checked_file("crates/slip_digest/src/keys.rs"));
    }

    #[test]
    fn rows_and_baseline_parse() {
        assert_eq!(ledger_rows("| # | x |\n|---|\n| 11 | a |\n| 63 | b |\n"), rows());
        assert_eq!(named_rows("ledger rows 63, 64 and 70; ledger row 11"), [63, 64, 70, 11]);
        let b = baseline("# comment\n3 crates/a/src/x.rs\n");
        assert_eq!(b.get("crates/a/src/x.rs"), Some(&3));
    }
}
