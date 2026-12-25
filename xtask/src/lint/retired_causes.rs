//! The `retired-causes` lint (`spec/harness.md` §3, WP-231 re-check c N1):
//! a digest cause deleted from the code is not named where the repository
//! describes what it does today.
//!
//! A deleted cause left in a spec, a ledger row or a request reads as a
//! guard that still fails closed, which is an over-claim. The lint holds
//! [`RETIRED`], the causes deleted from the code, against every listed file
//! under `spec/`, `docs/` and `crates/*/src/`, except the dated records of
//! past rounds (`spec/landed/`, `docs/wp/`, `docs/design/notes/`), where a
//! retired cause is named as history. Tests (`crates/*/tests/`) are not
//! held: a fixture may say what it was before. Reviving a cause means
//! taking it off the list.
//!
//! The cause strings are spelled only here and in the lint's tests, neither
//! of which the lint reads.

use super::Violation;
use crate::repo::Repo;

const LINT: &str = "retired-causes";

/// One cause deleted from the code.
struct Retired {
    /// The cause string, as `Cause::Unsupported` carried it.
    cause: &'static str,
    /// The package that deleted it, and what took its place.
    by: &'static str,
}

/// The causes deleted from the code.
const RETIRED: &[Retired] = &[
    Retired {
        cause: "kiln/alias-ctad-deducibility",
        by: "WP-231 merge round (G1 deleted: Kiln WP-4189's rows)",
    },
    Retired {
        cause: "kiln/alias-guide-explicit-spec-rows",
        by: "WP-231 fix round 1 (design 231r G1: `kiln/alias-ctad-deducibility`)",
    },
    Retired {
        cause: "kiln/placeholder-constraint-spec-rows",
        by: "WP-231 (Kiln's rows and `kiln/spec-row-miss`)",
    },
    Retired {
        cause: "kiln/template-head-spec-rows",
        by: "WP-231 (Kiln's rows and `kiln/spec-row-miss`)",
    },
    Retired {
        cause: "kiln/var-template-ctad-undeduced",
        by: "WP-784 (Kiln WP-3912 types the reference; an undeduced placeholder is written as one)",
    },
    Retired { cause: "kiln/new-ctad-undeduced", by: "WP-784 (Kiln WP-3880)" },
];

/// The dated records, where a retired cause is history.
const RECORDS: &[&str] = &["spec/landed/", "docs/wp/", "docs/design/notes/"];

/// Whether the lint reads `rel`.
fn held(rel: &str) -> bool {
    if RECORDS.iter().any(|r| rel.starts_with(r)) {
        return false;
    }
    if rel.starts_with("spec/") || rel.starts_with("docs/") {
        return true;
    }
    // `crates/<crate>/src/…`
    rel.strip_prefix("crates/")
        .and_then(|r| r.split_once('/'))
        .is_some_and(|(_, r)| r.starts_with("src/"))
}

/// `retired-causes`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for rel in repo.files().filter(|f| held(f)) {
        let Some(text) = repo.read(rel) else { continue };
        for (i, line) in text.lines().enumerate() {
            for r in RETIRED.iter().filter(|r| line.contains(r.cause)) {
                out.push(Violation::new(
                    rel,
                    Some(i + 1),
                    LINT,
                    format!("names `{}`, a cause retired by {}", r.cause, r.by),
                ));
            }
        }
    }
    out
}
