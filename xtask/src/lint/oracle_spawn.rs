//! The `oracle-spawn` lint (`spec/harness.md` §3, WP-283): no test crate
//! spawns a C or C++ compiler but through `tests/common/oracle.rs`, the one
//! constructor of a clang oracle process in test crates (Design 257r D1),
//! whose `clang++-19` the gate's `test` and `kiln` steps identify.
//!
//! It is a tripwire over names, not a dataflow proof (§3.2). In every `.rs`
//! file under `crates/*/tests/` and `tests/common/` but
//! `tests/common/oracle.rs`, a `Command::new(…)` (any path ending in an
//! identifier that ends in `Command`, or a name a `use … Command as X`
//! gives it) is a violation when
//! - its argument names a compiler: a string literal naming one (`clang`,
//!   `gcc` or `g++` in it, or exactly `cc`, `c++` or `cxx`), an identifier
//!   with a `_`-separated part that is `cc`, `cxx`, `gcc`, `gxx`,
//!   `compiler` or `compilers`, or starts with `clang` (any case), or a
//!   name the file binds with `const`, `static` or `let` to an expression
//!   holding such a literal or a call of `oracle::find`, `oracle::find_on`
//!   or `oracle::clangxx`;
//! - it starts a launcher (`env`, `sh`, `bash`, `dash`, `zsh`, `exec`,
//!   `nice`, `timeout`, `xargs`) and a string literal of the same statement
//!   names a compiler;
//! - the file calls `oracle::find`, `oracle::find_on` or `oracle::clangxx`
//!   (it holds a compiler's path) and the argument is anything but what
//!   cannot be a compiler: a string literal naming none, `env!(…)` or a
//!   `const`/`static` bound to it, or `std::env::current_exe()`. Other
//!   processes there go through a constructor: `oracle::command` and
//!   `oracle::link` (the oracle), `oracle::subject` (a compiler a test
//!   examines), `oracle::non_compiler` (anything else).
//!
//! `oracle::user_config_premise` (the oracle reading configuration files) is
//! a violation anywhere but in `config_dirs_refused` of
//! `crates/slip_cli/tests/g1.rs`, the one premise it is for.
//!
//! In every script under `crates/*/tests/` (`.sh`, `.bash`, `.zsh`, `.py`,
//! `.pl`), a line is a violation when a word outside quotes and comments
//! names a compiler (as a literal above, after its last `/`), or when it
//! runs `sh -c`, `bash -c` or `eval` and any of its text names one: a script
//! is handed the oracle's path and runs it in the constructor's shape.

use std::path::Path;

use super::Violation;
use super::rust_tokens::{Token, tokens_with_strings};
use crate::repo::Repo;

const LINT: &str = "oracle-spawn";

/// The constructor itself.
const CONSTRUCTOR: &str = "tests/common/oracle.rs";

/// The constructor whose one use is a premise test, and that test.
const PREMISE: &str = "user_config_premise";
const PREMISE_FILE: &str = "crates/slip_cli/tests/g1.rs";
const PREMISE_FN: &str = "config_dirs_refused";

/// The extensions of the scripts read.
const SCRIPTS: [&str; 5] = ["sh", "bash", "zsh", "py", "pl"];

/// Programs that start the program their arguments name.
const LAUNCHERS: [&str; 9] =
    ["env", "sh", "bash", "dash", "zsh", "exec", "nice", "timeout", "xargs"];

/// The `oracle::` functions that return a compiler's path.
const FINDERS: [&str; 3] = ["find", "find_on", "clangxx"];

fn in_test_tree(path: &str) -> bool {
    let in_crate_tests = path
        .strip_prefix("crates/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, inside)| inside.starts_with("tests/"));
    in_crate_tests || path.starts_with("tests/common/")
}

fn extension(path: &str) -> Option<&str> {
    Path::new(path).extension().and_then(|e| e.to_str())
}

/// Whether `path` is a checked `.rs` file.
fn checked_file(path: &str) -> bool {
    extension(path) == Some("rs") && path != CONSTRUCTOR && in_test_tree(path)
}

/// Whether `path` is a checked script.
fn checked_script(path: &str) -> bool {
    extension(path).is_some_and(|e| SCRIPTS.contains(&e)) && in_test_tree(path)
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

/// Whether `toks[i..]` starts `oracle::<one of FINDERS>`.
fn finder_at(toks: &[Token<'_>], i: usize) -> bool {
    matches!(toks.get(i..i + 3), Some([o, c, f])
        if o.text == "oracle" && c.text == "::" && FINDERS.contains(&f.text))
}

/// The index of the `;` (or the closing bracket) that ends the expression
/// starting at `start`, or `toks.len()`.
fn expression_end(toks: &[Token<'_>], start: usize) -> usize {
    let mut depth = 0usize;
    for (k, t) in toks.iter().enumerate().skip(start) {
        match t.text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                if depth == 0 {
                    return k;
                }
                depth -= 1;
            }
            ";" if depth == 0 => return k,
            _ => {}
        }
    }
    toks.len()
}

/// What a `const`, `static` or `let` binds a name to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    /// An expression holding a compiler literal or an `oracle::` finder.
    Compiler,
    /// `env!(…)` or a literal naming no compiler: never a compiler.
    NotCompiler,
}

/// The names `const`, `static` or `let` bind, by what they are bound to.
fn bindings<'a>(toks: &[Token<'a>]) -> Vec<(&'a str, Bound)> {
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
        // To the `=` of this binding (a type may come between).
        let Some(eq) = toks[j..].iter().take(16).position(|t| matches!(t.text, "=" | ";")) else {
            continue;
        };
        if toks[j + eq].text != "=" {
            continue;
        }
        let start = j + eq + 1;
        let end = expression_end(toks, start);
        let expr = &toks[start..end];
        if expr.iter().any(|t| literal(t.text).is_some_and(names_compiler))
            || (start..end).any(|k| finder_at(toks, k))
        {
            out.push((name, Bound::Compiler));
        } else if not_compiler(expr, &[]) {
            out.push((name, Bound::NotCompiler));
        }
    }
    out
}

/// Whether an argument cannot be a compiler: a literal naming none,
/// `env!(…)`, `std::env::current_exe()…`, or a name `bound` to one of those.
fn not_compiler(arg: &[Token<'_>], bound: &[(&str, Bound)]) -> bool {
    let texts: Vec<&str> = arg.iter().map(|t| t.text).collect();
    match texts.as_slice() {
        [one] if literal(one).is_some() => !names_compiler(literal(one).unwrap_or("")),
        [one] => bound.iter().any(|(n, b)| n == one && *b == Bound::NotCompiler),
        ["env", "!", "(", ..] | ["std", "::", "env", "::", "current_exe", "(", ")", ..] => true,
        _ => false,
    }
}

/// The names `use … Command as X` gives `Command`.
fn aliases<'a>(toks: &[Token<'a>]) -> Vec<&'a str> {
    toks.windows(3)
        .filter(|w| w[0].text.ends_with("Command") && w[1].text == "as" && is_ident(w[2].text))
        .map(|w| w[2].text)
        .collect()
}

/// The 1-based lines of every violating `…Command::new(…)` in `text`.
fn bad_lines(text: &str) -> Vec<usize> {
    let toks = tokens_with_strings(text);
    let bound = bindings(&toks);
    let alias = aliases(&toks);
    let holds_compiler = (0..toks.len()).any(|k| finder_at(&toks, k));
    let mut out = Vec::new();
    for i in 0..toks.len() {
        let head = &toks[i..];
        let [ty, colons, new, open, ..] = head else { break };
        if !(is_ident(ty.text)
            && (ty.text.ends_with("Command") || alias.contains(&ty.text))
            && colons.text == "::"
            && new.text == "new"
            && open.text == "(")
        {
            continue;
        }
        let close = expression_end(&toks, i + 4);
        let arg = &toks[i + 4..close];
        let names = arg.iter().any(|t| {
            literal(t.text).is_some_and(names_compiler)
                || (is_ident(t.text)
                    && (compiler_ident(t.text)
                        || bound.iter().any(|(n, b)| *n == t.text && *b == Bound::Compiler)))
        }) || (i + 4..close).any(|k| finder_at(&toks, k));
        let via_launcher =
            matches!(arg, [one] if literal(one.text).is_some_and(|l| LAUNCHERS.contains(&l)));
        let launches = via_launcher && {
            let end = expression_end(&toks, close + 1);
            toks[close..end].iter().any(|t| literal(t.text).is_some_and(names_compiler))
        };
        let unproven = holds_compiler && !not_compiler(arg, &bound);
        if names || launches || unproven {
            out.push(ty.line);
        }
    }
    out
}

/// The 1-based lines of `text` (a test file at `path`) that use
/// [`PREMISE`] outside [`PREMISE_FN`] of [`PREMISE_FILE`].
fn premise_lines(path: &str, text: &str) -> Vec<usize> {
    let toks = tokens_with_strings(text);
    let mut function = "";
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        if t.text == "fn"
            && let Some(name) = toks.get(i + 1)
        {
            function = name.text;
        }
        if t.text == PREMISE && !(path == PREMISE_FILE && function == PREMISE_FN) {
            out.push(t.line);
        }
    }
    out
}

/// A word of a script outside quotes and comments, with its line.
struct Word {
    text: String,
    line: usize,
}

/// The unquoted words of a script (`'…'`, `"…"` and `` `…` `` spans, which
/// may run over lines, and `#` comments are left out; a backslash escapes
/// the next character). A tripwire: a compiler inside `"$(…)"` is not seen.
fn script_words(text: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut line = 1usize;
    let mut quote: Option<char> = None;
    let mut chars = text.chars().peekable();
    // The character before `c` outside quotes (`#` starts a comment only
    // after a blank or `;`, not in `${#…}` or `$#`).
    let mut prev = '\n';
    let flush = |word: &mut String, out: &mut Vec<Word>, line: usize| {
        if !word.is_empty() {
            out.push(Word { text: std::mem::take(word), line });
        }
    };
    while let Some(c) = chars.next() {
        let before = std::mem::replace(&mut prev, c);
        if let Some(q) = quote {
            if c == '\\' && q != '\'' {
                if chars.next() == Some('\n') {
                    line += 1;
                }
            } else if c == q {
                quote = None;
            } else if c == '\n' {
                line += 1;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                flush(&mut word, &mut out, line);
                quote = Some(c);
            }
            '#' if word.is_empty() && (before.is_whitespace() || before == ';') => {
                while chars.peek().is_some_and(|&n| n != '\n') {
                    chars.next();
                }
            }
            '\\' => {
                if chars.next() == Some('\n') {
                    flush(&mut word, &mut out, line);
                    line += 1;
                }
            }
            '\n' => {
                flush(&mut word, &mut out, line);
                line += 1;
            }
            c if c.is_whitespace() || "();|&<>{}=$".contains(c) => flush(&mut word, &mut out, line),
            c => word.push(c),
        }
    }
    flush(&mut word, &mut out, line);
    out
}

/// The 1-based lines of a script that start a compiler.
fn script_lines(text: &str) -> Vec<usize> {
    let words = script_words(text);
    // A word after `-x` is a language (`-x c++`), not a program.
    let mut out: Vec<usize> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            names_compiler(w.text.rsplit('/').next().unwrap_or(&w.text))
                && !(*i > 0 && words[i - 1].text == "-x")
        })
        .map(|(_, w)| w.line)
        .collect();
    for (i, l) in text.lines().enumerate() {
        let shell = l.contains("sh -c") || l.contains("eval ");
        if shell && names_compiler(l) {
            out.push(i + 1);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// `oracle-spawn`.
pub fn check(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for path in repo.files() {
        let rust = checked_file(path);
        if !rust && !checked_script(path) {
            continue;
        }
        let Some(text) = repo.read(path) else { continue };
        if rust {
            for line in bad_lines(&text) {
                out.push(Violation::new(
                    path,
                    Some(line),
                    LINT,
                    "spawns a compiler with `Command::new`, or a process with it in a file \
                     that holds a compiler's path; build the process with \
                     `tests/common/oracle.rs` (`oracle::command`, `oracle::link`, \
                     `oracle::subject`, `oracle::non_compiler`), whose clang the gate \
                     identifies (spec/harness.md §2)",
                ));
            }
            for line in premise_lines(path, &text) {
                out.push(Violation::new(
                    path,
                    Some(line),
                    LINT,
                    "`oracle::user_config_premise` reads configuration files; it is only for \
                     `config_dirs_refused` in crates/slip_cli/tests/g1.rs",
                ));
            }
        } else {
            for line in script_lines(&text) {
                out.push(Violation::new(
                    path,
                    Some(line),
                    LINT,
                    "a test script starts a compiler; pass it the oracle's path from \
                     `oracle::clangxx()` and run that in the constructor's shape \
                     (`env -i TMPDIR=…`, `--no-default-config`, `-fno-crash-diagnostics`; \
                     spec/harness.md §6.4)",
                ));
            }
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

    /// The review's evasions (fix round 1, SF-3): each line starts the
    /// oracle without the constructor.
    #[test]
    fn flags_the_review_evasions() {
        let src = "\
use std::process::Command as Cmd;
fn a(tmp: &std::path::Path) {
    let bin = oracle::clangxx();
    std::process::Command::new(&bin).arg(\"-fsyntax-only\");
    let p = std::path::PathBuf::from(\"/usr/bin/clang++-19\");
    std::process::Command::new(&p).arg(\"-fsyntax-only\");
    std::process::Command::new(\"env\").arg(\"clang++-19\").arg(\"-fsyntax-only\");
    std::process::Command::new(\"sh\").args([\"-c\", \"clang++-19 -fsyntax-only t.cpp\"]);
    Cmd::new(\"clang++-19\").arg(\"-fsyntax-only\");
    let found = oracle::find(&[\"clang++-19\"]).unwrap();
    std::process::Command::new(found).arg(\"-fsyntax-only\");
}
";
        assert_eq!(bad_lines(src), [4, 6, 7, 8, 9, 11]);
    }

    /// Without an `oracle::` finder in the file, the neighbouring legitimate
    /// spawns pass; with one, only what cannot be a compiler does.
    #[test]
    fn a_file_holding_a_compiler_path_proves_every_spawn() {
        let plain = "\
const SLIP: &str = env!(\"CARGO_BIN_EXE_slip\");
fn a(dir: &Path) {
    Command::new(SLIP).arg(\"x\");
    Command::new(slip_bin());
    Command::new(dir.join(\"a.out\"));
    Command::new(\"env\").arg(\"FOO=1\").arg(SLIP);
    Command::new(\"sh\").args([\"-c\", \"true\"]);
}
";
        assert_eq!(bad_lines(plain), Vec::<usize>::new());
        let holding = format!("{plain}fn b() {{ let _ = oracle::find_on(None, \"x\"); }}\n");
        // `slip_bin()` and `dir.join(…)` are not proven; `SLIP`, `env`, `sh`
        // and their literals are.
        assert_eq!(bad_lines(&holding), [4, 5]);
        let current = "fn c() { let c = oracle::clangxx(); \
                       Command::new(std::env::current_exe().unwrap()); \
                       Command::new(env!(\"CARGO_BIN_EXE_slip\")); }\n";
        assert_eq!(bad_lines(current), Vec::<usize>::new());
    }

    #[test]
    fn the_config_premise_only_in_its_test() {
        let src = "fn config_dirs_refused() {\n    oracle::user_config_premise(&c);\n}\n\
                   fn other() {\n    oracle::user_config_premise(&c);\n}\n";
        assert_eq!(premise_lines(PREMISE_FILE, src), [5]);
        assert_eq!(premise_lines("crates/slip_cli/tests/x.rs", src), [2, 5]);
    }

    #[test]
    fn scripts() {
        let src = "#!/usr/bin/env bash
# clang++-19 in a comment
oracle() { env -i TMPDIR=\"$TMPDIR\" \"$ORACLE\" --no-default-config \"$@\"; }
awk '
  /^(clang[^:]*: )?error/ { fail($0) }
' log
printf '%s: clang++-19 failed\\n' \"$mode\" >&2
clang++-19 -E -dM -x c++ t.cpp
  /usr/bin/g++ \\
    t.cpp
if ! env -i gcc t.c; then :; fi
sh -c \"clang -v\"
x=\"$(echo hi)\" # gcc
";
        assert_eq!(script_lines(src), [8, 9, 11, 12]);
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
        assert!(checked_script("crates/slip_digest/tests/head_coverage/k7-partial/prove-clang.sh"));
        assert!(checked_script("crates/slip_digest/tests/gen/types.py"));
        assert!(!checked_script("crates/slip_digest/tests/data/a.cpp"));
        assert!(!checked_script("xtask/tests/fixtures/x.sh"));
    }
}
