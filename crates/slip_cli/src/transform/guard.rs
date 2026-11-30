//! Guard G1 (`spec/edits.md` §4.2; `docs/design/10-insertion-lexical-obligations.md`
//! §3; WP-174 package I0): an edit set with an insertion edit is refused
//! when any observer of the plan, selected or not, has a command-line
//! argument or a main file by which clang may know a header unit or a
//! module map.
//!
//! Why: after an `import` at top level, anywhere on a line or from a
//! macro, clang 19 with C++20 modules lexes a header name. A translation
//! unit clang compiles keeps that header name only when a module is known
//! for the header, through a module map or a header-unit module file.
//! Of the ways clang 19 learns of those, these arguments are the only
//! ones a plan records in full; without them, apply's reading of
//! `import` (a line directive only) is clang's. The ways G1 does not see
//! (an implicit PCH next to an `-include`, default configuration files,
//! the environment) are safe today because Kiln does not parse such an
//! observer cleanly (rejected or diagnosed), so it is unparsed and the
//! run `incomplete` unless `--allow-unparsed`; an observer that is not
//! selected is never parsed, and the run is `partial`, acted on only with
//! `--allow-partial` (`spec/edits.md` §4.2). G1 is
//! decided from the plan alone: no Kiln, no lexing, no file system. It
//! leaves with apply's scanner (design 10 §8), not before.
//!
//! The decision is [`header_units`]; [`argument`] and [`main_file`] are
//! its two halves, public for the table test. `reduce_round` gives it to
//! reduce, which refuses the set with `header_units` (every set reduced
//! from shards: `reduce` and `rename`); `check` refuses a set given whole
//! that G1 would have refused, before apply builds anything.

use slip_model::Plan;
use slip_model::editset::{EditSet, FIRST_MAX, SetState};
use slip_reduce::HeaderUnits;

/// The prefixes of G1's `-f` families: `-fmodule` covers `-fmodules`,
/// `-fmodules-ts`, `-fmodule-file`, `-fmodule-map-file`, `-fmodule-header`,
/// `-fmodule-name` and `-fmodules-cache-path` (intended).
pub const PREFIXES: &[&str] = &[
    "-fmodule",
    "-fimplicit-module",
    "-fprebuilt-module",
    "-fprebuilt-implicit-modules",
    "-fbuiltin-module-map",
    "-fcxx-modules",
];

/// The arguments G1 refuses as they are spelled.
pub const EXACT: &[&str] = &["-Xclang", "-cc1", "-include-pch"];

/// The `-x` languages G1 refuses, by prefix: `c++-module` covers
/// `c++-module-cpp-output`, `c++-header-unit` covers
/// `c++-header-unit-header` and `c++-header-unit-cpp-output`.
pub const LANGUAGES: &[&str] =
    &["c++-module", "c++-header-unit", "c++-user-header", "c++-system-header"];

/// The MSVC-style options G1 refuses, by prefix after one `/` or `-`, in
/// any case (`/headerUnit:quote`, `-translateInclude`, …).
pub const MSVC: &[&str] = &["headerunit", "translateinclude"];

/// The main-file extensions G1 refuses, in any case.
pub const EXTENSIONS: &[&str] = &[".cppm", ".ccm", ".cxxm", ".c++m", ".ixx"];

/// Why G1 names an observer: the argument (or the pair `-x <language>`)
/// or the main file, as spelled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    Argument(Vec<u8>),
    MainFile(Vec<u8>),
}

impl Hit {
    /// The hit for a message.
    pub fn describe(&self) -> String {
        match self {
            Hit::Argument(a) => format!("the argument `{}`", String::from_utf8_lossy(a)),
            Hit::MainFile(m) => format!("the main file `{}`", String::from_utf8_lossy(m)),
        }
    }
}

fn starts_with_ci(s: &[u8], prefix: &str) -> bool {
    s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn ends_with_ci(s: &[u8], suffix: &str) -> bool {
    s.len() >= suffix.len() && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
}

/// `<arg>` of clang-cl's `/clang:<arg>` or `-clang:<arg>` (any case).
fn strip_clang_cl(a: &[u8]) -> Option<&[u8]> {
    let rest = a.strip_prefix(b"/").or_else(|| a.strip_prefix(b"-"))?;
    starts_with_ci(rest, "clang:").then(|| &rest[6..])
}

fn refused_language(language: &[u8]) -> bool {
    LANGUAGES.iter().any(|l| language.starts_with(l.as_bytes()))
}

/// Whether argument `a`, followed by `next` (the argument after it, if
/// any), is one of G1's (`spec/edits.md` §4.2). `-x` and its alias
/// `--language` are read joined (`-xc++-module`, `--language=c++-module`)
/// and separate (`-x c++-module`); `-Wp,` passes each of its comma-separated
/// pieces to the front end as an argument of its own, and each is read
/// as one; every argument that starts with `--config` (`--config`,
/// `--config=`, `--config-user-dir=`, `--config-system-dir=`) names a file
/// of arguments, or a directory clang reads one from, as `@file` does;
/// `-Xclang=<arg>` is `-Xclang`; clang-cl's `/clang:<arg>` is read as
/// `<arg>`.
pub fn argument(a: &[u8], next: Option<&[u8]>) -> bool {
    if a.first() == Some(&b'@') {
        return true;
    }
    if PREFIXES.iter().any(|p| a.starts_with(p.as_bytes())) {
        return true;
    }
    if EXACT.iter().any(|e| a == e.as_bytes()) || a.starts_with(b"-Xclang=") {
        return true;
    }
    // clang-cl's `/clang:<arg>` (or `-clang:`) passes `<arg>` to the driver.
    if let Some(inner) = strip_clang_cl(a) {
        return argument(inner, next.map(|n| strip_clang_cl(n).unwrap_or(n)));
    }
    if a == b"-x" || a == b"--language" {
        return next.is_some_and(refused_language);
    }
    if let Some(language) = a.strip_prefix(b"--language=").or_else(|| a.strip_prefix(b"-x")) {
        return refused_language(language);
    }
    if let Some(pieces) = a.strip_prefix(b"-Wp,") {
        let pieces: Vec<&[u8]> = pieces.split(|&b| b == b',').collect();
        return (0..pieces.len()).any(|i| argument(pieces[i], pieces.get(i + 1).copied()));
    }
    // `--config`, `--config=`, `--config-user-dir=`, `--config-system-dir=`
    // (and anything else spelled so): each makes clang read a file of
    // arguments (review o, SF-o2).
    if a.starts_with(b"--config") {
        return true;
    }
    if let Some(rest) = a.strip_prefix(b"/").or_else(|| a.strip_prefix(b"-")) {
        return MSVC.iter().any(|m| starts_with_ci(rest, m));
    }
    false
}

/// Whether `path` ends in one of G1's main-file extensions, in any case.
pub fn main_file(path: &[u8]) -> bool {
    EXTENSIONS.iter().any(|e| ends_with_ci(path, e))
}

/// G1's hit for one observer, from its command line `argv` (`argv[0]` the
/// compiler) and its main file's real path `main`: the first argument of
/// G1 (an `@file` anywhere, `argv[0]` included), else the main file if
/// its real path ends in a G1 extension, or an input as spelled does (an
/// argument after `argv[0]` that does not start with `-` and ends in one:
/// a link spelled `a.cppm` to a file `a.cpp` is a module unit for clang).
pub fn observer(argv: &[Vec<u8>], main: &[u8]) -> Option<Hit> {
    if let Some(a0) = argv.first()
        && a0.first() == Some(&b'@')
    {
        return Some(Hit::Argument(a0.clone()));
    }
    let rest = argv.get(1..).unwrap_or_default();
    for (i, a) in rest.iter().enumerate() {
        let next = rest.get(i + 1).map(Vec::as_slice);
        if argument(a, next) {
            let mut spelled = a.clone();
            if (a == b"-x" || a == b"--language")
                && let Some(n) = next
            {
                spelled.push(b' ');
                spelled.extend_from_slice(n);
            }
            return Some(Hit::Argument(spelled));
        }
    }
    if main_file(main) {
        return Some(Hit::MainFile(main.to_vec()));
    }
    rest.iter().find(|a| a.first() != Some(&b'-') && main_file(a)).map(|a| Hit::MainFile(a.clone()))
}

/// The observers of `plan` G1 names, in plan order, with their hits.
pub fn hits(plan: &Plan) -> Vec<(usize, Hit)> {
    plan.observers
        .iter()
        .enumerate()
        .filter_map(|(i, o)| observer(&o.command.argv, &o.main.path).map(|h| (i, h)))
        .collect()
}

/// G1's observers of `plan` for reduce: `None` when it names none.
pub fn header_units(plan: &Plan) -> Option<HeaderUnits> {
    let hits = hits(plan);
    if hits.is_empty() {
        return None;
    }
    Some(HeaderUnits {
        observers: hits.len() as u64,
        first: hits.iter().take(FIRST_MAX).map(|(i, _)| plan.observers[*i].id).collect(),
    })
}

/// `check`'s side of G1, for a set given whole (`--edits <file>`, or a set
/// reduced before G1): an accepted set with an insertion edit, of a plan
/// with an observer G1 names, is refused before apply builds anything.
/// The message names the first such observer, its main file and its hit.
pub fn refuses_set(plan: &Plan, set: &EditSet) -> Option<String> {
    if set.state != SetState::Accepted || set.insertions.edits.is_empty() {
        return None;
    }
    let all = hits(plan);
    let (i, hit) = all.first()?;
    let o = &plan.observers[*i];
    Some(format!(
        "the edit set has insertions and {} observer(s) of the plan could know a header unit, \
         first {} ({}: {}): refused by guard G1 (spec/edits.md §4.2; reduce refuses such a set \
         with `header_units`)",
        all.len(),
        o.id,
        String::from_utf8_lossy(&o.main.path),
        hit.describe()
    ))
}
