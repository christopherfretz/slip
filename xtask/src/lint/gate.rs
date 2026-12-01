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
/// the statement that passes `"--version"`). Fix round 3 (SF-C4) adds the
/// shapes re-check c wrote, each as a guard (an `if`, or a `let Ok(`/`let
/// Err(` with or without `else`, whose statement or next line returns): a
/// `Command::new(` tested in place (`.is_ok()`, `.is_err()`,
/// `.is_ok_and(`, `.is_err_and(`, `.map_or(`, or the `let` pattern); an
/// absolute path outside `/proc`, `/sys` and `/dev` probed
/// (`Path::new("/…")`, `PathBuf::from("/…")` or `metadata("/…")` with
/// `.is_file()`, `.exists()`, `.is_dir()`, `try_exists(` or `metadata(`);
/// and adjacent
/// string literals on a line that spell `SLIP_CI` or `SLIP_REQUIRE_ALL`
/// together (`concat!("SLIP", "_CI")`). It reads these forms only and is
/// best-effort: a guard written another way is a review item, and review
/// is the backstop (`docs/ci.md`).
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
            } else if spells_a_gate_variable(code) {
                say("spells `SLIP_CI` or `SLIP_REQUIRE_ALL` from pieces");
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
            let version = code.contains("\"--version\"");
            let spawns = code.contains("Command::new(");
            // An absolute path outside the kernel's own trees (`/proc`,
            // `/sys`, `/dev`), where a tool or its files are installed.
            let probes_path =
                ["Path::new(\"/", "PathBuf::from(\"/", "metadata(\"/"].iter().any(|p| {
                    code.match_indices(p).any(|(at, _)| {
                        let tail = &code[at + p.len()..];
                        !["proc", "sys", "dev"].iter().any(|k| tail.starts_with(k))
                    })
                });
            if version || spawns || probes_path {
                let mut stmt = String::new();
                let mut end = i;
                for (k, next) in lines.iter().enumerate().take(lines.len().min(i + 10)).skip(i) {
                    stmt.push_str(next);
                    end = k;
                    let t = next.trim_end();
                    if t.ends_with(';') || t.ends_with('{') || t.ends_with('}') {
                        break;
                    }
                }
                let has = |marks: &[&str]| marks.iter().any(|m| stmt.contains(m));
                let let_tested = code.contains("let Ok(") || code.contains("let Err(");
                // A guard: an `if` or a `let … else` whose body returns (on
                // the statement's lines or the line after its `{`).
                let body_returns = stmt.contains("return")
                    || (stmt.trim_end().ends_with('{')
                        && lines
                            .get(end + 1)
                            .is_some_and(|l| l.trim_start().starts_with("return")));
                let guard =
                    (has_word(code, "if") || stmt.contains("else") || let_tested) && body_returns;
                if version
                    && (has(&[".is_ok()", ".is_err()", ".is_ok_and(", ".map_or(", ".success()"])
                        || let_tested)
                {
                    say("tests a `--version` probe in place");
                } else if spawns
                    && guard
                    && (has(&[".is_ok()", ".is_err()", ".is_ok_and(", ".is_err_and(", ".map_or("])
                        || let_tested)
                {
                    say("skips when a program does not start");
                } else if probes_path
                    && guard
                    && has(&[".is_file()", ".exists()", ".is_dir()", "try_exists(", "metadata("])
                {
                    say("skips when an installed tool's path is absent");
                }
            }
        }
    }
    out
}

/// Whether `code` has `word` as a whole word (outside strings).
fn has_word(code: &str, word: &str) -> bool {
    blank_strings(code).split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|t| t == word)
}

/// Whether adjacent string literals on `code` spell `SLIP_CI` or
/// `SLIP_REQUIRE_ALL` together (`concat!("SLIP", "_CI")`).
fn spells_a_gate_variable(code: &str) -> bool {
    let strings = string_literals(code);
    (0..strings.len()).any(|a| {
        (a + 2..=strings.len()).any(|b| {
            let joined: String = strings[a..b].concat();
            joined == "SLIP_CI" || joined == "SLIP_REQUIRE_ALL"
        })
    })
}

/// The contents of each `"…"` string on `code` (a backslash escapes the
/// next character, which is kept).
fn string_literals(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    let mut escaped = false;
    for c in code.chars() {
        match current.as_mut() {
            None if c == '"' => current = Some(String::new()),
            None => {}
            Some(_) if escaped => {
                escaped = false;
                if let Some(s) = current.as_mut() {
                    s.push(c);
                }
            }
            Some(_) if c == '\\' => escaped = true,
            Some(_) if c == '"' => out.extend(current.take()),
            Some(s) => s.push(c),
        }
    }
    out
}

/// `tools-module` (WP-213 fix round 3, SF-C5): every `mod tools` under
/// `crates/` or `xtask/` (but the lint's own module and tests) other than
/// `xtask/src/lib.rs`'s is
/// `#[path = "<../ to the root>xtask/src/tools.rs"]`, exactly, from the
/// declaring file's directory; no other attribute above it names a path
/// (`cfg_attr`), and it is not an inline `mod tools { … }`. A test that
/// declared its own `tools` would skip by rules no gate file holds. The
/// raw `mod r#tools` is `mod tools`, and nothing is renamed `tools`
/// (`use helper as tools;`, `extern crate x as tools;`; fix round 4,
/// N-D2). Best-effort: it reads lines, so a declaration split across
/// lines, or a macro that writes one, is a review item.
pub fn tools_module(repo: &Repo) -> Vec<Violation> {
    const HELPER: &str = "xtask/src/tools.rs";
    let rust = |f: &&str| Path::new(f).extension().is_some_and(|e| e.eq_ignore_ascii_case("rs"));
    // The lint's own module and tests hold `mod tools` in fixtures' text.
    let scoped = |f: &&str| {
        (f.starts_with("crates/") || f.starts_with("xtask/"))
            && !f.starts_with("xtask/src/lint/")
            && *f != "xtask/tests/lint.rs"
    };
    let mut out = Vec::new();
    for path in repo.files().filter(rust).filter(scoped) {
        let Some(text) = repo.read(path) else { continue };
        let depth = path.matches('/').count();
        let want = format!("#[path = \"{}{HELPER}\"]", "../".repeat(depth));
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let code = line.split("//").next().unwrap_or(line).trim().replace("r#tools", "tools");
            let code = code.as_str();
            if renames_to_tools(code) {
                out.push(Violation::new(
                    path,
                    Some(i + 1),
                    "tools-module",
                    format!(
                        "an item is renamed `tools`: the only `tools` is `{HELPER}`, by `mod tools`"
                    ),
                ));
                continue;
            }
            let Some(at) = code.find("mod tools") else { continue };
            let (vis, after) = (code[..at].trim(), code[at + "mod tools".len()..].trim_start());
            if !(vis.is_empty() || vis.starts_with("pub"))
                || !(after.starts_with(';') || after.starts_with('{'))
            {
                continue;
            }
            let mut attrs = Vec::new();
            for above in lines[..i].iter().rev().map(|l| l.trim()) {
                if above.starts_with("#[") || above.starts_with("#![") {
                    attrs.push(above);
                } else if !above.starts_with("///") {
                    break;
                }
            }
            let natural = path == "xtask/src/lib.rs"
                && after.starts_with(';')
                && attrs.iter().all(|a| !a.contains("path"));
            let pathed: Vec<&&str> = attrs.iter().filter(|a| a.contains("path")).collect();
            let exact = pathed.len() == 1 && *pathed[0] == want && after.starts_with(';');
            if !(natural || exact) {
                out.push(Violation::new(
                    path,
                    Some(i + 1),
                    "tools-module",
                    format!("`mod tools` is not `{HELPER}`: declare it `{want}` and nothing else names its path"),
                ));
            }
        }
    }
    out
}

/// Whether the line `code` (`r#tools` read as `tools`) renames something
/// `tools`: `as tools` followed by `;`, `,`, `}` or the end of the line,
/// outside a string.
fn renames_to_tools(code: &str) -> bool {
    let code = blank_strings(code);
    let mut rest = code.as_str();
    while let Some(at) = rest.find("as") {
        let before = rest[..at].chars().next_back();
        let after = &rest[at + 2..];
        rest = &rest[at + 2..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let Some(name) = after.strip_prefix(char::is_whitespace) else { continue };
        let Some(tail) = name.trim_start().strip_prefix("tools") else { continue };
        let tail = tail.trim_start();
        if tail.is_empty() || tail.starts_with([';', ',', '}']) {
            return true;
        }
    }
    false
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
