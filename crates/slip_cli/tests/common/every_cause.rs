//! The masking audit of the `slip_cli` runners (WP-341, `spec/digest.md`
//! §14 "Every cause"; `spec/verify.md`, `what` of an indeterminate
//! finding).
//!
//! A runner gives each case's report to [`check`]. The sides of its
//! `indeterminate` and `derived_indeterminate` findings whose `what` lists
//! more than one cause must be exactly the lines [`FILE`] holds for the
//! runner and the case, each with every cause in order. A cause that a
//! first cause hides again fails the case, and so does a new one, until
//! the file names it.
//!
//! With `SLIP_EVERY_CAUSE_OUT=<path>` a runner appends the case's lines to
//! `<path>` instead, in the file's form, to write the file anew.

#![allow(dead_code, reason = "each runner uses a part")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use slip_model::json::Value;

/// The file of the pinned lines, under `tests/`.
pub const FILE: &str = "every-cause.txt";

/// The kinds of finding whose `what` is the key's causes.
const INDETERMINATE: [&str; 2] = ["indeterminate", "derived_indeterminate"];

/// Each side of an indeterminate finding of `report` whose `what` lists
/// several causes, as `<side>`, `<kind> <name>` and the `what`, separated
/// by tabs.
pub fn lines(report: &Value) -> BTreeSet<String> {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let groups = report
        .get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(Value::as_array)
        .unwrap_or_default();
    let mut out = BTreeSet::new();
    for g in groups {
        let kind = text(g, "kind");
        if !INDETERMINATE.contains(&kind.as_str()) {
            continue;
        }
        for side in ["pre", "post"] {
            let what = g.get("where").and_then(|w| w.get(side)).map(|s| text(s, "what"));
            if let Some(what) = what.filter(|w| w.contains("; ")) {
                out.insert(format!("{side}\t{kind} {}\t{what}", text(g, "name")));
            }
        }
    }
    out
}

/// The lines of [`FILE`] by runner and case: `<runner>`, `<case>`, then a
/// line of [`lines`], separated by tabs.
fn file() -> &'static BTreeMap<(String, String), BTreeSet<String>> {
    static FILE_LINES: std::sync::OnceLock<BTreeMap<(String, String), BTreeSet<String>>> =
        std::sync::OnceLock::new();
    FILE_LINES.get_or_init(|| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(FILE);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut out: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        for line in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let mut f = line.splitn(3, '\t');
            if let (Some(runner), Some(case), Some(rest)) = (f.next(), f.next(), f.next()) {
                out.entry((runner.to_owned(), case.to_owned()))
                    .or_default()
                    .insert(rest.to_owned());
            }
        }
        out
    })
}

/// The case of a report written under `dir`: the path of `dir` from its
/// scratch directory (`<label>-<pid>-<serial>`, `tests/common/scratch.rs`)
/// without the `-<pid>-<serial>`, then `#<n>`, `n` counting the reports
/// this process has checked under `dir`, this one included.
pub fn case_of(dir: &Path) -> String {
    static SEEN: Mutex<BTreeMap<PathBuf, u32>> = Mutex::new(BTreeMap::new());
    // test-scratch: not a path: the PID is stripped from a scratch directory's name.
    let pid = format!("-{}-", std::process::id());
    let parts: Vec<String> =
        dir.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let scratch = |c: &str| {
        c.rfind(&pid).filter(|&i| {
            let serial = &c[i + pid.len()..];
            !serial.is_empty() && serial.bytes().all(|b| b.is_ascii_digit())
        })
    };
    let name = match parts.iter().rposition(|c| scratch(c).is_some()) {
        Some(i) => {
            let label = &parts[i][..scratch(&parts[i]).unwrap_or_default()];
            std::iter::once(label)
                .chain(parts[i + 1..].iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("/")
        }
        None => parts.last().cloned().unwrap_or_default(),
    };
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let n = seen.entry(dir.to_path_buf()).or_insert(0);
    *n += 1;
    format!("{name}#{n}")
}

/// The pinned lines of `runner` whose case satisfies `keep`.
pub fn pinned(runner: &str, keep: impl Fn(&str) -> bool) -> BTreeSet<String> {
    file()
        .iter()
        .filter(|((r, c), _)| r == runner && keep(c))
        .flat_map(|((_, c), ls)| ls.iter().map(move |l| format!("{c}\t{l}")))
        .collect()
}

/// `report`'s [`lines`] for `case` of `runner` against [`FILE`].
pub fn check(runner: &str, case: &str, report: &Value) -> Result<(), String> {
    let got: BTreeSet<String> = lines(report).into_iter().map(|l| format!("{case}\t{l}")).collect();
    compare(runner, &got, &pinned(runner, |c| c == case))
}

/// The lines `got` of `runner`'s cases against `want`, the pinned lines of
/// the same cases; with `SLIP_EVERY_CAUSE_OUT`, `got` is appended to that
/// file instead.
pub fn compare(
    runner: &str,
    got: &BTreeSet<String>,
    want: &BTreeSet<String>,
) -> Result<(), String> {
    if let Some(path) = std::env::var_os("SLIP_EVERY_CAUSE_OUT") {
        use std::io::Write as _;
        let mut text = String::new();
        for l in got {
            text.push_str(runner);
            text.push('\t');
            text.push_str(l);
            text.push('\n');
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.to_string_lossy()))?;
        return f.write_all(text.as_bytes()).map_err(|e| e.to_string());
    }
    if got == want {
        return Ok(());
    }
    let missing: Vec<&String> = want.difference(got).collect();
    let extra: Vec<&String> = got.difference(want).collect();
    Err(format!(
        "{runner}: the indeterminate findings with several causes differ from `tests/{FILE}`\n\
         expected but not seen: {missing:#?}\nseen but not expected: {extra:#?}"
    ))
}
