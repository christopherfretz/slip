//! Flag shared scratch sources in tests before any path is constructed.

use std::collections::{BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use super::Violation;
use super::real_path::{skip_annotated_item, skip_balanced};
use super::rust_tokens::{Token, tokens_with_strings};
use crate::repo::Repo;

const LINT: &str = "test-scratch";
const MARKER: &str = "// test-scratch: ";

fn at(toks: &[Token<'_>], i: usize, want: &[&str]) -> bool {
    toks.get(i..i + want.len()).is_some_and(|ts| ts.iter().zip(want).all(|(t, w)| t.text == *w))
}

fn value<'a>(toks: &[Token<'a>], i: usize) -> &'a str {
    toks.get(i).map_or("", |t| t.text)
}

fn string(token: &str) -> Option<&str> {
    let (prefix, rest) = token.split_once('"')?;
    if prefix.is_empty() || prefix.strip_prefix('r').is_some_and(|s| s.bytes().all(|b| b == b'#')) {
        rest.rsplit_once('"').map(|(body, _)| body)
    } else {
        None
    }
}

fn env_macro(toks: &[Token<'_>], i: usize, name: &str) -> bool {
    matches!(value(toks, i), "env" | "option_env")
        && at(toks, i + 1, &["!"])
        && matches!(value(toks, i + 2), "(" | "[" | "{")
        && string(value(toks, i + 3)) == Some(name)
}

fn identifier(toks: &[Token<'_>], i: usize, name: &str) -> bool {
    at(toks, i, &[name]) || at(toks, i, &["r", "#", name])
}

/// An import of the item is the source in an aliased or braced use tree.
fn named_item(toks: &[Token<'_>], i: usize, module: &str, item: &str) -> bool {
    if at(toks, i, &[module, "::"]) && identifier(toks, i + 2, item) {
        return true;
    }
    if !at(toks, i, &[module, "::", "{"]) {
        return false;
    }
    let end = skip_balanced(toks, i + 2, "{", "}");
    let mut j = i + 3;
    while j < end {
        if identifier(toks, j, item) && matches!(value(toks, j - 1), "{" | ",") {
            return true;
        }
        if value(toks, j) == "{" {
            j = skip_balanced(toks, j, "{", "}");
        } else {
            j += 1;
        }
    }
    false
}

fn source(toks: &[Token<'_>], i: usize) -> Option<&'static str> {
    let name = value(toks, i);
    if matches!(name, "work_root" | "work_root_or" | "folding_root")
        && at(toks, i + 1, &["("])
        && !(i > 0 && at(toks, i - 1, &["fn"]))
        && !(i >= 3 && at(toks, i - 3, &["fn", "r", "#"]))
    {
        return Some("calls a shared test work root");
    }
    if env_macro(toks, i, "CARGO_TARGET_TMPDIR") {
        // The direct Cargo fallback is part of the single work_root_or source.
        let direct_fallback = i >= 2
            && at(toks, i - 2, &["work_root_or", "("])
            && (at(toks, i + 5, &[")"]) || at(toks, i + 5, &[",", ")"]));
        return (!direct_fallback).then_some("reads CARGO_TARGET_TMPDIR");
    }
    if env_macro(toks, i, "SLIP_TEST_ROOT")
        || (matches!(name, "var" | "var_os")
            && at(toks, i + 1, &["("])
            && (string(value(toks, i + 2)) == Some("SLIP_TEST_ROOT")
                || at(toks, i + 2, &["work_root", "::", "VAR"])))
    {
        return Some("reads SLIP_TEST_ROOT");
    }
    if name == "env" && named_item(toks, i, "env", "temp_dir") {
        return Some("uses std::env::temp_dir");
    }
    if name == "process" && named_item(toks, i, "process", "id") {
        return Some("uses a process ID in test code");
    }
    None
}

fn functions(toks: &[Token<'_>]) -> Vec<(Range<usize>, bool)> {
    let mut items: Vec<(Range<usize>, bool)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        while open.last().is_some_and(|&index| items[index].0.end <= i) {
            open.pop();
        }
        if t.text == "fn"
            && value(toks, i + 1).starts_with(|c: char| c == '_' || c.is_alphabetic())
            && matches!(value(toks, i + 2), "(" | "<")
        {
            let end = skip_annotated_item(toks, i);
            open.push(items.len());
            items.push((i..end, false));
        }
        if at(toks, i, &[".", "fetch_add", "("])
            && let Some(&index) = open.last()
        {
            items[index].1 = true;
        }
    }
    items
}

fn justified(reason: &str, funcs: &[(Range<usize>, bool)], at: usize) -> bool {
    let Some((kind, explanation)) = reason.split_once(": ") else { return false };
    !explanation.trim().is_empty()
        && match kind {
            "atomic sequence" => {
                funcs.iter().rfind(|(range, _)| range.contains(&at)).is_some_and(|f| f.1)
            }
            "one case owner" | "never written" => true,
            _ => false,
        }
}

fn inspect(path: &str, text: &str, toks: &[Token<'_>], ranges: &[Range<usize>]) -> Vec<Violation> {
    let lines: Vec<_> = text.lines().collect();
    let funcs = if text.contains("atomic sequence: ") { functions(toks) } else { Vec::new() };
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    for (i, tok) in toks.iter().enumerate() {
        let Some(message) = source(toks, i) else { continue };
        if !ranges.iter().any(|range| range.contains(&i)) {
            continue;
        }
        let marker = tok
            .line
            .checked_sub(2)
            .and_then(|line| lines.get(line))
            .and_then(|line| line.trim_start().strip_prefix(MARKER));
        if marker.is_some_and(|reason| justified(reason, &funcs, i)) && used.insert(tok.line) {
            continue;
        }
        out.push(Violation::new(
            path,
            Some(tok.line),
            LINT,
            format!("{message}; use Scratch or justify with `{MARKER}<reason>` above"),
        ));
    }
    out
}

/// A test predicate in an `all` or `any` condition still gates test code.
/// Negations are tracked so `cfg(not(test))` stays outside the rule.
fn test_predicate(toks: &[Token<'_>], negated: bool) -> bool {
    let mut i = 0;
    while i < toks.len() {
        if at(toks, i, &["not", "("]) {
            let end = skip_balanced(toks, i + 1, "(", ")");
            if test_predicate(&toks[i + 2..end.saturating_sub(1).max(i + 2)], !negated) {
                return true;
            }
            i = end;
        } else {
            if !negated && value(toks, i) == "test" {
                return true;
            }
            i += 1;
        }
    }
    false
}

fn attribute(toks: &[Token<'_>], start: usize) -> Option<(Range<usize>, bool)> {
    let inner = at(toks, start, &["#", "!", "["]);
    if !inner && !at(toks, start, &["#", "["]) {
        return None;
    }
    let open = start + 1 + usize::from(inner);
    let end = skip_balanced(toks, open, "[", "]");
    Some((open + 1..end.saturating_sub(1).max(open + 1), inner))
}

fn test_attribute(toks: &[Token<'_>]) -> bool {
    at(toks, 0, &["test"]) || (at(toks, 0, &["cfg", "("]) && test_predicate(&toks[2..], false))
}

struct Scopes<'a> {
    toks: &'a [Token<'a>],
    ranges: Vec<Range<usize>>,
    external: Vec<PathBuf>,
}

impl Scopes<'_> {
    fn walk(&mut self, body: Range<usize>, dir: &Path, file_dir: &Path, inherited: bool) {
        let mut i = body.start;
        let mut all = inherited;
        // Inner attributes can follow any other inner attributes on the file
        // or module. They apply to the whole body.
        while let Some((attr, true)) = attribute(self.toks, i) {
            all |= test_attribute(&self.toks[attr.clone()]);
            i = attr.end + 1;
        }
        if all {
            self.ranges.push(body.clone());
        }
        while i < body.end {
            let start = i;
            let mut marked = false;
            let mut path = None;
            while let Some((attr, false)) = attribute(self.toks, i) {
                let t = &self.toks[attr.clone()];
                marked |= test_attribute(t);
                if at(t, 0, &["path", "="]) {
                    path = string(value(t, 2));
                }
                i = attr.end + 1;
            }
            let mut item = i;
            if at(self.toks, item, &["pub"]) {
                item += 1;
                if at(self.toks, item, &["("]) {
                    item = skip_balanced(self.toks, item, "(", ")");
                }
            }
            if at(self.toks, item, &["mod"]) {
                let name = value(self.toks, item + 1);
                match value(self.toks, item + 2) {
                    "{" => {
                        let end = skip_balanced(self.toks, item + 2, "{", "}");
                        let child = dir.join(path.unwrap_or(name));
                        self.walk(item + 3..end.saturating_sub(1), &child, &child, all || marked);
                        i = end;
                        continue;
                    }
                    ";" if all || marked => {
                        if let Some(path) = path {
                            self.external.push(file_dir.join(path));
                        } else {
                            self.external.push(dir.join(format!("{name}.rs")));
                            self.external.push(dir.join(name).join("mod.rs"));
                        }
                    }
                    _ => {}
                }
            }
            if marked && !all {
                let end = skip_annotated_item(self.toks, i);
                self.ranges.push(start..end);
                i = end.max(start + 1);
            } else {
                i = i.max(start) + 1;
            }
        }
    }
}

fn test_file(path: &str) -> Option<bool> {
    if !scans_rust(path) {
        return None;
    }
    let inside = match path.strip_prefix("crates/") {
        Some(rest) => rest.split_once('/')?.1,
        None => path.strip_prefix("xtask/").unwrap_or(path),
    };
    match inside.split_once('/')?.0 {
        "tests" | "benches" => Some(true),
        "src" => Some(false),
        _ => None,
    }
}

fn scans_rust(path: &str) -> bool {
    Path::new(path).extension() == Some(OsStr::new("rs"))
        && !matches!(path, "tests/common/scratch.rs" | "crates/slip_kiln/tests/common/work_root.rs")
}

/// Resolve a module path to the relative, slash-separated key used by Repo.
fn module_key(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

fn module_dir(path: &Path) -> PathBuf {
    let parent = path.parent().expect("Rust source parent");
    let stem = path.file_stem().expect("Rust source name");
    if stem == "lib" || stem == "main" || stem == "mod" || parent.ends_with("src/bin") {
        parent.to_owned()
    } else {
        parent.join(stem)
    }
}

pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut pending: VecDeque<_> = repo
        .files()
        .filter_map(|path| test_file(path).map(|whole| (path.to_owned(), whole)))
        .collect();
    let mut scanned = BTreeSet::new();
    let mut out = std::collections::BTreeMap::new();
    while let Some((path, whole)) = pending.pop_front() {
        if !scans_rust(&path) || !scanned.insert((path.clone(), whole)) {
            continue;
        }
        let Some(text) = repo.read(&path) else { continue };
        if !(if whole {
            ["process", "env", "work_root", "folding_root", "SLIP_TEST_ROOT", "mod"]
                .iter()
                .any(|s| text.contains(s))
        } else {
            text.contains("test")
        }) {
            continue;
        }
        let toks = tokens_with_strings(&text);
        let file = Path::new(&path);
        let mut scopes = Scopes { toks: &toks, ranges: Vec::new(), external: Vec::new() };
        scopes.walk(
            0..toks.len(),
            &module_dir(file),
            file.parent().expect("Rust source parent"),
            whole,
        );
        for child in scopes.external.iter().filter_map(|p| module_key(p)) {
            if repo.is_file(&child) {
                pending.push_back((child, true));
            }
        }
        if !scopes.ranges.is_empty() {
            out.insert(path.clone(), inspect(&path, &text, &toks, &scopes.ranges));
        }
    }
    out.into_values().flatten().collect()
}
