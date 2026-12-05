//! The `oracle-spawn` lint (`spec/harness.md` §3, WP-283): no test crate
//! spawns a C or C++ compiler but through `tests/common/oracle.rs`, the one
//! constructor of a clang oracle process in test crates (Design 257r D1),
//! whose `clang++-19` the gate's `test` and `kiln` steps identify.
//!
//! In every `.rs` file under `crates/*/tests/` and `tests/common/` but
//! `tests/common/oracle.rs`, a `Command::new(…)` (any path ending in an
//! identifier that ends in `Command`) is a violation when its argument names
//! a compiler: a string literal naming one (`clang`, `gcc` or `g++` in it, or
//! exactly `cc`, `c++` or `cxx`), an identifier with a `_`-separated part
//! that is `cc`, `cxx`, `gcc`, `gxx`, `compiler` or `compilers`, or starts
//! with `clang` (any case), or a name the file binds with `const`, `static`
//! or `let` directly to such a literal. A compiler reached under another
//! name is not seen: the limit is written in §3.

use std::path::Path;

use super::Violation;
use super::rust_tokens::{Token, tokens_with_strings};
use crate::repo::Repo;

const LINT: &str = "oracle-spawn";

/// The constructor itself.
const CONSTRUCTOR: &str = "tests/common/oracle.rs";

/// Whether `path` is a checked `.rs` file.
fn checked_file(path: &str) -> bool {
    let rs = Path::new(path).extension().is_some_and(|e| e == "rs");
    let in_crate_tests = path
        .strip_prefix("crates/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, inside)| inside.starts_with("tests/"));
    rs && path != CONSTRUCTOR && (in_crate_tests || path.starts_with("tests/common/"))
}

/// The contents of a string literal token (prefix, hashes and quotes
/// dropped), if `text` is one.
fn literal(text: &str) -> Option<&str> {
    let start = text.find('"')?;
    let prefix = &text[..start];
    if !prefix.chars().all(|c| matches!(c, 'r' | 'b' | 'c' | '#')) {
        return None;
    }
    let end = text.rfind('"')?;
    (end > start).then(|| &text[start + 1..end])
}

/// Whether a string literal's contents name a compiler.
fn names_compiler(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    l.contains("clang")
        || l.contains("gcc")
        || l.contains("g++")
        || matches!(l.as_str(), "cc" | "c++" | "cxx")
}

/// Whether an identifier names a compiler.
fn compiler_ident(word: &str) -> bool {
    word.to_ascii_lowercase().split('_').any(|part| {
        matches!(part, "cc" | "cxx" | "gcc" | "gxx" | "compiler" | "compilers")
            || part.starts_with("clang")
    })
}

fn is_ident(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c == '_' || c.is_alphabetic())
}

/// The names `const`, `static` or `let` bind directly to a compiler literal.
fn bound_to_compiler<'a>(toks: &[Token<'a>]) -> Vec<&'a str> {
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if !matches!(t.text, "const" | "static" | "let") {
            continue;
        }
        let mut j = i + 1;
        if toks.get(j).is_some_and(|t| t.text == "mut") {
            j += 1;
        }
        let Some(name) = toks.get(j).map(|t| t.text).filter(|n| is_ident(n)) else { continue };
        // To the `=` of this binding (a type may come between), then its
        // first token.
        let Some(eq) = toks[j..].iter().take(16).position(|t| matches!(t.text, "=" | ";")) else {
            continue;
        };
        if toks[j + eq].text != "=" {
            continue;
        }
        if toks.get(j + eq + 1).and_then(|t| literal(t.text)).is_some_and(names_compiler) {
            out.push(name);
        }
    }
    out
}

/// The 1-based lines of every `…Command::new(…)` in `text` whose argument
/// names a compiler.
fn bad_lines(text: &str) -> Vec<usize> {
    let toks = tokens_with_strings(text);
    let bound = bound_to_compiler(&toks);
    let mut out = Vec::new();
    for i in 0..toks.len() {
        let head = &toks[i..];
        let [ty, colons, new, open, ..] = head else { break };
        if !(ty.text.ends_with("Command")
            && is_ident(ty.text)
            && colons.text == "::"
            && new.text == "new"
            && open.text == "(")
        {
            continue;
        }
        let mut depth = 0usize;
        let mut bad = false;
        for t in &head[3..] {
            match t.text {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                w if literal(w).is_some_and(names_compiler) => bad = true,
                w if is_ident(w) && (compiler_ident(w) || bound.contains(&w)) => bad = true,
                _ => {}
            }
        }
        if bad {
            out.push(ty.line);
        }
    }
    out
}

/// `oracle-spawn`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for path in repo.files().filter(|f| checked_file(f)) {
        let Some(text) = repo.read(path) else { continue };
        for line in bad_lines(&text) {
            out.push(Violation::new(
                path,
                Some(line),
                LINT,
                "spawns a compiler with `Command::new`; build the process with \
                 `tests/common/oracle.rs` (`oracle::command`, `oracle::link`), the \
                 constructor whose clang the gate identifies (spec/harness.md §2)",
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_compiler_arguments_only() {
        let src = "\
const CLANG: &str = \"clang++-19\";
fn f(cc: &Path, exe: &Path) {
    Command::new(CLANG).arg(\"-v\");
    std::process::Command::new(\"clang++-19\");
    Command::new(cc);
    Command::new(&real_clang);
    OsCommand::new(\"g++\");
    let tool = \"cc\";
    Command::new(tool);
    Command::new(exe);
    Command::new(SLIP).arg(\"clang++-19\");
    Command::new(\"patch\");
    TransformCommand::new(resource_include(), &author, file);
    Command::new(std::env::current_exe().unwrap());
    // Command::new(\"clang\")
}
";
        assert_eq!(bad_lines(src), [3, 4, 5, 6, 7, 9]);
    }

    #[test]
    fn files() {
        assert!(checked_file("crates/slip_cli/tests/g1.rs"));
        assert!(checked_file("crates/slip_refactor/tests/wp234_holds/cases.rs"));
        assert!(checked_file("tests/common/executable.rs"));
        assert!(!checked_file("tests/common/oracle.rs"));
        assert!(!checked_file("crates/slip_cli/src/main.rs"));
        assert!(!checked_file("xtask/tests/ci.rs"));
        assert!(!checked_file("crates/slip_cli/tests/data/a.cpp"));
    }
}
