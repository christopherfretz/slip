//! The compiler resolves process constructor calls. This lint protects its
//! configuration and the test-tree boundaries described in spec/harness.md §3.2.

use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::Path;

use super::rust_tokens::{Token, tokens};
use super::{Violation, crates, manifest};
use crate::repo::Repo;

const LINT: &str = "oracle-spawn";
const COMMAND: &str = "std::process::Command::new";
const ROOT_CONFIG: &str = "clippy.toml";
const HARNESS_CONFIG: &str = "xtask/clippy.toml";
const CONSTRUCTOR: &str = "tests/common/oracle.rs";
const PREMISE: &str = "user_config_premise";
const PREMISE_FILE: &str = "crates/slip_cli/tests/g1.rs";
const GENERATORS: &[&str] = &[
    "crates/slip_digest/tests/gen/attrs.py",
    "crates/slip_digest/tests/gen/class_tables.py",
    "crates/slip_digest/tests/gen/decls.py",
    "crates/slip_digest/tests/gen/expr_misc.py",
    "crates/slip_digest/tests/gen/types.py",
];

fn in_crate_tests(path: &str) -> bool {
    path.strip_prefix("crates/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, inside)| inside.starts_with("tests/"))
}

fn has_command_entry(text: &str) -> bool {
    let (_, entries) = manifest::parse(text);
    entries.iter().any(|e| {
        e.table.is_empty()
            && e.key == "disallowed-methods"
            && manifest::array_items(&e.value).any(|item| {
                if item.starts_with('{') {
                    manifest::inline_string(item, "path").as_deref() == Some(COMMAND)
                } else {
                    item.starts_with(['"', '\''])
                        && manifest::strings(item).first().is_some_and(|path| path == COMMAND)
                }
            })
    })
}

fn check_configs(repo: &Repo, out: &mut Vec<Violation>) {
    if !(repo.is_file(ROOT_CONFIG) && repo.read(ROOT_CONFIG).is_some_and(|s| has_command_entry(&s)))
    {
        out.push(Violation::new(
            ROOT_CONFIG,
            None,
            LINT,
            format!("the entry for {COMMAND} is missing"),
        ));
    }
    if !repo.is_file(HARNESS_CONFIG) {
        out.push(Violation::new(
            HARNESS_CONFIG,
            None,
            LINT,
            "the harness configuration is missing",
        ));
    }
    for path in repo.files() {
        if matches!(
            Path::new(path).file_name().and_then(|name| name.to_str()),
            Some("clippy.toml" | ".clippy.toml")
        ) && !matches!(path, ROOT_CONFIG | HARNESS_CONFIG)
        {
            out.push(Violation::new(path, None, LINT, "an extra Clippy configuration"));
        }
    }
}

fn check_inheritance(repo: &Repo, out: &mut Vec<Violation>) {
    for path in crates::workspace_manifests(repo) {
        let inherits = repo.read(&path).is_some_and(|text| {
            let (_, entries) = manifest::parse(&text);
            entries.iter().any(|entry| {
                entry.value == "true"
                    && (entry.table == "lints" && entry.key == "workspace"
                        || entry.table.is_empty() && entry.key == "lints.workspace")
            })
        });
        if !inherits {
            out.push(Violation::new(
                path,
                None,
                LINT,
                "inherit workspace lints with `[lints] workspace = true`",
            ));
        }
    }
}

fn at(toks: &[Token<'_>], words: &[&str]) -> bool {
    toks.get(..words.len()).is_some_and(|ts| ts.iter().zip(words).all(|(t, word)| t.text == *word))
}

/// The closing token of a balanced group whose opening token was consumed.
fn group_end(toks: &[Token<'_>], open: &str, close: &str) -> Option<usize> {
    let mut depth = 1;
    for (i, token) in toks.iter().enumerate() {
        if token.text == open {
            depth += 1;
        } else if token.text == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn disables_process_rule(attribute: &[Token<'_>]) -> bool {
    for (i, token) in attribute.iter().enumerate() {
        if !matches!(token.text, "allow" | "expect") || !at(&attribute[i + 1..], &["("]) {
            continue;
        }
        let args = &attribute[i + 2..];
        let Some(end) = group_end(args, "(", ")") else { continue };
        let args = &args[..end];
        for (j, arg) in args.iter().enumerate() {
            if matches!(arg.text, "warnings" | "disallowed_methods") {
                return true;
            }
            if at(&args[j..], &["clippy", "::"]) {
                let rest = &args[j + 2..];
                let group = if at(rest, &["r", "#"]) { rest.get(2) } else { rest.first() };
                if group.is_some_and(|g| matches!(g.text, "all" | "style")) {
                    return true;
                }
            }
        }
    }
    false
}

fn check_attributes(path: &str, toks: &[Token<'_>], out: &mut Vec<Violation>) {
    for (i, token) in toks.iter().enumerate() {
        let rest = &toks[i..];
        let body = if at(rest, &["#", "["]) {
            &rest[2..]
        } else if at(rest, &["#", "!", "["]) {
            &rest[3..]
        } else {
            continue;
        };
        if let Some(end) = group_end(body, "[", "]")
            && disables_process_rule(&body[..end])
        {
            out.push(Violation::new(
                path,
                Some(token.line),
                LINT,
                concat!(
                    "a test crate may not switch off the process rule ",
                    "(disallowed_methods, clippy::all, clippy::style or warnings)"
                ),
            ));
        }
    }
}

fn premise_body(path: &str, toks: &[Token<'_>]) -> Option<Range<usize>> {
    if path != PREMISE_FILE {
        return None;
    }
    let start = (0..toks.len())
        .find(|&i| at(&toks[i..], &["fn", "config_dirs_refused", "(", ")", "{"]))?
        + 5;
    Some(start..start + group_end(&toks[start..], "{", "}")?)
}

fn check_premise(path: &str, toks: &[Token<'_>], out: &mut Vec<Violation>) {
    let allowed = premise_body(path, toks);
    for (i, token) in toks.iter().enumerate() {
        if token.text == PREMISE && !allowed.as_ref().is_some_and(|body| body.contains(&i)) {
            out.push(Violation::new(
                path,
                Some(token.line),
                LINT,
                concat!(
                    "`Oracle::user_config_premise` reads configuration files; it is only for ",
                    "`config_dirs_refused` in crates/slip_cli/tests/g1.rs"
                ),
            ));
        }
    }
}

fn shebang(repo: &Repo, path: &str) -> bool {
    let mut prefix = [0_u8; 2];
    File::open(repo.root().join(path)).is_ok_and(|mut f| f.read_exact(&mut prefix).is_ok())
        && &prefix == b"#!"
}

fn script_violation(path: &str) -> Violation {
    Violation::new(
        path,
        None,
        LINT,
        "a script in a test tree; a test starts processes itself, through tests/common/",
    )
}

/// `oracle-spawn`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    check_configs(repo, &mut out);
    check_inheritance(repo, &mut out);
    for path in repo.files() {
        let crate_test = in_crate_tests(path);
        if !(crate_test || path.starts_with("tests/common/")) || GENERATORS.contains(&path) {
            continue;
        }
        match Path::new(path).extension().and_then(|e| e.to_str()) {
            Some("rs") => {
                let Some(text) = repo.read(path) else { continue };
                let toks = tokens(&text);
                if text.starts_with("#!") && !at(&toks, &["#", "!", "["]) {
                    out.push(script_violation(path));
                    continue;
                }
                if crate_test {
                    check_attributes(path, &toks, &mut out);
                }
                if path != CONSTRUCTOR {
                    check_premise(path, &toks, &mut out);
                }
            }
            Some("sh" | "bash" | "zsh" | "pl") => out.push(script_violation(path)),
            _ if shebang(repo, path) => out.push(script_violation(path)),
            _ => {}
        }
    }
    out
}
