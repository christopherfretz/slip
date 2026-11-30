//! Lints that keep the gate's inputs what the gate reads (`docs/ci.md`,
//! `docs/wp/WP-213.md` fix round 2).

use super::Violation;
use crate::repo::Repo;
use std::collections::BTreeMap;
use std::path::Path;

/// `ascii-paths`: every tracked path is ASCII (WP-213 fix round 3, WC2).
/// A case-insensitive file system folds Unicode case and normalization
/// (`\u{17f}` long s is `s`, `\u{212a}` Kelvin sign is `k`, a decomposed
/// letter is its composed one), which the gate's matching and
/// `case-collisions` do not; the gate takes such a path for a gate file.
pub fn ascii_paths(repo: &Repo) -> Vec<Violation> {
    repo.files()
        .chain(repo.gitlinks())
        .filter(|p| !p.is_ascii())
        .map(|p| {
            Violation::new(
                p,
                None,
                "ascii-paths",
                format!(
                    "`{}` is not ASCII; a case-insensitive file system may fold it into another \
                     path",
                    p.escape_default()
                ),
            )
        })
        .collect()
}

/// `case-collisions`: no two tracked paths, or directories of them, that
/// are equal with ASCII case folded. On a case-insensitive checkout (the
/// development host's workspace volume is one) they are one path, so a
/// tracked `.CARGO/config` would be read as `.cargo/config` while git
/// reports it under a name no gate-file pattern names. A path that is not
/// ASCII cannot be folded here and is reported as colliding (fail closed;
/// `ascii-paths` refuses it too).
pub fn case_collisions(repo: &Repo) -> Vec<Violation> {
    // Every path and every directory above one, by its folded spelling.
    let mut spellings: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut out = Vec::new();
    for path in repo.files().chain(repo.gitlinks()) {
        if !path.is_ascii() {
            out.push(Violation::new(
                path,
                None,
                "case-collisions",
                format!(
                    "`{}` is not ASCII, so it may be one path with another on a \
                     case-insensitive file system",
                    path.escape_default()
                ),
            ));
            continue;
        }
        let mut at = 0;
        loop {
            let end = path[at..].find('/').map_or(path.len(), |i| at + i);
            let prefix = &path[..end];
            let names = spellings.entry(prefix.to_ascii_lowercase()).or_default();
            if !names.iter().any(|n| n == prefix) {
                names.push(prefix.to_owned());
            }
            if end == path.len() {
                break;
            }
            at = end + 1;
        }
    }
    for names in spellings.values_mut().filter(|n| n.len() > 1) {
        names.sort();
        let (first, rest) = names.split_first().expect("more than one name");
        for other in rest {
            out.push(Violation::new(
                other.clone(),
                None,
                "case-collisions",
                format!("`{other}` and `{first}` are one path on a case-insensitive file system"),
            ));
        }
    }
    out
}

/// `ci-env`: no `.rs` file under `crates/` names the environment of the
/// Actions runner: a string `"CI"`, or one starting `"GITHUB_"` or
/// `"RUNNER_"`. Code under test that behaved differently there would make
/// the runner's verdict differ from the local one; the gate's own switch is
/// `SLIP_CI`, which the jobs set and a test may read (`docs/ci.md`).
pub fn ci_env(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    let rust = |f: &&str| Path::new(f).extension().is_some_and(|e| e.eq_ignore_ascii_case("rs"));
    for path in repo.files().filter(|f| f.starts_with("crates/")).filter(rust) {
        let Some(text) = repo.read(path) else { continue };
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or(line);
            let hit =
                code.contains("\"CI\"") || code.contains("\"GITHUB_") || code.contains("\"RUNNER_");
            if hit {
                out.push(Violation::new(
                    path,
                    Some(i + 1),
                    "ci-env",
                    "names the Actions runner's environment (`CI`, `GITHUB_*`, `RUNNER_*`); \
                     code under test reads `SLIP_CI` only",
                ));
            }
        }
    }
    out
}

/// `tool-guards`: a test that skips for want of an installed tool does so
/// through `xtask/src/tools.rs` (`spec/harness.md` §1 principle 3), whose
/// rule honours `SLIP_REQUIRE_ALL` and `SLIP_CI`. Outside that file and its
/// tests (`xtask/tests/tools.rs`), the lint module and its tests, no `.rs` file under `crates/` or `xtask/`:
/// names either variable by a string (the constants `tools::CI` and
/// `tools::REQUIRE_ALL` are the names); reads one in place (`var_os(`,
/// `env::var(`, `vars(`, `vars_os(` on a line naming `CI` or
/// `REQUIRE_ALL` outside a string; `tools::on(` too outside `xtask/src/`); looks a tool up
/// with `which` or `command -v`; or tests a `--version` probe in place
/// (`.is_ok()`, `.is_err()`, `.is_ok_and(`, `.map_or(`, `.success()` in
/// the statement that passes `"--version"`). It reads the plain forms
/// only: a guard written another way is a review item.
pub fn tool_guards(repo: &Repo) -> Vec<Violation> {
    const HELPER: &str = "xtask/src/tools.rs";
    let rust = |f: &&str| Path::new(f).extension().is_some_and(|e| e.eq_ignore_ascii_case("rs"));
    let scoped = |f: &&str| {
        (f.starts_with("crates/") || f.starts_with("xtask/"))
            && *f != HELPER
            && !f.starts_with("xtask/src/lint/")
            && *f != "xtask/src/lint.rs"
            && *f != "xtask/tests/lint.rs"
            && *f != "xtask/tests/tools.rs"
    };
    let mut out = Vec::new();
    for path in repo.files().filter(rust).filter(scoped) {
        let Some(text) = repo.read(path) else { continue };
        let lines: Vec<&str> = text.lines().map(|l| l.split("//").next().unwrap_or(l)).collect();
        for (i, code) in lines.iter().enumerate() {
            let mut say = |why: &str| {
                out.push(Violation::new(
                    path,
                    Some(i + 1),
                    "tool-guards",
                    format!("{why}; a missing tool goes through `{HELPER}` (`tools::require`, `tools::installed`, `tools::missing`)"),
                ));
            };
            if code.contains("\"SLIP_CI\"") || code.contains("\"SLIP_REQUIRE_ALL\"") {
                say(
                    "names `SLIP_CI` or `SLIP_REQUIRE_ALL` by a string (the names are `tools::CI` and `tools::REQUIRE_ALL`)",
                );
            }
            let reads =
                ["var_os(", "env::var(", "vars(", "vars_os("].iter().any(|r| code.contains(r))
                    || (!path.starts_with("xtask/src/") && code.contains("tools::on("));
            let names = blank_strings(code)
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .any(|t| t == "CI" || t == "REQUIRE_ALL");
            if reads && names {
                say("reads `SLIP_CI` or `SLIP_REQUIRE_ALL` in place");
            }
            if code.contains("Command::new(\"which\")")
                || code.contains("which::")
                || code.contains("command -v")
            {
                say("looks a tool up with `which`");
            }
            if code.contains("\"--version\"") {
                let mut stmt = String::new();
                for next in &lines[i..lines.len().min(i + 10)] {
                    stmt.push_str(next);
                    let t = next.trim_end();
                    if t.ends_with(';') || t.ends_with('{') || t.ends_with('}') {
                        break;
                    }
                }
                let tested = [".is_ok()", ".is_err()", ".is_ok_and(", ".map_or(", ".success()"]
                    .iter()
                    .any(|t| stmt.contains(t));
                if tested {
                    say("tests a `--version` probe in place");
                }
            }
        }
    }
    out
}

/// `code` with the text inside each `"…"` string blanked (a backslash
/// escapes the next character), so a word in a string is not taken for a
/// name: `var_os("CI")` is `ci-env`'s, not a read of `tools::CI`.
fn blank_strings(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let (mut inside, mut escaped) = (false, false);
    for c in code.chars() {
        if !inside {
            inside = c == '"';
            out.push(c);
        } else if escaped {
            escaped = false;
            out.push(' ');
        } else if c == '\\' {
            escaped = true;
            out.push(' ');
        } else if c == '"' {
            inside = false;
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    out
}
