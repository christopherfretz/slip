//! Reject process IDs and literal children of shared roots in test scratch
//! paths. Test code that uses either safely documents the reason at the site.

use std::collections::BTreeMap;
use std::path::Path;

use super::Violation;
use super::real_path::{is_cfg_test, skip_annotated_item, skip_balanced};
use super::rust_tokens::{Token, tokens_with_strings};
use crate::repo::Repo;

const LINT: &str = "test-scratch";
const REASON: &str = "// test-scratch: ";

fn at(toks: &[Token<'_>], i: usize, want: &[&str]) -> bool {
    toks.get(i..i + want.len()).is_some_and(|ts| ts.iter().zip(want).all(|(t, w)| t.text == *w))
}

fn string(token: &str) -> Option<&str> {
    let (prefix, rest) = token.split_once('"')?;
    if prefix.is_empty() || prefix.strip_prefix('r').is_some_and(|s| s.bytes().all(|b| b == b'#')) {
        rest.rsplit_once('"').map(|(body, _)| body)
    } else {
        None
    }
}

/// The opening parenthesis of a call or grouping ending at `close`.
fn open_paren(toks: &[Token<'_>], close: usize) -> Option<usize> {
    let mut depth = 0;
    for i in (0..close).rev() {
        match toks[i].text {
            ")" => depth += 1,
            "(" if depth == 0 => return Some(i),
            "(" => depth -= 1,
            _ => {}
        }
    }
    None
}

fn cargo_tmpdir(toks: &[Token<'_>]) -> bool {
    let [name, bang, open, value, close] = toks else { return false };
    name.text == "env"
        && bang.text == "!"
        && open.text == "("
        && close.text == ")"
        && string(value.text) == Some("CARGO_TARGET_TMPDIR")
}

fn root_call(toks: &[Token<'_>], open: usize, close: usize) -> bool {
    let args = &toks[open + 1..close];
    let callee = open.checked_sub(1).and_then(|i| toks.get(i)).map(|t| t.text);
    match callee {
        Some("work_root") => args.is_empty(),
        Some("work_root_or") => true,
        Some("new" | "from") if open >= 3 => {
            cargo_tmpdir(args)
                && (at(toks, open - 3, &["Path", "::"]) || at(toks, open - 3, &["PathBuf", "::"]))
        }
        _ => false,
    }
}

type Roots<'a> = BTreeMap<&'a str, bool>;

fn shared_root(toks: &[Token<'_>], last: usize, scope: &[Roots<'_>]) -> bool {
    if toks[last].text == ")" {
        return open_paren(toks, last).is_some_and(|open| root_call(toks, open, last));
    }
    if last > 0 && matches!(toks[last - 1].text, "." | "::") {
        return false;
    }
    scope.iter().rev().find_map(|s| s.get(toks[last].text)).copied().unwrap_or(false)
}

/// The path receiver may be one local binding of a shared root. Stop at
/// the initializer's first semicolon and remember only a recognized root,
/// so an ordinary scratch path shadowing a shared root remains valid.
fn root_binding<'a>(
    toks: &[Token<'a>],
    start: usize,
    scopes: &[Roots<'a>],
) -> Option<(usize, &'a str, bool)> {
    let start = start + usize::from(at(toks, start, &["mut"]));
    let name = toks.get(start)?.text;
    if !name.starts_with(|c: char| c == '_' || c.is_alphabetic()) {
        return None;
    }
    let mut eq = start + 1;
    if at(toks, eq, &[":"]) {
        eq += toks[eq + 1..].iter().position(|t| matches!(t.text, "=" | ";"))? + 1;
    }
    if !at(toks, eq, &["="]) {
        return None;
    }
    let init = &toks[eq + 1..];
    let end = init.iter().position(|t| matches!(t.text, ";" | "{" | "}"))?;
    let is_root = end > 0
        && init[end].text == ";"
        && shared_root(&init[..end], end - 1, scopes)
        && !init[..end].iter().any(|t| t.text == ".");
    // Install the binding after its simple initializer, which may still
    // use a root with the same name from an outer binding.
    Some((eq + 1 + end, name, is_root))
}

fn literal_join(toks: &[Token<'_>], i: usize) -> bool {
    at(toks, i, &[".", "join", "("])
        && toks.get(i + 3).and_then(|t| string(t.text)).is_some()
        && (at(toks, i + 4, &[")"]) || at(toks, i + 4, &[",", ")"]))
}

fn justified(lines: &[&str], line: usize) -> bool {
    line.checked_sub(2)
        .and_then(|i| lines.get(i))
        .and_then(|l| l.trim_start().strip_prefix(REASON))
        .is_some_and(|reason| !reason.trim().is_empty())
}

fn inspect(path: &str, lines: &[&str], toks: &[Token<'_>], out: &mut Vec<Violation>) {
    let mut scopes = vec![Roots::new()];
    let mut pending = BTreeMap::new();
    for (i, tok) in toks.iter().enumerate() {
        if let Some((name, is_root)) = pending.remove(&i) {
            scopes.last_mut().expect("outer scope").insert(name, is_root);
        }
        match tok.text {
            "{" => scopes.push(Roots::new()),
            "}" if scopes.len() > 1 => {
                scopes.pop();
            }
            "let" => {
                if let Some((end, name, is_root)) = root_binding(toks, i + 1, &scopes)
                    && (is_root || scopes.iter().any(|scope| scope.contains_key(name)))
                {
                    pending.insert(end, (name, is_root));
                }
            }
            _ => {}
        }
        let violation = if at(toks, i, &["process", "::", "id"]) {
            "uses a process ID in test code"
        } else if i > 0 && literal_join(toks, i) && shared_root(toks, i - 1, &scopes) {
            "joins a literal child to a shared test work root"
        } else {
            continue;
        };
        if !justified(lines, tok.line) {
            out.push(Violation::new(
                path,
                Some(tok.line),
                LINT,
                format!("{violation}; use Scratch or justify with `{REASON}<reason>` above"),
            ));
        }
    }
}

fn test_attr(toks: &[Token<'_>], i: usize) -> bool {
    if is_cfg_test(toks, i) || at(toks, i, &["#", "[", "test", "]"]) {
        return true;
    }
    if !at(toks, i, &["#", "[", "cfg", "(", "all", "("]) {
        return false;
    }
    let mut j = i + 6;
    while let Some(t) = toks.get(j) {
        match t.text {
            ")" | "]" => return false,
            "(" => j = skip_balanced(toks, j, "(", ")"),
            "test" if matches!(toks.get(j + 1).map(|t| t.text), Some("," | ")")) => {
                return true;
            }
            _ => j += 1,
        }
    }
    false
}

/// Return whether the file contains only tests, or skip non-Rust and non-code paths.
fn test_file(path: &str) -> Option<bool> {
    if Path::new(path).extension().is_none_or(|ext| ext != "rs")
        || matches!(path, "tests/common/scratch.rs" | "crates/slip_kiln/tests/common/work_root.rs")
    {
        return None;
    }
    if path.starts_with("tests/") {
        return Some(true);
    }
    let local = if let Some(rest) = path.strip_prefix("crates/") {
        rest.split_once('/')?.1
    } else {
        path.strip_prefix("xtask/")?
    };
    match local.split_once('/')?.0 {
        "tests" => Some(true),
        "src" => Some(false),
        _ => None,
    }
}

pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for path in repo.files() {
        let Some(whole_file) = test_file(path) else { continue };
        let Some(text) = repo.read(path) else { continue };
        if !["process", "work_root", "CARGO_TARGET_TMPDIR"].iter().any(|s| text.contains(s)) {
            continue;
        }
        let toks = tokens_with_strings(&text);
        let lines: Vec<_> = text.lines().collect();
        if whole_file || at(&toks, 0, &["#", "!", "[", "cfg", "(", "test", ")", "]"]) {
            inspect(path, &lines, &toks, &mut out);
        } else {
            let mut i = 0;
            while i < toks.len() {
                if test_attr(&toks, i) {
                    let end = skip_annotated_item(&toks, i);
                    inspect(path, &lines, &toks[i..end], &mut out);
                    i = end;
                } else {
                    i += 1;
                }
            }
        }
    }
    out
}
