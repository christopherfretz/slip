//! Flag shared scratch sources in tests before any path is constructed.

use std::collections::{BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use super::Violation;
use super::real_path::{skip_annotated_item, skip_balanced};
use super::rust_tokens::{Token, literal_eq, tokens_with_line_comments};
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
        && literal_eq(value(toks, i + 3), name)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    WorkRoot,
    Provider,
    Cargo,
    TestRoot,
    Temp,
    Pid,
}

impl Source {
    fn message(self) -> &'static str {
        match self {
            Self::WorkRoot => "calls a shared test work root",
            Self::Provider => "refers to a shared test work-root provider",
            Self::Cargo => "reads CARGO_TARGET_TMPDIR",
            Self::TestRoot => "reads SLIP_TEST_ROOT",
            Self::Temp => "uses std::env::temp_dir",
            Self::Pid => "uses a process ID in test code",
        }
    }
}

fn is_identifier(text: &str) -> bool {
    text.starts_with(|c: char| c == '_' || c.is_alphabetic())
}

fn raw_start(toks: &[Token<'_>], i: usize) -> usize {
    if i >= 2 && at(toks, i - 2, &["r", "#"]) { i - 2 } else { i }
}

fn provider(name: &str) -> bool {
    matches!(name, "work_root" | "work_root_or" | "folding_root")
}

fn root_source(name: &str) -> bool {
    provider(name) || matches!(name, "folding_volume" | "folding_checked")
}

fn imported_source(path: &[&str], renamed: bool, reexported: bool) -> Option<Source> {
    let (name, parent) = path.split_last()?;
    if path.ends_with(&["process", "id"]) {
        return Some(Source::Pid);
    }
    if path.ends_with(&["env", "temp_dir"]) {
        return Some(Source::Temp);
    }
    if path.ends_with(&["work_root", "VAR"]) {
        return Some(Source::TestRoot);
    }
    let glob = *name == "*";
    if !(glob || renamed || reexported) {
        return None;
    }
    let module = if glob { parent } else { path };
    // The named tail is lexical. It survives a re-export or an alias of the
    // prefix, without resolving the imports that precede this use.
    match module.last().copied()? {
        "process" => Some(Source::Pid),
        "env" => Some(Source::Temp),
        "work_root" if glob => Some(Source::TestRoot),
        root if root_source(root) => Some(Source::Provider),
        _ => None,
    }
}

fn use_name<'a>(toks: &[Token<'a>], i: usize) -> Option<(&'a str, usize)> {
    let at = i + 2 * usize::from(at(toks, i, &["r", "#"]));
    let name = value(toks, at);
    (is_identifier(name) || name == "*").then_some((name, at + 1))
}

/// Walk a use tree with the enclosing path. Each leaf binds its own source.
fn use_tree<'a>(
    toks: &[Token<'a>],
    start: usize,
    path: &mut Vec<&'a str>,
    sources: &mut Vec<(usize, Source)>,
    reexported: bool,
) -> Option<usize> {
    let saved = path.len();
    let mut i = start + usize::from(value(toks, start) == "::");
    loop {
        if value(toks, i) == "{" {
            i += 1;
            while value(toks, i) != "}" {
                i = use_tree(toks, i, path, sources, reexported)?;
                match value(toks, i) {
                    "," => i += 1,
                    "}" => break,
                    _ => return None,
                }
            }
            path.truncate(saved);
            return Some(i + 1);
        }
        let leaf = i;
        let (name, after) = use_name(toks, i)?;
        i = after;
        if value(toks, i) == "::" {
            path.push(name);
            i += 1;
            continue;
        }
        if name != "self" {
            path.push(name);
        }
        let renamed = value(toks, i) == "as";
        if renamed {
            let (_, after) = use_name(toks, i + 1)?;
            i = after;
        }
        if let Some(source) = imported_source(path, renamed, reexported) {
            sources.push((leaf, source));
        }
        path.truncate(saved);
        return Some(i);
    }
}

type Sources = Vec<(usize, Source)>;

fn after_visibility(toks: &[Token<'_>], i: usize) -> usize {
    if value(toks, i) != "pub" {
        i
    } else if value(toks, i + 1) == "(" {
        skip_balanced(toks, i + 1, "(", ")")
    } else {
        i + 1
    }
}

fn use_sources(toks: &[Token<'_>], start: usize, reexported: bool) -> Option<(usize, Sources)> {
    let mut sources = Vec::new();
    let end = use_tree(toks, start, &mut Vec::new(), &mut sources, reexported)?;
    (value(toks, end) == ";").then_some((end + 1, sources))
}

/// An exact path placed as the first argument of either Scratch constructor.
fn scratch_provider(toks: &[Token<'_>], i: usize) -> bool {
    if value(toks, i + 1) != "," {
        return false;
    }
    let mut start = raw_start(toks, i);
    while let Some(sep) = start.checked_sub(1).filter(|&n| value(toks, n) == "::") {
        let Some(before) = sep.checked_sub(1).filter(|&n| is_identifier(value(toks, n))) else {
            start = sep;
            break;
        };
        start = raw_start(toks, before);
    }
    start >= 4
        && at(toks, start - 4, &["Scratch", "::"])
        && matches!(value(toks, start - 2), "from_root" | "from_cargo_root")
        && value(toks, start - 1) == "("
}

fn direct_env_key(toks: &[Token<'_>], i: usize) -> bool {
    if i < 3 || value(toks, i - 1) != "(" {
        return false;
    }
    let method = i - 2;
    let Some(dot) = raw_start(toks, method).checked_sub(1) else { return false };
    if value(toks, dot) != "." {
        return false;
    }
    match value(toks, method) {
        "env" => value(toks, i + 1) == "," && !matches!(value(toks, i + 2), "" | ")"),
        "env_remove" => at(toks, i + 1, &[")"]) || at(toks, i + 1, &[",", ")"]),
        _ => false,
    }
}

fn source(toks: &[Token<'_>], i: usize) -> Option<Source> {
    let name = value(toks, i);
    let prev = |n: usize| n.checked_sub(1).map_or("", |before| value(toks, before));
    if root_source(name) && value(toks, i + 1) != "::" {
        let before = prev(raw_start(toks, i));
        if matches!(before, "fn" | "mod") {
            return None;
        }
        if value(toks, i + 1) == "(" {
            return Some(Source::WorkRoot);
        }
        return (!provider(name) || !scratch_provider(toks, i)).then_some(Source::Provider);
    }
    if env_macro(toks, i, "CARGO_TARGET_TMPDIR") {
        // The direct Cargo fallback is part of the single work_root_or source.
        let direct_fallback = i >= 2
            && at(toks, i - 2, &["work_root_or", "("])
            && (at(toks, i + 5, &[")"]) || at(toks, i + 5, &[",", ")"]));
        return (!direct_fallback).then_some(Source::Cargo);
    }
    let start = raw_start(toks, i);
    if start >= 2 {
        let path_tail = (value(toks, start - 2), value(toks, start - 1), name);
        match path_tail {
            ("work_root", "::", "VAR") => return Some(Source::TestRoot),
            ("env", "::", "temp_dir") => return Some(Source::Temp),
            ("process", "::", "id") => return Some(Source::Pid),
            _ => {}
        }
    }
    (literal_eq(name, "SLIP_TEST_ROOT") && !direct_env_key(toks, i)).then_some(Source::TestRoot)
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

fn justified(reason: &str, funcs: &[(Range<usize>, bool)], at: usize, source: Source) -> bool {
    let Some((kind, explanation)) = reason.split_once(": ") else { return false };
    !explanation.trim().is_empty()
        && match kind {
            "atomic sequence" => {
                funcs.iter().rfind(|(range, _)| range.contains(&at)).is_some_and(|f| f.1)
            }
            "one case owner" | "never written" => true,
            "not a path" => source == Source::Pid,
            "tool allocates" => explanation.split_once(": ").is_some_and(|(tool, why)| {
                tool.starts_with(|c: char| c.is_ascii_alphabetic())
                    && tool
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '.'))
                    && !why.trim().is_empty()
            }),
            _ => false,
        }
}

fn inspect(
    path: &str,
    toks: &[Token<'_>],
    comments: &[Token<'_>],
    ranges: &[Range<usize>],
) -> Vec<Violation> {
    let funcs = if comments.iter().any(|c| c.text.starts_with("// test-scratch: atomic sequence: "))
    {
        functions(toks)
    } else {
        Vec::new()
    };
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    let mut record = |i, source: Source| {
        if !ranges.iter().any(|range| range.contains(&i)) {
            return;
        }
        let tok = &toks[i];
        let reason = comments
            .binary_search_by_key(&(tok.line - 1), |c| c.line)
            .ok()
            .and_then(|index| comments[index].text.strip_prefix(MARKER));
        if reason.is_some_and(|reason| justified(reason, &funcs, i, source))
            && used.insert(tok.line)
        {
            return;
        }
        out.push(Violation::new(
            path,
            Some(tok.line),
            LINT,
            format!("{}; use Scratch or justify with `{MARKER}<reason>` above", source.message()),
        ));
    };
    let mut i = 0;
    while i < toks.len() {
        let import = match toks[i].text {
            "use" => Some(i),
            "pub" => Some(after_visibility(toks, i)).filter(|&item| value(toks, item) == "use"),
            _ => None,
        };
        if let Some(item) = import
            && let Some((end, sources)) = use_sources(toks, item + 1, item != i)
        {
            for (i, source) in sources {
                record(i, source);
            }
            i = end;
            continue;
        }
        if let Some(source) = source(toks, i) {
            record(i, source);
        }
        i += 1;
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
            let item = after_visibility(self.toks, i);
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

/// Out-of-line modules named by a Rust file included in a test crate.
pub(super) fn linked_test_modules(path: &Path, toks: &[Token<'_>]) -> Vec<String> {
    let mut scopes = Scopes { toks, ranges: Vec::new(), external: Vec::new() };
    scopes.walk(0..toks.len(), &module_dir(path), path.parent().expect("Rust source parent"), true);
    scopes.external.iter().filter_map(|child| module_key(child)).collect()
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
            [
                "process",
                "env",
                "work_root",
                "folding_root",
                "folding_volume",
                "folding_checked",
                "SLIP_TEST_ROOT",
                "mod",
                "\\x",
                "\\u{",
                "\\\n",
                "\\\r\n",
            ]
            .iter()
            .any(|s| text.contains(s))
        } else {
            text.contains("test")
        }) {
            continue;
        }
        let mut comments = Vec::new();
        let toks = tokens_with_line_comments(&text, &mut comments);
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
            out.insert(path.clone(), inspect(&path, &toks, &comments, &scopes.ranges));
        }
    }
    out.into_values().flatten().collect()
}
