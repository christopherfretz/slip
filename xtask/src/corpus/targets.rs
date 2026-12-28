//! The breadth target registry, `bench/targets.toml`, and
//! `cargo xtask corpus target list|run|sweep|plot` (`spec/harness.md` §6.6.1,
//! §6.6.2, §6.6.3).
//!
//! A target is one table of the registry: a corpus, a migration (`from`,
//! `to`, an optional policy), an ownership, and a selection, either the
//! union of the link closures of its test binaries (`tests`) or substrings
//! of the translation units' paths (`only`). A table may name a `base` and
//! inherits every key of it but `base`, `tier` and `state`. `target run`
//! runs the migration of `corpus migrate` (§6.6) on the target's selection
//! and records the run in the target's own result file and history file;
//! for a target with tests it also builds and runs them before and after
//! ([`crate::corpus::target_tests`]).
//! The file is read with the line reader of [`crate::lint::manifest`] in the
//! subset of TOML `bench/corpora.toml` uses, with array tables added.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use slip_model::json::{self, Value};
use slip_model::migrate::Policy;

use crate::corpus::asked::{Asked, Witness};
use crate::corpus::build_env::{BuildEnv, Jobserver};
use crate::corpus::closure;
use crate::corpus::generated::{self, Stage};
use crate::corpus::migrate::{self, Database, Env, Failure, Options, Record, TargetRecord};
use crate::corpus::migrate_plot::{self, HistoryPoint};
use crate::corpus::target_tests;
use crate::corpus::{self, Corpus, Layout, find_tool, rows};
use crate::lint::manifest::{self, Entry};
use crate::slip_run;

/// The registry, relative to the repository root.
pub const REGISTRY: &str = "bench/targets.toml";
/// The default history directory, relative to the repository root.
pub const HISTORY_DIR: &str = "bench/history/targets";

pub const USAGE: &str = "\
usage: cargo xtask corpus target list
       cargo xtask corpus target run <target> [--site-ladders] [--judged-control] [--no-old-spelling-aliases] [--judge-rounds <n>] [--passes <n>] [--compiler <as written>=<path>]… [--allow-not-compiled <as written>]… [--allow-not-asked <as written>]… [--publish-unconfirmed <reader>]… [--plan-only]
               [--no-tests] [--iteration] [--reuse-store <dir>] [--keep] [-j <n>] [--slip <path>]
               [--verify-timeout <seconds>] [--history-dir <dir>]
               [--test-timeout <seconds>] [--fresh-baseline] [--assert-flatten-i4]
       cargo xtask corpus target sweep --tier <tier> [-j <n>] [--slip <path>]
               [--verify-timeout <seconds>] [--history-dir <dir>] [--test-timeout <seconds>]
       cargo xtask corpus target plot [--history-dir <dir>]";

/// When a target runs (`spec/harness.md` §6.6.1).
pub const TIERS: [&str; 5] = ["landing", "daily", "nightly", "weekly", "manual"];
/// Where a target stands against the bar.
pub const STATES: [&str; 4] = ["planned", "bring-up", "met", "parked"];

/// The plain keys of a target table.
const KEYS: &[&str] = &[
    "base",
    "corpus",
    "from",
    "to",
    "tests",
    "closure_targets",
    "only",
    "owned",
    "readonly",
    "rebuilt",
    "unobserved",
    "generated",
    "generated_stages",
    "tier",
    "state",
    "max_rounds",
    "residue_budget",
    "jobs",
    "policy",
    "moved",
    "stayed",
    "budget_minutes",
    "budget_rss_gb",
    "why",
    "until",
];

/// The keys a target never inherits from its `base`: what a target is
/// scheduled as and where it stands (and why it is parked) are its own.
const OWN_KEYS: &[&str] = &["base", "tier", "state", "why", "until"];

/// The array tables of a target (`[[<target>.<kind>]]`) and the key that
/// names each entry's subject.
const LISTS: [(&str, &str); 4] =
    [("excluded", "unit"), ("frozen", "unit"), ("patch", "path"), ("expected_diff", "test")];

/// One entry of a target's array table: a subject (a unit, a patch file, a
/// test id), why it is there and the condition that removes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub subject: String,
    pub why: String,
    pub until: String,
    /// `expected_diff` only: the Kiln request or Slip package that owns it.
    pub owner: Option<String>,
    pub line: usize,
}

/// One target, with its base's keys resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub name: String,
    pub base: Option<String>,
    pub corpus: String,
    pub from: String,
    pub to: String,
    /// Test binaries: the selection is the union of their link closures.
    pub tests: Vec<String>,
    /// Extra `CMake` targets whose link closures join the selection and are
    /// built by the judge without running as test binaries.
    pub closure_targets: Vec<String>,
    /// Substrings of a unit's path: the selection without tests.
    pub only: Vec<String>,
    pub owned: Vec<String>,
    pub readonly: Vec<String>,
    pub rebuilt: Vec<String>,
    pub unobserved: Vec<String>,
    /// Generated files and directories under `build/` the target owns
    /// (WP-586 §1); empty: none, and the run is as without the key.
    pub generated: Vec<String>,
    /// The migrated build's make calls before its builds (WP-586 §1).
    pub generated_stages: Vec<Stage>,
    pub tier: String,
    pub state: String,
    /// Why a `parked` target is parked, and until what (both required for
    /// `parked`, refused otherwise).
    pub why: Option<String>,
    pub until: Option<String>,
    pub max_rounds: u64,
    pub residue_budget: Option<u64>,
    pub jobs: Option<u64>,
    /// A policy file, relative to the repository root.
    pub policy: Option<String>,
    /// Witnesses: entities that must end as movers, and as stayers.
    pub moved: Vec<String>,
    pub stayed: Vec<String>,
    pub budget_minutes: Option<u64>,
    pub budget_rss_gb: Option<u64>,
    pub excluded: Vec<Item>,
    pub frozen: Vec<Item>,
    pub patch: Vec<Item>,
    pub expected_diff: Vec<Item>,
    /// The line of the target's table header.
    pub line: usize,
}

/// A problem in the registry, at a line of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

impl Problem {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self { line, message: message.into() }
    }
}

/// One target table as written: its plain entries and its array tables.
#[derive(Debug, Default)]
struct Raw {
    line: usize,
    keys: BTreeMap<String, Entry>,
    lists: BTreeMap<&'static str, Vec<BTreeMap<String, Entry>>>,
    /// The line of each array table's first header.
    list_lines: BTreeMap<&'static str, usize>,
}

/// Whether `name` is a target name: dot-separated parts of lower-case
/// letters, digits, `-` and `_`, each starting with a letter or digit.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|part| {
            part.bytes().next().is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        })
}

/// Parses the registry `text`. Every problem is returned, each at its line.
pub fn parse(text: &str) -> Result<Vec<Target>, Vec<Problem>> {
    let (raw, mut problems) = read_tables(text);
    let mut targets = Vec::with_capacity(raw.len());
    for name in raw.keys() {
        match resolve(name, &raw, &mut Vec::new()) {
            Ok(merged) => match build(name, &merged) {
                Ok(t) => targets.push(t),
                Err(mut p) => problems.append(&mut p),
            },
            Err(p) => problems.push(p),
        }
    }
    problems.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.message.cmp(&b.message)));
    problems.dedup();
    if problems.is_empty() { Ok(targets) } else { Err(problems) }
}

/// Where an entry goes: the table under the header above it.
enum Slot {
    Plain(String),
    List(String, &'static str),
    Nowhere,
}

/// Splits `text` into its target tables, by header.
fn read_tables(text: &str) -> (BTreeMap<String, Raw>, Vec<Problem>) {
    let (headers, entries) = manifest::parse(text);
    let mut problems: Vec<Problem> = manifest::stray_lines(text)
        .into_iter()
        .map(|line| Problem::new(line, "neither a `[table]` header nor `key = value`"))
        .collect();
    let mut raw: BTreeMap<String, Raw> = BTreeMap::new();
    let mut slots: Vec<(usize, Slot)> = Vec::with_capacity(headers.len());
    for h in &headers {
        if h.array {
            let kind = h.table.rsplit_once('.').and_then(|(t, k)| {
                LISTS.iter().find(|(name, _)| *name == k).map(|(name, _)| (t, *name))
            });
            let Some((target, kind)) = kind else {
                problems.push(Problem::new(
                    h.line,
                    format!(
                        "`[[{}]]` is not `[[<target>.<list>]]` with a list of {}",
                        h.table,
                        LISTS.map(|(k, _)| k).join(", ")
                    ),
                ));
                slots.push((h.line, Slot::Nowhere));
                continue;
            };
            slots.push((h.line, Slot::List(target.to_owned(), kind)));
        } else {
            if !valid_name(&h.table) {
                problems
                    .push(Problem::new(h.line, format!("`[{}]` is not a target name", h.table)));
                slots.push((h.line, Slot::Nowhere));
                continue;
            }
            if raw.contains_key(&h.table) {
                problems.push(Problem::new(h.line, format!("target `{}` appears twice", h.table)));
                slots.push((h.line, Slot::Nowhere));
                continue;
            }
            raw.insert(h.table.clone(), Raw { line: h.line, ..Raw::default() });
            slots.push((h.line, Slot::Plain(h.table.clone())));
        }
    }
    // Open each array table entry, in order, now that every target is known.
    let mut open: Vec<Option<(String, &'static str, usize)>> = Vec::with_capacity(slots.len());
    for (line, slot) in &slots {
        match slot {
            Slot::List(target, kind) => {
                let Some(r) = raw.get_mut(target) else {
                    problems.push(Problem::new(
                        *line,
                        format!("`[[{target}.{kind}]]` names no target `[{target}]`"),
                    ));
                    open.push(None);
                    continue;
                };
                r.list_lines.entry(kind).or_insert(*line);
                let list = r.lists.entry(kind).or_default();
                list.push(BTreeMap::new());
                open.push(Some((target.clone(), kind, list.len() - 1)));
            }
            Slot::Plain(_) | Slot::Nowhere => open.push(None),
        }
    }
    for e in entries {
        let at = slots.partition_point(|(line, _)| *line < e.line);
        let Some(idx) = at.checked_sub(1) else {
            problems.push(Problem::new(e.line, format!("`{}` is outside any target", e.key)));
            continue;
        };
        let (line, key) = (e.line, e.key.clone());
        let duplicate = match (&slots[idx].1, &open[idx]) {
            (Slot::Plain(target), _) => {
                raw.get_mut(target).is_some_and(|r| r.keys.insert(key.clone(), e).is_some())
            }
            (Slot::List(..), Some((target, kind, i))) => raw
                .get_mut(target)
                .and_then(|r| r.lists.get_mut(kind))
                .and_then(|l| l.get_mut(*i))
                .is_some_and(|m| m.insert(key.clone(), e).is_some()),
            _ => false,
        };
        if duplicate {
            problems.push(Problem::new(line, format!("key `{key}` appears twice")));
        }
    }
    (raw, problems)
}

/// A target's table with its base chain's keys under its own (a list of
/// the child replaces the base's list).
#[derive(Debug, Default)]
struct Merged {
    keys: BTreeMap<String, Entry>,
    lists: BTreeMap<&'static str, Vec<BTreeMap<String, Entry>>>,
    line: usize,
}

fn resolve(
    name: &str,
    raw: &BTreeMap<String, Raw>,
    chain: &mut Vec<String>,
) -> Result<Merged, Problem> {
    let r = &raw[name];
    if chain.iter().any(|c| c == name) {
        return Err(Problem::new(
            r.line,
            format!("`base` makes a cycle: {} -> {name}", chain.join(" -> ")),
        ));
    }
    chain.push(name.to_owned());
    let mut merged = match r.keys.get("base") {
        Some(e) => {
            let base = string(e).map_err(|m| Problem::new(e.line, m))?;
            if !raw.contains_key(&base) {
                return Err(Problem::new(e.line, format!("`base` names no target `{base}`")));
            }
            let mut m = resolve(&base, raw, chain)?;
            m.keys.retain(|k, _| !OWN_KEYS.contains(&k.as_str()));
            m
        }
        None => Merged::default(),
    };
    chain.pop();
    merged.line = r.line;
    merged.keys.extend(r.keys.iter().map(|(k, e)| (k.clone(), e.clone())));
    merged.lists.extend(r.lists.iter().map(|(k, l)| (*k, l.clone())));
    Ok(merged)
}

#[allow(clippy::too_many_lines, reason = "one check per key of the registry")]
fn build(name: &str, m: &Merged) -> Result<Target, Vec<Problem>> {
    let mut problems = Vec::new();
    for (key, e) in &m.keys {
        if !KEYS.contains(&key.as_str()) {
            problems.push(Problem::new(e.line, format!("`{name}`: unknown key `{key}`")));
        }
    }
    let mut req = |key: &str| -> String {
        let Some(e) = m.keys.get(key) else {
            problems.push(Problem::new(m.line, format!("`{name}` has no `{key}`")));
            return String::new();
        };
        match string(e) {
            Ok(s) if s.is_empty() => {
                problems.push(Problem::new(e.line, format!("`{name}`: `{key}` is empty")));
                s
            }
            Ok(s) => s,
            Err(msg) => {
                problems.push(Problem::new(e.line, msg));
                String::new()
            }
        }
    };
    let (corpus, from, to, tier, state) =
        (req("corpus"), req("from"), req("to"), req("tier"), req("state"));
    let mut opt_string = |key: &str| -> Option<String> {
        let e = m.keys.get(key)?;
        let s = string(e).map_err(|msg| problems.push(Problem::new(e.line, msg))).ok()?;
        if s.is_empty() {
            problems.push(Problem::new(e.line, format!("`{name}`: `{key}` is empty")));
        }
        Some(s)
    };
    let (base, policy) = (opt_string("base"), opt_string("policy"));
    let (why, until) = (opt_string("why"), opt_string("until"));
    let mut list = |key: &str| -> Vec<String> {
        m.keys.get(key).map_or_else(Vec::new, |e| {
            array(e).unwrap_or_else(|msg| {
                problems.push(Problem::new(e.line, msg));
                Vec::new()
            })
        })
    };
    let (tests, closure_targets, only, owned, readonly, rebuilt, unobserved, generated) = (
        list("tests"),
        list("closure_targets"),
        list("only"),
        list("owned"),
        list("readonly"),
        list("rebuilt"),
        list("unobserved"),
        list("generated"),
    );
    let (moved, stayed) = (list("moved"), list("stayed"));
    let mut count = |key: &str| -> Option<u64> {
        let e = m.keys.get(key)?;
        integer(e).map_err(|msg| problems.push(Problem::new(e.line, msg))).ok()
    };
    let (max_rounds, jobs, budget_minutes, budget_rss_gb) =
        (count("max_rounds"), count("jobs"), count("budget_minutes"), count("budget_rss_gb"));
    let residue_budget = count("residue_budget");
    let line_of = |key: &str| m.keys.get(key).map_or(m.line, |e| e.line);
    if !tier.is_empty() && !TIERS.contains(&tier.as_str()) {
        problems.push(Problem::new(
            line_of("tier"),
            format!("`{name}`: tier `{tier}` is not one of {}", TIERS.join(", ")),
        ));
    }
    if !state.is_empty() && !STATES.contains(&state.as_str()) {
        problems.push(Problem::new(
            line_of("state"),
            format!("`{name}`: state `{state}` is not one of {}", STATES.join(", ")),
        ));
    }
    if state == "parked" {
        for (key, v) in [("why", &why), ("until", &until)] {
            if v.is_none() {
                problems
                    .push(Problem::new(m.line, format!("`{name}` is parked and has no `{key}`")));
            }
        }
    } else if why.is_some() || until.is_some() {
        problems.push(Problem::new(
            line_of(if why.is_some() { "why" } else { "until" }),
            format!("`{name}` has `why`/`until`, which only a parked target states"),
        ));
    }
    if !tests.is_empty() && !only.is_empty() {
        problems.push(Problem::new(
            line_of("only"),
            format!("`{name}` has both `tests` and `only`: a selection is one or the other"),
        ));
    }
    if !closure_targets.is_empty() {
        if !only.is_empty() {
            problems.push(Problem::new(
                line_of("closure_targets"),
                format!("`{name}` has both `closure_targets` and `only`"),
            ));
        } else if tests.is_empty() {
            problems.push(Problem::new(
                line_of("closure_targets"),
                format!("`{name}.closure_targets` extends a closure, and `{name}` has no `tests`"),
            ));
        }
        let mut seen = BTreeSet::new();
        for target in &closure_targets {
            if !seen.insert(target.as_str()) {
                problems.push(Problem::new(
                    line_of("closure_targets"),
                    format!("`{name}`: `closure_targets` names `{target}` more than once"),
                ));
            } else if tests.iter().any(|t| t == target) {
                problems.push(Problem::new(
                    line_of("closure_targets"),
                    format!("`{name}`: `{target}` is in both `tests` and `closure_targets`"),
                ));
            }
        }
    }
    for (key, n) in [("max_rounds", max_rounds), ("jobs", jobs)] {
        if n == Some(0) {
            problems
                .push(Problem::new(line_of(key), format!("`{name}`: `{key}` must be positive")));
        }
    }
    for message in generated::check_entries(&generated, &owned, &readonly, &rebuilt, &unobserved) {
        problems.push(Problem::new(line_of("generated"), format!("`{name}`: {message}")));
    }
    let generated_stages = m.keys.get("generated_stages").map_or_else(Vec::new, |e| {
        stages(e).unwrap_or_else(|message| {
            problems.push(Problem::new(e.line, format!("`{name}`: {message}")));
            Vec::new()
        })
    });
    for message in generated::check_stages(&generated_stages, &generated) {
        let message = format!("`{name}`: `generated_stages`: {message}");
        problems.push(Problem::new(line_of("generated_stages"), message));
    }
    let mut items = |kind, subject| items(name, m, kind, subject, &mut problems);
    let (excluded, frozen, patch, expected_diff) = (
        items("excluded", "unit"),
        items("frozen", "unit"),
        items("patch", "path"),
        items("expected_diff", "test"),
    );
    if !excluded.is_empty() && tests.is_empty() {
        problems.push(Problem::new(
            excluded[0].line,
            format!("`{name}.excluded` keeps units out of a closure, and `{name}` has no `tests`"),
        ));
    }
    for (kind, list) in [("patch", &patch), ("expected_diff", &expected_diff)] {
        if let Some(first) = list.first()
            && tests.is_empty()
        {
            problems.push(Problem::new(
                first.line,
                format!("`{name}.{kind}` is about tests, and `{name}` has no `tests`"),
            ));
        }
    }
    for d in &expected_diff {
        let binary = d.subject.split_once(':').map(|(b, _)| b);
        if !binary.is_some_and(|b| tests.iter().any(|t| t == b)) {
            problems.push(Problem::new(
                d.line,
                format!(
                    "`{name}.expected_diff`: `{}` is not `<test binary>:<Suite.Name>` with a \
                     binary of `tests`",
                    d.subject
                ),
            ));
        }
    }
    if state == "met" {
        for d in expected_diff.iter().filter(|d| d.owner.as_deref().is_none_or(str::is_empty)) {
            problems.push(Problem::new(
                d.line,
                format!(
                    "`{name}` is met and its expected difference `{}` has no `owner`",
                    d.subject
                ),
            ));
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(Target {
        name: name.to_owned(),
        base,
        corpus,
        from,
        to,
        tests,
        closure_targets,
        only,
        owned,
        readonly,
        rebuilt,
        unobserved,
        generated,
        generated_stages,
        tier,
        state,
        why,
        until,
        max_rounds: max_rounds.unwrap_or(migrate::DEFAULT_MAX_ROUNDS),
        residue_budget,
        jobs,
        policy,
        moved,
        stayed,
        budget_minutes,
        budget_rss_gb,
        excluded,
        frozen,
        patch,
        expected_diff,
        line: m.line,
    })
}

/// The entries of `m`'s array table `kind`, each named by its `subject` key.
fn items(
    name: &str,
    m: &Merged,
    kind: &'static str,
    subject: &str,
    problems: &mut Vec<Problem>,
) -> Vec<Item> {
    let mut out = Vec::new();
    for entry in m.lists.get(kind).map_or(&[][..], Vec::as_slice) {
        let line = entry.values().map(|e| e.line).min().unwrap_or(m.line);
        let mut field = |key: &str| -> Option<String> {
            let e = entry.get(key)?;
            string(e).map_err(|msg| problems.push(Problem::new(e.line, msg))).ok()
        };
        let (subj, why, until) = (field(subject), field("why"), field("until"));
        let diff_owner = if kind == "expected_diff" { field("owner") } else { None };
        for key in entry.keys() {
            let known = key == subject
                || key == "why"
                || key == "until"
                || (kind == "expected_diff" && key == "owner");
            if !known {
                problems.push(Problem::new(
                    entry[key].line,
                    format!("`{name}.{kind}`: unknown key `{key}`"),
                ));
            }
        }
        for (key, value) in [(subject, &subj), ("why", &why), ("until", &until)] {
            if value.as_deref().is_none_or(|v| v.trim().is_empty()) {
                problems
                    .push(Problem::new(line, format!("`{name}.{kind}`: an entry without `{key}`")));
            }
        }
        out.push(Item {
            subject: subj.unwrap_or_default(),
            why: why.unwrap_or_default(),
            until: until.unwrap_or_default(),
            owner: diff_owner,
            line,
        });
    }
    out
}

fn string(e: &Entry) -> Result<String, String> {
    let v = e.value.trim();
    let quoted = v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')));
    let s = manifest::strings(v);
    if !quoted || s.len() != 1 {
        return Err(format!("`{}` must be one string", e.key));
    }
    Ok(s.into_iter().next().unwrap_or_default())
}

fn integer(e: &Entry) -> Result<u64, String> {
    let v = e.value.trim();
    v.parse()
        .ok()
        .filter(|_| v.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| format!("`{}` must be a non-negative integer", e.key))
}

fn array(e: &Entry) -> Result<Vec<String>, String> {
    let v = e.value.trim();
    if !(v.starts_with('[') && v.ends_with(']')) {
        return Err(format!("`{}` must be an array of strings", e.key));
    }
    let mut out = Vec::new();
    for item in manifest::array_items(v) {
        let s = manifest::strings(item);
        let quoted = item.len() >= 2
            && ((item.starts_with('"') && item.ends_with('"'))
                || (item.starts_with('\'') && item.ends_with('\'')));
        if !quoted || s.len() != 1 {
            return Err(format!("`{}` must be an array of strings", e.key));
        }
        out.extend(s);
    }
    Ok(out)
}

/// A `generated_stages` value: `[{ build = [...], files = [...] }]`.
fn stages(e: &Entry) -> Result<Vec<Stage>, String> {
    let bad = || format!("`{}` must be an array of `{{ build = [...], files = [...] }}`", e.key);
    let v = e.value.trim();
    if !(v.starts_with('[') && v.ends_with(']')) {
        return Err(bad());
    }
    let mut out = Vec::new();
    for item in manifest::array_items(v) {
        let (mut build, mut files) = (None, None);
        for (key, value) in manifest::inline_table(item).ok_or_else(bad)? {
            let slot = match key.as_str() {
                "build" => &mut build,
                "files" => &mut files,
                _ => return Err(format!("`{}`: unknown key `{key}`", e.key)),
            };
            let entry = Entry { key: key.clone(), value: value.to_owned(), ..e.clone() };
            if slot.replace(array(&entry)?).is_some() {
                return Err(format!("`{}`: key `{key}` appears twice", e.key));
            }
        }
        let build = build.ok_or_else(|| format!("`{}`: a stage without `build`", e.key))?;
        out.push(Stage { build, files });
    }
    Ok(out)
}

/// The problems `repo`'s registry has, beyond [`parse`]'s: a policy file
/// that is missing or that `Policy::parse` rejects, a corpus that is not a
/// table of `bench/corpora.toml`. `read` reads a repository file.
pub fn check(text: &str, read: &dyn Fn(&str) -> Option<String>) -> Vec<Problem> {
    let targets = match parse(text) {
        Ok(t) => t,
        Err(problems) => return problems,
    };
    let corpora: BTreeSet<String> = read(rows::CORPORA)
        .map(|t| manifest::parse(&t).0.into_iter().map(|h| h.table).collect())
        .unwrap_or_default();
    let mut problems = Vec::new();
    for t in &targets {
        if !corpora.contains(&t.corpus) {
            problems.push(Problem::new(
                t.line,
                format!("`{}`: corpus `{}` is not a table of {}", t.name, t.corpus, rows::CORPORA),
            ));
        }
        for p in &t.patch {
            if read(&p.subject).is_none() {
                problems.push(Problem::new(
                    p.line,
                    format!("`{}`: companion patch {} does not exist", t.name, p.subject),
                ));
            }
        }
        if let Some(policy) = &t.policy {
            match read(policy) {
                None => problems.push(Problem::new(
                    t.line,
                    format!("`{}`: policy file {policy} does not exist", t.name),
                )),
                Some(text) => {
                    if let Err(e) = Policy::parse(&text) {
                        problems.push(Problem::new(t.line, format!("`{}`: {policy}: {e}", t.name)));
                    }
                }
            }
        }
    }
    problems
}

/// Loads `repo`'s registry, refusing it with every problem.
pub fn load(repo: &Path) -> Result<Vec<Target>, String> {
    let path = repo.join(REGISTRY);
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let problems = check(&text, &|rel| fs::read_to_string(repo.join(rel)).ok());
    if !problems.is_empty() {
        return Err(problems.iter().fold(String::new(), |mut s, p| {
            let _ = write!(s, "\n{REGISTRY}:{}: {}", p.line, p.message);
            s
        }));
    }
    parse(&text).map_err(|_| format!("{REGISTRY} does not parse"))
}

/// The target named `name`.
pub fn find<'a>(targets: &'a [Target], name: &str) -> Result<&'a Target, String> {
    targets.iter().find(|t| t.name == name).ok_or_else(|| {
        format!("{REGISTRY} has no target `{name}` (`cargo xtask corpus target list`)")
    })
}

// ---------------------------------------------------------------------------
// The filtered compilation database

/// The entries of the compilation database `db` whose `file` (resolved
/// against the entry's `directory`) is one of `units`, relative to `src`:
/// each entry byte for byte as the database writes it, in its order. Also
/// returns the units no entry compiles.
pub fn filter_database(
    db: &[u8],
    src: &Path,
    units: &BTreeSet<String>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut kept: Vec<&[u8]> = Vec::new();
    let mut found = BTreeSet::new();
    for span in array_spans(db)? {
        let entry = json::parse(span).map_err(|e| format!("compilation database: {e}"))?;
        let (Some(dir), Some(file)) = (
            entry.get("directory").and_then(Value::as_str),
            entry.get("file").and_then(Value::as_str),
        ) else {
            continue;
        };
        if let Ok(rel) = closure::root_relative(file, Path::new(dir), src)
            && units.contains(&rel)
        {
            found.insert(rel);
            kept.push(span);
        }
    }
    let missing = units.iter().filter(|u| !found.contains(*u)).cloned().collect();
    Ok((join_entries(&kept), missing))
}

/// Select the database entries of a whole path slice, comparing the same
/// real path as the plan's observer selection. Retain unknown entries so
/// the plan can report exclusions and withhold the premise.
pub fn filter_database_paths(db: &[u8], only: &[String]) -> Result<Vec<u8>, String> {
    let mut kept = Vec::new();
    for span in array_spans(db)? {
        let entry = json::parse(span).map_err(|e| format!("compilation database: {e}"))?;
        let path = entry.get("file").and_then(Value::as_str).and_then(|file| {
            let dir = entry.get("directory").and_then(Value::as_str)?;
            Some(Path::new(dir).join(file))
        });
        if path.is_none_or(|path| {
            let path = fs::canonicalize(&path).unwrap_or(path);
            let bytes = path.as_os_str().as_encoded_bytes();
            only.iter().any(|p| p.is_empty() || bytes.windows(p.len()).any(|b| b == p.as_bytes()))
        }) {
            kept.push(span);
        }
    }
    Ok(join_entries(&kept))
}

fn join_entries(entries: &[&[u8]]) -> Vec<u8> {
    let mut out = b"[\n".to_vec();
    for (i, span) in entries.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b",\n");
        }
        out.extend_from_slice(span);
    }
    out.extend_from_slice(b"\n]\n");
    out
}

/// The byte spans of the elements of the JSON array `text`, each trimmed.
fn array_spans(text: &[u8]) -> Result<Vec<&[u8]>, String> {
    let bad = |what: &str| Err(format!("compilation database: {what}"));
    let mut i = text.iter().position(|b| !b.is_ascii_whitespace()).unwrap_or(text.len());
    if text.get(i) != Some(&b'[') {
        return bad("not a JSON array");
    }
    i += 1;
    let mut spans = Vec::new();
    let (mut depth, mut in_str, mut escaped) = (0usize, false, false);
    let mut start: Option<usize> = None;
    while i < text.len() {
        let b = text[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => {
                    in_str = true;
                    start.get_or_insert(i);
                }
                b'{' | b'[' => {
                    depth += 1;
                    start.get_or_insert(i);
                }
                b'}' | b']' if depth > 0 => depth -= 1,
                b',' | b']' if depth == 0 => {
                    if let Some(s) = start.take() {
                        spans.push(text[s..i].trim_ascii_end());
                    } else if b == b',' {
                        return bad("an empty element");
                    }
                    if b == b']' {
                        return if text[i + 1..].iter().all(u8::is_ascii_whitespace) {
                            Ok(spans)
                        } else {
                            bad("text after the array")
                        };
                    }
                }
                b if b.is_ascii_whitespace() => {}
                _ => {
                    start.get_or_insert(i);
                }
            }
        }
        i += 1;
    }
    bad("the array is not closed")
}

// ---------------------------------------------------------------------------
// `target list`

/// The text of `target list`: one line per target.
pub fn render_list(targets: &[Target]) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{:<26} {:<9} {:<8} {:<6} {:<16} selection",
        "target", "tier", "state", "corpus", "migration"
    );
    for t in targets {
        let selection = if !t.tests.is_empty() {
            if t.closure_targets.is_empty() {
                format!("tests {}", t.tests.join(" "))
            } else {
                format!("tests {} + closure {}", t.tests.join(" "), t.closure_targets.join(" "))
            }
        } else if !t.only.is_empty() {
            format!("only {}", t.only.join(" "))
        } else {
            "every unit".to_owned()
        };
        let mut migration = format!("{} -> {}", t.from, t.to);
        if let Some(p) = &t.policy {
            let _ = write!(migration, " policy {p}");
        }
        let _ = writeln!(
            s,
            "{:<26} {:<9} {:<8} {:<6} {:<16} {selection}",
            t.name, t.tier, t.state, t.corpus, migration
        );
    }
    s
}

// ---------------------------------------------------------------------------
// `target run`

/// The options of `target run`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools, reason = "one flag per command-line switch")]
pub struct RunOptions {
    pub target: String,
    pub plan_only: bool,
    pub assert_flatten_i4: bool,
    pub site_ladders: bool,
    pub judged_control: bool,
    pub no_old_spelling_aliases: bool,
    /// Forwarded: `--compiler`, `--allow-not-compiled`, `--allow-not-asked` and
    /// `--publish-unconfirmed` with their values.
    pub compilers: Vec<String>,
    pub passes: Option<u64>,
    pub judge_rounds: Option<u64>,
    pub no_tests: bool,
    pub iteration: bool,
    pub reuse_store: Option<PathBuf>,
    pub keep: bool,
    pub jobs: Option<usize>,
    pub slip: Option<PathBuf>,
    pub verify_timeout: Option<Duration>,
    pub history_dir: Option<PathBuf>,
    /// The bound of one test binary run (default 30 minutes).
    pub test_timeout: Option<Duration>,
    /// Build the baseline even when the cache has it.
    pub fresh_baseline: bool,
    /// The baseline cache's root (default `$SLIP_BUILD_ROOT/baseline`, else
    /// `<target dir>/baseline`).
    pub baseline_root: Option<PathBuf>,
    /// The directory of the two sides (default
    /// `<target dir>/corpus-targets/<target>`); `support-tests --work`.
    pub work: Option<PathBuf>,
    /// Overrides the row's `max_rounds` (`support-tests --max-rounds`).
    pub max_rounds: Option<u64>,
}

/// Parses the arguments after `corpus target run`.
pub fn parse_run_args(args: &[String]) -> Result<RunOptions, String> {
    let mut o = RunOptions::default();
    let mut it = args.iter();
    let positive = |arg: &str, v: &str| {
        v.parse::<u64>()
            .ok()
            .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| format!("{arg}: `{v}` is not a positive integer"))
    };
    while let Some(arg) = it.next() {
        let bare_passes = it.as_slice().first().is_none_or(|v| v == "-j" || v.starts_with("--"));
        let mut value = || it.next().cloned().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--assert-flatten-i4" if !o.assert_flatten_i4 => o.assert_flatten_i4 = true,
            "--site-ladders" if !o.site_ladders => o.site_ladders = true,
            "--judged-control" if !o.judged_control => o.judged_control = true,
            "--no-old-spelling-aliases" if !o.no_old_spelling_aliases => {
                o.no_old_spelling_aliases = true;
            }
            "--compiler"
            | "--allow-not-compiled"
            | "--allow-not-asked"
            | "--publish-unconfirmed" => {
                o.compilers.extend([arg.clone(), value()?]);
            }
            "--passes" if o.passes.is_none() => {
                o.passes =
                    Some(if bare_passes { 2 } else { migrate::parse_limit(arg, &value()?, 1)? });
            }
            "--judge-rounds" if o.judge_rounds.is_none() => {
                o.judge_rounds = Some(migrate::parse_limit(arg, &value()?, 0)?);
            }
            "--plan-only" if !o.plan_only => o.plan_only = true,
            "--no-tests" if !o.no_tests => o.no_tests = true,
            "--iteration" if !o.iteration => o.iteration = true,
            "--reuse-store" if o.reuse_store.is_none() => {
                let v = value()?;
                if v.is_empty() {
                    return Err("--reuse-store must not be empty".to_owned());
                }
                o.reuse_store = Some(PathBuf::from(v));
            }
            "--keep" if !o.keep => o.keep = true,
            "-j" if o.jobs.is_none() => {
                let n = positive(arg, &value()?)?;
                o.jobs = Some(usize::try_from(n).map_err(|e| format!("-j: {e}"))?);
            }
            "--slip" if o.slip.is_none() => o.slip = Some(PathBuf::from(value()?)),
            "--verify-timeout" if o.verify_timeout.is_none() => {
                o.verify_timeout = Some(Duration::from_secs(positive(arg, &value()?)?));
            }
            "--history-dir" if o.history_dir.is_none() => {
                o.history_dir = Some(PathBuf::from(value()?));
            }
            "--test-timeout" if o.test_timeout.is_none() => {
                o.test_timeout = Some(Duration::from_secs(positive(arg, &value()?)?));
            }
            "--fresh-baseline" if !o.fresh_baseline => o.fresh_baseline = true,
            "--site-ladders"
            | "--judged-control"
            | "--no-old-spelling-aliases"
            | "--passes"
            | "--judge-rounds"
            | "--plan-only"
            | "--no-tests"
            | "--iteration"
            | "--reuse-store"
            | "--keep"
            | "-j"
            | "--slip"
            | "--verify-timeout"
            | "--history-dir"
            | "--test-timeout"
            | "--fresh-baseline"
            | "--assert-flatten-i4" => {
                return Err(format!("{arg} given twice"));
            }
            a if a.starts_with('-') => return Err(format!("unknown option {a}")),
            a if o.target.is_empty() => a.clone_into(&mut o.target),
            a => return Err(format!("unexpected argument `{a}`")),
        }
    }
    o.site_ladders |= o.judged_control;
    if o.no_old_spelling_aliases && !o.site_ladders {
        return Err("--no-old-spelling-aliases requires --site-ladders".into());
    }
    if o.passes.is_some() && !o.site_ladders {
        return Err("--passes requires --site-ladders".into());
    }
    migrate::check_judge_limit(o.site_ladders, o.judge_rounds)?;
    if o.target.is_empty() {
        return Err("missing target".to_owned());
    }
    Ok(o)
}

/// The history directory: `--history-dir` (relative to the repository),
/// else [`HISTORY_DIR`].
pub fn history_dir(repo: &Path, given: Option<&Path>) -> PathBuf {
    match given {
        Some(d) if d.is_absolute() => d.to_path_buf(),
        Some(d) => repo.join(d),
        None => repo.join(HISTORY_DIR),
    }
}

/// A target's result file (`bench/results/targets/<target>.json`).
pub fn result_path(repo: &Path, target: &str) -> PathBuf {
    repo.join("bench").join("results").join("targets").join(format!("{target}.json"))
}

/// A target's history file in `dir`.
pub fn history_file(dir: &Path, target: &str) -> PathBuf {
    dir.join(format!("{target}.jsonl"))
}

/// What a closure target's selection is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// The codemodel targets of the closure, sorted.
    pub targets: Vec<String>,
    /// The closure's units, relative to the corpus's `src/`, less the
    /// excluded ones.
    pub units: BTreeSet<String>,
    /// Closure units no database entry compiles.
    pub missing: Vec<String>,
    /// The filtered database.
    pub database: Vec<u8>,
}

/// Configures a scratch build of `c` with a file API query, reads the
/// closures of `t`'s tests, takes out the excluded units and filters the
/// corpus database to the rest.
pub(crate) fn closure_selection(
    t: &Target,
    c: &Corpus,
    layout: &Layout,
    scratch: &Path,
    env: &Env,
    out: &mut dyn Write,
) -> Result<Selection, String> {
    let path = env.path.clone().unwrap_or_default();
    let cmake = find_tool("cmake", Some(&path))?;
    let cc = find_tool(&c.c_compiler, Some(&path))?;
    let cxx = find_tool(&c.cxx_compiler, Some(&path))?;
    let jobs = Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref())?;
    let parent = scratch.parent().ok_or("scratch directory has no parent")?;
    // `remove_tree` refuses a directory whose parent it cannot resolve.
    fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    slip_run::remove_tree(parent, scratch)?;
    let build = scratch.join("build");
    let tmp = scratch.join("tmp");
    for d in [&build, &tmp] {
        fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }
    closure::write_query(&build)?;
    let configure =
        Layout { dir: layout.dir.clone(), src: layout.src.clone(), build: build.clone() };
    let args = corpus::cmake_args(c, &configure, &cc, &cxx);
    let log = scratch.join("configure.log");
    say(out, &format!("closure: configuring {} (log {})", t.name, log.display()));
    let mut cmd = BuildEnv::new(&path, &tmp, &jobs)?.command(&cmake);
    cmd.args(&args).current_dir(&build);
    let status = super::support_tests::run_to_log(&mut cmd, "cmake", &log)?;
    super::support_tests::checked(status, "cmake", &log)?;
    let model = closure::read_codemodel(&build)?;
    let db = fs::read(layout.database())
        .map_err(|e| format!("cannot read {}: {e}", layout.database().display()))?;
    select(t, &model, &build, &layout.source_dir(c), &layout.src, &db)
}

/// The selection of `t` from `model`, the codemodel of the scratch build
/// `build`: the union of the link closures of its tests, less its excluded
/// units (an excluded unit outside the closure is an error), and the
/// entries of the corpus database `db` for the rest. Units are relative to
/// `src`; the codemodel's sources to `source_dir`.
fn select(
    t: &Target,
    model: &BTreeMap<String, closure::TargetInfo>,
    build: &Path,
    source_dir: &Path,
    src: &Path,
    db: &[u8],
) -> Result<Selection, String> {
    let mut targets = BTreeSet::new();
    let mut units = BTreeSet::new();
    for test in &t.tests {
        let cl = closure::closure_of(model, build, source_dir, src, test)?;
        targets.extend(cl.targets);
        units.extend(cl.units);
    }
    for extra in &t.closure_targets {
        let cl = closure::target_closure(model, source_dir, src, extra)?;
        targets.extend(cl.targets);
        units.extend(cl.units);
    }
    for x in &t.excluded {
        if !units.remove(&x.subject) {
            return Err(format!(
                "{REGISTRY}:{}: `{}` excludes `{}`, which is not in the closure",
                x.line, t.name, x.subject
            ));
        }
    }
    let (database, missing) = filter_database(db, src, &units)?;
    Ok(Selection { targets: targets.into_iter().collect(), units, missing, database })
}

/// The migration options of `t` under `o`.
pub fn migrate_options(repo: &Path, t: &Target, o: &RunOptions) -> Options {
    let paths = |v: &[String]| v.iter().map(PathBuf::from).collect();
    Options {
        from: t.from.clone(),
        to: t.to.clone(),
        owned: paths(&t.owned),
        readonly: paths(&t.readonly),
        rebuilt: paths(&t.rebuilt),
        unobserved: paths(&t.unobserved),
        generated: t.generated.clone(),
        only: t.only.clone(),
        closed_world: t.corpus == "llvm" && t.excluded.is_empty(),
        assert_flatten_i4: o.assert_flatten_i4,
        max_rounds: o.max_rounds.unwrap_or(t.max_rounds),
        residue_budget: t.residue_budget,
        site_ladders: o.site_ladders,
        judged_control: o.judged_control,
        no_old_spelling_aliases: o.no_old_spelling_aliases,
        compilers: o.compilers.clone(),
        passes: o.passes,
        judge_rounds: o.judge_rounds,
        jobs: o.jobs.or_else(|| t.jobs.and_then(|j| usize::try_from(j).ok())),
        slip: o.slip.clone(),
        verify_timeout: o.verify_timeout.unwrap_or(migrate::DEFAULT_VERIFY_TIMEOUT),
        keep: o.keep,
        keep_failed: o.keep,
        policy: t.policy.as_ref().map(|p| repo.join(p)),
        database: Database::Corpus,
        plan_only: o.plan_only,
        iteration: o.iteration,
        reuse_store: o.reuse_store.clone(),
    }
}

/// Refuses a run of a parked target.
fn runnable(t: &Target) -> Result<(), Failure> {
    if t.state == "parked" {
        return Err(Failure::Usage(format!(
            "`{}` is parked: {} (until {})",
            t.name,
            t.why.as_deref().unwrap_or_default(),
            t.until.as_deref().unwrap_or_default()
        )));
    }
    Ok(())
}

/// The registry's fields of a run's `selection`: its `tests`, its
/// `excluded` units and, for a closure, its unit count.
pub fn selection_fields(t: &Target, closure_units: usize) -> Vec<(&'static str, Value)> {
    let mut fields = vec![
        ("target_tests", Value::Array(t.tests.iter().cloned().map(Value::Str).collect())),
        (
            "excluded",
            Value::Array(
                t.excluded
                    .iter()
                    .map(|x| {
                        Value::Object(vec![
                            ("unit".to_owned(), Value::Str(x.subject.clone())),
                            ("why".to_owned(), Value::Str(x.why.clone())),
                            ("until".to_owned(), Value::Str(x.until.clone())),
                        ])
                    })
                    .collect(),
            ),
        ),
    ];
    if !t.closure_targets.is_empty() {
        fields.push((
            "closure_targets",
            Value::Array(t.closure_targets.iter().cloned().map(Value::Str).collect()),
        ));
    }
    if !t.tests.is_empty() {
        fields.push(("closure_units", Value::Int(i128::try_from(closure_units).unwrap_or(0))));
    }
    fields
}

/// Runs `target run`; returns the measured verdict.
pub fn run(
    repo: &Path,
    o: &RunOptions,
    env: &Env,
    out: &mut (dyn Write + Send),
) -> Result<bool, Failure> {
    let targets = load(repo).map_err(Failure::Error)?;
    let t = find(&targets, &o.target).map_err(Failure::Usage)?;
    runnable(t)?;
    if !o.no_tests && !o.plan_only {
        if !t.tests.is_empty() {
            return target_tests::run(repo, t, o, env, out);
        }
        return target_tests::run_slice(repo, t, o, env, out);
    }
    let mut opts = migrate_options(repo, t, o);
    let mut selection = selection_fields(t, 0);
    selection.retain(|(k, _)| *k != "closure_units");
    let mut result_fields = Vec::new();
    let mut scratch = None;
    if !t.tests.is_empty() {
        let corpora = rows::load(repo).map_err(Failure::Error)?;
        let c = rows::find(&corpora, &t.corpus).map_err(Failure::Error)?;
        let root = corpus::corpus_root(repo, env.corpus_dir.as_deref()).map_err(Failure::Error)?;
        let layout = Layout::new(&root, &c.name);
        let base = env
            .target_dir
            .as_ref()
            .map_or_else(|| repo.join("target"), PathBuf::from)
            .join("corpus-targets");
        let dir = base.join(&t.name);
        let sel = closure_selection(t, c, &layout, &dir, env, out).map_err(Failure::Error)?;
        scratch = Some((base, dir));
        say(
            out,
            &format!(
                "closure: {} target(s), {} unit(s), {} excluded, {} without a database entry",
                sel.targets.len(),
                sel.units.len(),
                t.excluded.len(),
                sel.missing.len()
            ),
        );
        for m in sel.missing.iter().take(20) {
            say(out, &format!("  no database entry: {m}"));
        }
        selection.push(("closure_units", Value::Int(i128::try_from(sel.units.len()).unwrap_or(0))));
        result_fields.push((
            "closure",
            Value::Object(vec![
                (
                    "targets".to_owned(),
                    Value::Array(sel.targets.iter().cloned().map(Value::Str).collect()),
                ),
                (
                    "units".to_owned(),
                    Value::Array(sel.units.iter().cloned().map(Value::Str).collect()),
                ),
                (
                    "missing".to_owned(),
                    Value::Array(sel.missing.iter().cloned().map(Value::Str).collect()),
                ),
            ]),
        ));
        opts.closed_world &= sel.missing.is_empty();
        opts.database = Database::Filtered(sel.database);
    }
    if let Some((base, dir)) = &scratch
        && !o.keep
    {
        slip_run::remove_tree(base, dir).map_err(Failure::Error)?;
    }
    let history = history_file(&history_dir(repo, o.history_dir.as_deref()), &t.name);
    let record = Record::Target(Box::new(TargetRecord {
        name: t.name.clone(),
        result: result_path(repo, &t.name),
        history,
        selection,
        result_fields,
        witnesses: witnesses(t),
        defer_history: false,
    }));
    let migrated = migrate::run_recorded(repo, &t.corpus, &opts, env, &record, out)?;
    let result = fs::read(&migrated.result).ok().and_then(|b| json::parse(&b).ok());
    say(out, &line(&migrated.point, result.as_ref()));
    if let Some((dir, parent)) = &migrated.kept
        && o.keep
    {
        say(out, &format!("kept {} (under {})", dir.display(), parent.display()));
    }
    Ok(migrated.passed)
}

/// The witnesses of `t`, `moved` then `stayed`, each in registry order.
pub fn witnesses(t: &Target) -> Vec<Witness> {
    let one = |asked, names: &[String]| {
        names.iter().map(move |n| Witness { asked, name: n.clone() }).collect::<Vec<_>>()
    };
    let mut w = one(Asked::Moved, &t.moved);
    w.extend(one(Asked::Stayed, &t.stayed));
    w
}

fn movement_fields(point: &Value, put: &mut impl FnMut(&'static str, Option<String>)) {
    let share = |row| migrate::movement(row).map(|(m, s)| migrate::moved_text(m, s));
    put("moved_owned", share(point));
    if let Some(written) = point.get("written_declarations") {
        put("moved_written", share(written));
    }
}

/// The fields of a target with a `generated` key (WP-586 §4): the moved share
/// of the units only its generated files declare and of the others, how many
/// units both kinds of file declare, and how many of its generated files the
/// migration rewrote.
fn generated_fields(point: &Value, put: &mut impl FnMut(&'static str, Option<String>)) {
    let Some(inventory) = point.get("generated_inventory") else { return };
    let census = point.get("generated_census");
    let share =
        |k| census?.get(k).and_then(migrate::movement).map(|(m, s)| migrate::moved_text(m, s));
    put("moved_generated", share("generated"));
    put("moved_hand_written", share("hand_written"));
    let both = census.and_then(|c| c.get("declared_in_both")).and_then(Value::as_u64);
    put("declared_in_both", both.map(|n| n.to_string()));
    let files = |k| inventory.get(k).and_then(Value::as_array).map(<[Value]>::len);
    let counts = files("rewritten").zip(files("inputs"));
    put("generated_rewritten", counts.map(|(r, n)| format!("{r}/{n}")));
}

fn ladder_fields(point: &Value, put: &mut impl FnMut(&'static str, Option<String>)) {
    if let Some(Value::Bool(enabled)) = point.get("site_ladders") {
        put("site_ladders", Some(enabled.to_string()));
        put(
            "judge_rounds",
            point.get("judge_rounds").and_then(Value::as_u64).map(|n| n.to_string()),
        );
        if let Some(enabled) = point.get("old_spelling_aliases").and_then(Value::as_bool) {
            put("old_spelling_aliases", Some(enabled.to_string()));
            put(
                "alias_count",
                point.get("alias_count").and_then(Value::as_u64).map(|n| n.to_string()),
            );
        }
        if let Some(searches) = point.get("judged_control").and_then(Value::as_array) {
            put("stay_after_reject", Some(migrate::stay_after_reject(searches)));
        }
    }
}

/// The text line of a run (`spec/harness.md` §6.6.1), from its history
/// point and its result file.
pub fn line(point: &Value, result: Option<&Value>) -> String {
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64);
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let mut fields: Vec<(&str, String)> = Vec::new();
    let mut put =
        |k: &'static str, v: Option<String>| fields.push((k, v.unwrap_or_else(|| "-".to_owned())));
    put("target", text(point, "target"));
    put("commit", text(point, "commit"));
    put("kiln_pin", text(point, "kiln_pin"));
    let totals = point.get("totals").cloned().unwrap_or(Value::Null);
    let tests = point.get("tests");
    for (label, key) in [
        ("units", "total"),
        ("verified", "verified"),
        ("vbo", "verified_by_outcome"),
        ("unchanged", "unchanged"),
        ("indet", "indeterminate"),
        ("verify_rejected", "verify_rejected"),
        ("refused", "refused"),
        ("frozen", "frozen"),
        ("broken", "broken"),
        ("unjudged", "unjudged"),
        ("unverified", "unverified"),
        ("wrong", "wrong"),
    ] {
        let n = num(&totals, key);
        if matches!(key, "unjudged" | "unverified") && n.is_none() {
            continue;
        }
        // A target's tests add the differences on accepted code to `wrong`
        // (design §2, class T1).
        let n = n.unwrap_or(0)
            + if key == "wrong" { tests.and_then(|t| num(t, "wrong")).unwrap_or(0) } else { 0 };
        put(label, Some(n.to_string()));
    }
    put("status", text(point, "status"));
    put("stop_reason", text(point, "stop_reason"));
    put("rounds", num(point, "rounds").map(|n| n.to_string()));
    ladder_fields(point, &mut put);
    let (r1, fin) = (num(point, "movers_round1"), num(point, "movers_final"));
    put("movers", r1.zip(fin).map(|(a, b)| format!("{a}->{b}")));
    put("moved", moved_pct(r1, fin).map(|p| format!("{p:.1}%")));
    movement_fields(point, &mut put);
    generated_fields(point, &mut put);
    if let Some(count) = num(point, "unobserved_count") {
        put("unobserved", Some(count.to_string()));
    }
    if let Some(count) = num(point, "unread_owned_headers_count") {
        put("unread_headers", Some(count.to_string()));
    }
    if let Some(count) = num(point, "residue_count") {
        put("residue_sites", Some(count.to_string()));
    }
    put("pins", num(point, "pins_added").map(|n| n.to_string()));
    let wraps = result
        .and_then(|r| r.get("rounds"))
        .and_then(Value::as_array)
        .and_then(<[Value]>::last)
        .and_then(|r| num(r, "wraps"));
    put("wraps", wraps.map(|n| n.to_string()));
    // §6.6.2: policy entries asked / honoured, witnesses ok / failed, and verify's kept
    // keys held / via / held by none.
    let pair = |a: &str, b: &str| num(point, a).zip(num(point, b)).map(|(a, b)| format!("{a}/{b}"));
    put("policy", pair("policy_entries", "policy_honoured"));
    put("witnesses", pair("witnesses_ok", "witnesses_failed"));
    put(
        "kept",
        num(point, "kept_held")
            .zip(num(point, "kept_via"))
            .zip(num(point, "kept_held_0"))
            .map(|((h, v), z)| format!("{h}/{v}/{z}")),
    );
    if let Some(phases) = result.and_then(|r| r.get("phases")) {
        for (label, key) in [
            ("survey", "survey"),
            ("plan", "plan"),
            ("apply", "apply"),
            ("coord", "coordinator"),
            ("clang", "clang"),
            ("verify", "verify"),
        ] {
            let wall = phases.get(key).and_then(|p| num(p, "wall_ns"));
            fields.push((label, wall.map_or_else(|| "-".to_owned(), secs)));
        }
    }
    let mut put =
        |k: &'static str, v: Option<String>| fields.push((k, v.unwrap_or_else(|| "-".to_owned())));
    let has_judge_tests =
        point.get("judge").is_some_and(|j| judge_fields(point, j, tests.is_some(), &mut put));
    if let Some(t) = tests {
        test_fields(t, has_judge_tests, &mut put);
    }
    put("wall", num(point, "wall_ns").map(secs));
    put("rss_sum", num(point, "peak_rss_sum").map(gib));
    put("rss_max", num(point, "peak_rss_max").map(gib));
    if matches!(point.get("plan_only"), Some(Value::Bool(true))) {
        put("plan_only", Some("true".to_owned()));
    }
    append_iteration_and_reuse_fields(point, &mut fields);
    let mut line = fields.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
    append_premise_and_wp481_fields(&mut line, point, result);
    line
}

fn append_premise_and_wp481_fields(line: &mut String, point: &Value, result: Option<&Value>) {
    if let Some(Value::Bool(closed)) = point.get("closed_world") {
        line.push(' ');
        line.push_str(&migrate::premise_text(*closed, point.get("selection")));
    }
    if let Some(status) = point
        .get("assumptions_status")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| migrate::assumptions_status_text(result.and_then(|r| r.get("assumptions"))))
    {
        line.push(' ');
        line.push_str(&status);
    }
}

fn append_iteration_and_reuse_fields(point: &Value, fields: &mut Vec<(&'static str, String)>) {
    if let Some(reused) = point.get("survey_reused").and_then(Value::as_u64) {
        fields.push(("survey_reused", reused.to_string()));
    }
    if let Some(recomputed) = point.get("survey_recomputed").and_then(Value::as_u64) {
        fields.push(("survey_recomputed", recomputed.to_string()));
    }
    if point
        .get("audit")
        .and_then(Value::as_str)
        .is_some_and(|a| a == super::iteration::AUDIT_SKIPPED)
    {
        let source = point
            .get("verify_source")
            .and_then(Value::as_str)
            .unwrap_or(super::iteration::VERIFY_SOURCE_TOOL_JUDGE);
        fields.push(("verify_source", source.to_owned()));
        fields.push(("audit", super::iteration::AUDIT_SKIPPED.to_owned()));
        if let Some((_, value)) = fields.iter_mut().find(|(k, _)| *k == "met") {
            "false".clone_into(value);
        } else {
            fields.push(("met", "false".to_owned()));
        }
    }
}

fn judge_fields(
    point: &Value,
    j: &Value,
    has_tests_summary: bool,
    put: &mut impl FnMut(&'static str, Option<String>),
) -> bool {
    let num = |k: &str| j.get(k).and_then(Value::as_u64);
    put("build", j.get("build").and_then(Value::as_str).map(str::to_owned));
    put("link", j.get("link").and_then(Value::as_str).map(str::to_owned));
    let mut has_tests = false;
    if let (Some(passed), Some(total)) = (num("tests_passed"), num("tests_total")) {
        put("tests", Some(format!("{passed}/{total}")));
        if let Some(skipped) = num("tests_skipped") {
            put("skipped", Some(skipped.to_string()));
        }
        has_tests = true;
    } else if !has_tests_summary {
        put("tests", None);
    }
    if let Some(Value::Bool(met)) = j.get("met").or_else(|| point.get("met")) {
        put("met", Some(met.to_string()));
    }
    has_tests
}

/// The run line's fields from a target's test comparison (`spec/harness.md` §6.6.1).
fn test_fields(
    t: &Value,
    has_judge_tests: bool,
    put: &mut impl FnMut(&'static str, Option<String>),
) {
    let num = |k: &str| t.get(k).and_then(Value::as_u64).map(|n| n.to_string());
    let text = |k: &str| t.get(k).and_then(Value::as_str).map(str::to_owned);
    put(if has_judge_tests { "tests_status" } else { "tests" }, text("status"));
    put("baseline", text("baseline"));
    for (label, key) in [
        ("binaries", "binaries"),
        ("same", "same"),
        ("differ", "differ"),
        ("declared", "declared"),
        ("tests_wrong", "wrong"),
        ("flaky", "flaky"),
        ("build_failed", "build_failed"),
        ("not_compiled", "not_compiled"),
        ("readonly_edited", "readonly_edited"),
        ("frozen_unlisted", "frozen_unlisted"),
    ] {
        put(label, num(key));
    }
}

/// `moved %` (`movers_final / movers_round1`), when round 1 moved any.
#[allow(clippy::cast_precision_loss, reason = "a display percentage over entity counts")]
pub fn moved_pct(round1: Option<u64>, last: Option<u64>) -> Option<f64> {
    match (round1, last) {
        (Some(r1), Some(fin)) if r1 > 0 => Some((fin as f64) * 100.0 / (r1 as f64)),
        _ => None,
    }
}

#[allow(clippy::cast_precision_loss, reason = "a display duration")]
fn secs(ns: u64) -> String {
    format!("{:.0}s", (ns as f64) / 1e9)
}

#[allow(clippy::cast_precision_loss, reason = "a display size")]
fn gib(bytes: u64) -> String {
    format!("{:.1}G", (bytes as f64) / (1024.0 * 1024.0 * 1024.0))
}

fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{line}");
}

// ---------------------------------------------------------------------------
// `target plot`

/// The history of every target in `dir`: each `<target>.jsonl`, its points
/// as `corpus migrate-plot` reads them. A line naming another target is an
/// error.
pub fn read_histories(dir: &Path) -> Result<BTreeMap<String, Vec<HistoryPoint>>, String> {
    let mut out = BTreeMap::new();
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(format!("cannot read {}: {e}", dir.display())),
    };
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".jsonl"))
            .map(str::to_owned)
        else {
            continue;
        };
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let points = migrate_plot::parse_history_jsonl(&text)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some(p) = points.iter().find(|p| p.target.as_deref() != Some(name.as_str())) {
            return Err(format!(
                "{}: a line of target `{}` in the file of `{name}`",
                path.display(),
                p.target.as_deref().unwrap_or("(none)")
            ));
        }
        out.insert(name, points);
    }
    Ok(out)
}

/// The table of `target plot`: each target's last point.
pub fn render_table(histories: &BTreeMap<String, Vec<HistoryPoint>>) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{:<26} {:>4} {:<10} {:>6} {:>8} {:>6} {:>8} {:>5} {:>8}",
        "target", "runs", "commit", "units", "ver+vbo%", "wrong", "moved%", "rnd", "wall_s"
    );
    for (name, points) in histories {
        let Some(p) = points.last() else { continue };
        let ver = if p.plan_only {
            "-".to_owned()
        } else {
            format!("{:.1}", p.pct(p.totals.verified + p.totals.verified_by_outcome))
        };
        let moved = p.moved_pct().map_or_else(|| "-".to_owned(), |m| format!("{m:.1}"));
        let _ = writeln!(
            s,
            "{:<26} {:>4} {:<10} {:>6} {:>8} {:>6} {:>8} {:>5} {:>8.0}{}",
            name,
            points.len(),
            p.commit.chars().take(10).collect::<String>(),
            p.totals.total,
            ver,
            p.totals.wrong,
            moved,
            p.rounds,
            p.wall_secs(),
            p.judge_label()
        );
    }
    s
}

/// A palette of series colours, reused in order.
const COLORS: [&str; 8] =
    ["#2563eb", "#16a34a", "#d97706", "#9333ea", "#0891b2", "#be123c", "#4d7c0f", "#475569"];

fn movement_panels(census: bool, step: f64) -> Vec<(&'static str, f64)> {
    let mut panels =
        vec![("verified + verified_by_outcome %", 0.0), ("moved % (movers final / round 1)", step)];
    if census {
        panels.push(("moved % (owned entities)", 2.0 * step));
        panels.push(("moved % (written declarations)", 3.0 * step));
    }
    panels
}

/// The SVG of `target plot`: per target, verified + vbo % and moved % by
/// run, and a red ring on each run with `wrong` above 0.
#[allow(clippy::cast_precision_loss, reason = "plot coordinates")]
pub fn render_svg(histories: &BTreeMap<String, Vec<HistoryPoint>>) -> String {
    let (width, panel_h, left, top, gap) = (900.0, 260.0, 60.0, 40.0, 60.0);
    let plot_w = width - left - 220.0;
    let runs = histories.values().map(Vec::len).max().unwrap_or(0).max(2);
    let x = |i: usize| left + plot_w * (i as f64) / ((runs - 1) as f64);
    let census = histories.values().flatten().any(|p| p.written.is_some());
    let height =
        top + 2.0 * panel_h + gap + 40.0 + if census { 2.0 * (panel_h + gap) } else { 0.0 };
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="sans-serif" font-size="12">"#
    );
    let _ = writeln!(s, r#"<rect width="100%" height="100%" fill="white"/>"#);
    for (title, off) in movement_panels(census, panel_h + gap) {
        let y0 = top + off;
        let _ = writeln!(
            s,
            r##"<text x="{left}" y="{}" font-weight="bold">{title}</text><rect x="{left}" y="{y0}" width="{plot_w}" height="{panel_h}" fill="none" stroke="#999"/>"##,
            y0 - 8.0
        );
        for pct in [0, 25, 50, 75, 100] {
            let y = y0 + panel_h * (1.0 - f64::from(pct) / 100.0);
            let _ = writeln!(
                s,
                r##"<line x1="{left}" y1="{y}" x2="{}" y2="{y}" stroke="#eee"/><text x="{}" y="{}" text-anchor="end">{pct}</text>"##,
                left + plot_w,
                left - 6.0,
                y + 4.0
            );
        }
    }
    for (k, (name, points)) in histories.iter().enumerate() {
        let color = COLORS[k % COLORS.len()];
        let mut series = |off: f64, value: &dyn Fn(&HistoryPoint) -> Option<f64>| {
            let coords: Vec<(f64, f64, bool)> = points
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    value(p).map(|v| {
                        (
                            x(i),
                            top + off + panel_h * (1.0 - v.clamp(0.0, 100.0) / 100.0),
                            p.totals.wrong > 0,
                        )
                    })
                })
                .collect();
            if coords.len() > 1 {
                let pts: Vec<String> =
                    coords.iter().map(|(a, b, _)| format!("{a:.1},{b:.1}")).collect();
                let _ = writeln!(
                    s,
                    r#"<polyline points="{}" fill="none" stroke="{color}" stroke-width="2"/>"#,
                    pts.join(" ")
                );
            }
            for (a, b, wrong) in coords {
                let _ = writeln!(s, r#"<circle cx="{a:.1}" cy="{b:.1}" r="3" fill="{color}"/>"#);
                if wrong {
                    let _ = writeln!(
                        s,
                        r##"<circle cx="{a:.1}" cy="{b:.1}" r="7" fill="none" stroke="#dc2626" stroke-width="2"/>"##
                    );
                }
            }
        };
        series(0.0, &|p| {
            (!p.plan_only).then(|| p.pct(p.totals.verified + p.totals.verified_by_outcome))
        });
        series(panel_h + gap, &HistoryPoint::moved_pct);
        if census {
            series(2.0 * (panel_h + gap), &|p| p.owned.and_then(|(m, s)| migrate::moved_pct(m, s)));
            series(3.0 * (panel_h + gap), &|p| {
                p.written.and_then(|(m, s)| migrate::moved_pct(m, s))
            });
        }
        let ly = top + 14.0 * (k as f64) + 4.0;
        let _ = writeln!(
            s,
            r#"<rect x="{}" y="{}" width="10" height="10" fill="{color}"/><text x="{}" y="{}">{}</text>"#,
            left + plot_w + 16.0,
            ly,
            left + plot_w + 32.0,
            ly + 9.0,
            xml_escape(name)
        );
    }
    let _ = writeln!(
        s,
        r##"<text x="{left}" y="{}" fill="#dc2626">a red ring: wrong &gt; 0 in that run</text></svg>"##,
        height - 12.0
    );
    s
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The SVG `target plot` writes.
pub fn svg_path(repo: &Path) -> PathBuf {
    repo.join("bench").join("results").join("targets").join("history.svg")
}

// ---------------------------------------------------------------------------
// `target sweep`

/// The options of `target sweep`: a tier, and `target run`'s options for
/// every target of it.
pub fn parse_sweep_args(args: &[String]) -> Result<(String, RunOptions), String> {
    let mut tier = None;
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--tier" if tier.is_none() => {
                tier = Some(it.next().cloned().ok_or("--tier needs a value")?);
            }
            "--tier" => return Err("--tier given twice".to_owned()),
            "--plan-only" | "--no-tests" | "--keep" | "--fresh-baseline" => {
                return Err(format!("{arg} is an option of `target run`, not of `sweep`"));
            }
            a => rest.push(a.to_owned()),
        }
    }
    let tier = tier.ok_or("missing --tier <tier>")?;
    if !TIERS.contains(&tier.as_str()) {
        return Err(format!("tier `{tier}` is not one of {}", TIERS.join(", ")));
    }
    // `run`'s parser, with a stand-in target in the place of each one.
    rest.insert(0, "<target>".to_owned());
    let mut o = parse_run_args(&rest)?;
    o.target.clear();
    Ok((tier, o))
}

/// `target sweep`: `target run` of every target of `tier` that is not
/// parked, in the registry's order, each whatever the one before did.
/// `Ok(true)` when every run passed.
pub fn sweep(
    repo: &Path,
    tier: &str,
    o: &RunOptions,
    env: &Env,
    out: &mut (dyn Write + Send),
) -> Result<bool, Failure> {
    let targets = load(repo).map_err(Failure::Error)?;
    let chosen: Vec<&Target> =
        targets.iter().filter(|t| t.tier == tier && t.state != "parked").collect();
    let parked = targets.iter().filter(|t| t.tier == tier && t.state == "parked").count();
    say(
        out,
        &format!("sweep {tier}: {} target(s), {parked} parked target(s) not run", chosen.len()),
    );
    let mut ends = Vec::new();
    for t in &chosen {
        say(out, &format!("sweep {tier}: target {}", t.name));
        let run_o = RunOptions { target: t.name.clone(), ..o.clone() };
        let end = match run(repo, &run_o, env, out) {
            Ok(true) => "passed".to_owned(),
            Ok(false) => "failed".to_owned(),
            Err(Failure::Usage(e) | Failure::Error(e)) => format!("error: {e}"),
        };
        ends.push((t.name.clone(), end));
    }
    let passed = ends.iter().filter(|(_, e)| e == "passed").count();
    say(out, &format!("sweep {tier}: {passed} of {} passed", ends.len()));
    for (name, end) in &ends {
        say(out, &format!("  {name}: {end}"));
    }
    Ok(passed == ends.len())
}

// ---------------------------------------------------------------------------
// Entry point

/// Runs `corpus target <args>` with an injectable `env` and `out`.
pub fn dispatch(
    repo: &Path,
    args: &[String],
    env: &Env,
    out: &mut (dyn Write + Send),
) -> Result<bool, Failure> {
    match args.split_first() {
        Some((cmd, rest)) if cmd == "list" => {
            if let Some(a) = rest.first() {
                return Err(Failure::Usage(format!("unexpected argument `{a}`")));
            }
            let targets = load(repo).map_err(Failure::Error)?;
            let _ = out.write_all(render_list(&targets).as_bytes());
            Ok(true)
        }
        Some((cmd, rest)) if cmd == "run" => {
            let mut o = parse_run_args(rest).map_err(Failure::Usage)?;
            o.baseline_root.clone_from(&env_baseline_root());
            run(repo, &o, env, out)
        }
        Some((cmd, rest)) if cmd == "sweep" => {
            let (tier, mut o) = parse_sweep_args(rest).map_err(Failure::Usage)?;
            o.baseline_root.clone_from(&env_baseline_root());
            sweep(repo, &tier, &o, env, out)
        }
        Some((cmd, rest)) if cmd == "plot" => {
            let dir = match rest {
                [] => None,
                [flag, d] if flag == "--history-dir" => Some(PathBuf::from(d)),
                _ => return Err(Failure::Usage("plot takes only --history-dir <dir>".to_owned())),
            };
            let dir = history_dir(repo, dir.as_deref());
            let histories = read_histories(&dir).map_err(Failure::Error)?;
            let _ = out.write_all(render_table(&histories).as_bytes());
            let svg = svg_path(repo);
            if let Some(parent) = svg.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    Failure::Error(format!("cannot create {}: {e}", parent.display()))
                })?;
            }
            fs::write(&svg, render_svg(&histories))
                .map_err(|e| Failure::Error(format!("cannot write {}: {e}", svg.display())))?;
            say(out, &format!("svg {}", svg.strip_prefix(repo).unwrap_or(&svg).display()));
            Ok(true)
        }
        Some((cmd, _)) => Err(Failure::Usage(format!("unknown target command `{cmd}`"))),
        None => Err(Failure::Usage("missing target command".to_owned())),
    }
}

/// `$SLIP_BUILD_ROOT/baseline`, the baseline cache's root, when set.
fn env_baseline_root() -> Option<PathBuf> {
    std::env::var_os("SLIP_BUILD_ROOT")
        .filter(|v| !v.is_empty())
        .map(|r| PathBuf::from(r).join("baseline"))
}

fn process_env() -> Env {
    Env {
        corpus_dir: std::env::var_os("SLIP_CORPUS_DIR"),
        target_dir: std::env::var_os("CARGO_TARGET_DIR"),
        path: std::env::var_os("PATH"),
        probe_cache: None,
    }
}

/// `target run` with `o` from the process's environment, as a command:
/// 0 passed, 1 a measured failure, 2 an error (`corpus support-tests`).
pub fn run_main(repo: &Path, o: &RunOptions) -> ExitCode {
    let mut o = o.clone();
    o.baseline_root = env_baseline_root();
    let mut stdout = std::io::stdout();
    exit_code(run(repo, &o, &process_env(), &mut stdout))
}

fn exit_code(r: Result<bool, Failure>) -> ExitCode {
    match r {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(Failure::Usage(e)) => {
            eprintln!("xtask corpus target: {e}\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(e)) => {
            eprintln!("xtask corpus target: {e}");
            ExitCode::from(2)
        }
    }
}

/// Entry point for `cargo xtask corpus target`.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let mut stdout = std::io::stdout();
    exit_code(dispatch(repo, args, &process_env(), &mut stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORPORA: &str = "[tiny]\nkiln = \"tiny\"\n";

    fn registry(body: &str) -> String {
        format!(
            "[root]\ncorpus = \"tiny\"\nfrom = \"legacy\"\nto = \"acme\"\ntests = [\"T1\"]\n\
             owned = [\"src\"]\ntier = \"landing\"\nstate = \"met\"\njobs = 3\n\
             policy = \"p/root.policy\"\n\
             [[root.excluded]]\nunit = \"lib/x.cpp\"\nwhy = \"Kiln request K-1\"\nuntil = \"K-1 lands\"\n\
             {body}"
        )
    }

    fn problems(text: &str) -> Vec<String> {
        let read = |rel: &str| match rel {
            "bench/corpora.toml" => Some(CORPORA.to_owned()),
            "p/root.policy" => Some("stay legacy::keep\n".to_owned()),
            "p/bad.policy" => Some("frobnicate legacy::sys::*\n".to_owned()),
            _ => None,
        };
        check(text, &read).into_iter().map(|p| format!("{}: {}", p.line, p.message)).collect()
    }

    fn target<'a>(targets: &'a [Target], name: &str) -> &'a Target {
        find(targets, name).unwrap()
    }

    #[test]
    fn base_inherits_every_key_but_tier_and_state() {
        let text = registry(
            "[root.child]\nbase = \"root\"\ntier = \"nightly\"\nstate = \"planned\"\n\
             tests = [\"T2\", \"T3\"]\n\
             [root.child.grand]\nbase = \"root.child\"\ntier = \"manual\"\nstate = \"parked\"\n\
             why = \"w\"\nuntil = \"u\"\nto = \"other\"\n\
             [[root.child.grand.excluded]]\nunit = \"lib/y.cpp\"\nwhy = \"Slip package P-2\"\n\
             until = \"P-2 lands\"\n",
        );
        assert_eq!(problems(&text), Vec::<String>::new());
        let targets = parse(&text).unwrap();
        let child = target(&targets, "root.child");
        assert_eq!(child.base.as_deref(), Some("root"));
        assert_eq!((child.tier.as_str(), child.state.as_str()), ("nightly", "planned"));
        assert_eq!(child.tests, ["T2", "T3"]);
        // Inherited: the migration, the ownership, the policy, `jobs` and the
        // array tables.
        assert_eq!((child.corpus.as_str(), child.from.as_str()), ("tiny", "legacy"));
        assert_eq!(child.owned, ["src"]);
        assert_eq!(child.jobs, Some(3));
        assert_eq!(child.policy.as_deref(), Some("p/root.policy"));
        assert_eq!(child.excluded.len(), 1);
        assert_eq!(child.excluded[0].subject, "lib/x.cpp");
        assert_eq!(child.max_rounds, migrate::DEFAULT_MAX_ROUNDS);
        // Two levels: the grandchild's own list replaces the inherited one.
        let grand = target(&targets, "root.child.grand");
        assert_eq!(grand.tests, ["T2", "T3"]);
        assert_eq!(grand.to, "other");
        assert_eq!(grand.state, "parked");
        assert_eq!(
            grand.excluded.iter().map(|x| x.subject.as_str()).collect::<Vec<_>>(),
            ["lib/y.cpp"]
        );
    }

    #[test]
    fn residue_budget_is_inherited_and_zero_can_override_it() {
        let text = registry(
            "[root.budget]\nbase = \"root\"\ntier = \"nightly\"\nstate = \"planned\"\nresidue_budget = 2\n\
             [root.inherit]\nbase = \"root.budget\"\ntier = \"nightly\"\nstate = \"planned\"\n\
             [root.strict]\nbase = \"root.budget\"\ntier = \"nightly\"\nstate = \"planned\"\nresidue_budget = 0\n",
        );
        let targets = parse(&text).unwrap();
        let options = |name| {
            migrate_options(Path::new("/repo"), target(&targets, name), &RunOptions::default())
        };
        assert_eq!(options("root").residue_budget, None);
        assert_eq!(options("root.inherit").residue_budget, Some(2));
        assert_eq!(options("root.strict").residue_budget, Some(0));
        assert!(parse(&text.replace("residue_budget = 2", "residue_budget = -2")).is_err());
    }

    #[test]
    fn a_target_without_tier_or_state_is_refused_even_with_a_base() {
        let text = registry("[root.child]\nbase = \"root\"\n");
        assert_eq!(
            problems(&text),
            ["15: `root.child` has no `state`", "15: `root.child` has no `tier`"]
        );
    }

    #[test]
    fn the_lint_refuses_each_rule_of_the_registry() {
        let cases: &[(&str, &str)] = &[
            ("colour = \"red\"\n", "`t`: unknown key `colour`"),
            ("tier = \"hourly\"\n", "`t`: tier `hourly` is not one of"),
            ("state = \"done\"\n", "`t`: state `done` is not one of"),
            ("only = [\"lib/\"]\n", "`t` has both `tests` and `only`"),
            ("base = \"nobody\"\n", "`base` names no target `nobody`"),
            (
                "policy = \"p/bad.policy\"\n",
                "`t`: p/bad.policy: policy: frobnicate legacy::sys::*: unknown entry",
            ),
            ("policy = \"p/missing.policy\"\n", "`t`: policy file p/missing.policy does not exist"),
            ("corpus = \"huge\"\n", "`t`: corpus `huge` is not a table of bench/corpora.toml"),
            ("max_rounds = 0\n", "`t`: `max_rounds` must be positive"),
            ("jobs = \"4\"\n", "`jobs` must be a non-negative integer"),
            ("tests = \"T1\"\n", "`tests` must be an array of strings"),
            (
                "[[t.excluded]]\nunit = \"a.cpp\"\nwhy = \"Kiln request K-2\"\n",
                "`t.excluded`: an entry without `until`",
            ),
            (
                "[[t.frozen]]\nunit = \"a.cpp\"\nuntil = \"never\"\n",
                "`t.frozen`: an entry without `why`",
            ),
            (
                "[[t.patch]]\npath = \"a.patch\"\nwhy = \"w\"\nuntil = \"u\"\nwhen = \"now\"\n",
                "`t.patch`: unknown key `when`",
            ),
            (
                "[[t.expected_diff]]\ntest = \"A.b\"\nwhy = \"T2\"\nuntil = \"u\"\n",
                "`t` is met and its expected difference `A.b` has no `owner`",
            ),
            // H-2: an expected difference names a test of one of the
            // target's binaries; a companion patch exists; both need tests.
            (
                "[[t.expected_diff]]\ntest = \"T9:A.b\"\nwhy = \"T2\"\nuntil = \"u\"\nowner = \"K-1\"\n",
                "`t.expected_diff`: `T9:A.b` is not `<test binary>:<Suite.Name>`",
            ),
            (
                "[[t.patch]]\npath = \"p/none.patch\"\nwhy = \"w\"\nuntil = \"u\"\n",
                "`t`: companion patch p/none.patch does not exist",
            ),
            (
                "[u]\ncorpus = \"tiny\"\nfrom = \"a\"\nto = \"b\"\ntier = \"manual\"\nstate = \"planned\"\n\
                 [[u.patch]]\npath = \"p/root.policy\"\nwhy = \"w\"\nuntil = \"u\"\n",
                "`u.patch` is about tests, and `u` has no `tests`",
            ),
            ("[[t.colours]]\n", "`[[t.colours]]` is not `[[<target>.<list>]]`"),
            ("[[nobody.excluded]]\n", "`[[nobody.excluded]]` names no target `[nobody]`"),
            ("tier = \"daily\"\n", "key `tier` appears twice"),
            ("[t]\n", "target `t` appears twice"),
            ("[Bad_Name]\n", "`[Bad_Name]` is not a target name"),
        ];
        let base = "[t]\ncorpus = \"tiny\"\nfrom = \"legacy\"\nto = \"acme\"\ntests = [\"T1\"]\n\
                    tier = \"landing\"\nstate = \"met\"\n";
        for (extra, want) in cases {
            let text = if extra.contains("tier = \"daily\"") {
                format!("{base}{extra}")
            } else if extra.starts_with("tier") || extra.starts_with("state") {
                base.replace("tier = \"landing\"\n", "").replace("state = \"met\"\n", "")
                    + "tier = \"landing\"\nstate = \"met\"\n"
                    + &extra.replace("tier", "tier_").replace("state", "state_")
            } else {
                format!("{base}{extra}")
            };
            // Keys under test that replace a required one are written in its place.
            let text = match *extra {
                e if e.starts_with("tier = \"hourly\"") => {
                    base.replace("\"landing\"", "\"hourly\"")
                }
                e if e.starts_with("state = \"done\"") => base.replace("\"met\"", "\"done\""),
                e if e.starts_with("corpus") => base.replace("\"tiny\"", "\"huge\""),
                e if e.starts_with("tests = \"") => base.replace("[\"T1\"]", "\"T1\""),
                _ => text,
            };
            let got = problems(&text);
            assert!(
                got.iter().any(|p| p.contains(want)),
                "{extra:?}: expected a problem containing {want:?}, got {got:?}"
            );
        }
    }

    /// F3 of review round 1: a parked target says why and until what, its
    /// own (not inherited), and `target run` refuses it (`run`).
    #[test]
    fn a_parked_target_states_why_and_until_and_only_a_parked_one_does() {
        let parked = registry(
            "[root.p]\nbase = \"root\"\ntier = \"manual\"\nstate = \"parked\"\n\
             why = \"no `only` directive\"\nuntil = \"the directive lands\"\n\
             [root.p.q]\nbase = \"root.p\"\ntier = \"manual\"\nstate = \"planned\"\n",
        );
        assert_eq!(problems(&parked), Vec::<String>::new());
        let targets = parse(&parked).unwrap();
        assert_eq!(target(&targets, "root.p").until.as_deref(), Some("the directive lands"));
        assert_eq!(target(&targets, "root.p.q").why, None, "why/until are not inherited");
        for (body, want) in [
            ("state = \"parked\"\nuntil = \"u\"\n", "`root.x` is parked and has no `why`"),
            ("state = \"parked\"\nwhy = \"w\"\n", "`root.x` is parked and has no `until`"),
            ("state = \"planned\"\nwhy = \"w\"\n", "only a parked target states"),
            ("state = \"parked\"\nwhy = \"\"\nuntil = \"u\"\n", "`root.x`: `why` is empty"),
        ] {
            let text = registry(&format!("[root.x]\nbase = \"root\"\ntier = \"manual\"\n{body}"));
            let got = problems(&text);
            assert!(got.iter().any(|p| p.contains(want)), "{body:?}: {got:?}");
        }
    }

    /// Writes a codemodel-v2 file API reply into `build`: `targets` are
    /// (id, name, dependency ids, compiled sources).
    fn write_reply(build: &Path, targets: &[(&str, &str, &[&str], &[&str])]) {
        let reply = build.join(".cmake/api/v1/reply");
        fs::create_dir_all(&reply).unwrap();
        let s = |v: &str| Value::Str(v.to_owned());
        let obj = |e: Vec<(&str, Value)>| {
            Value::Object(e.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
        };
        let write = |name: &str, v: &Value| {
            fs::write(reply.join(name), json::write_pretty(v).unwrap()).unwrap();
        };
        let jsonfile = |name: &str| obj(vec![("jsonFile", s(name))]);
        write(
            "index-2.json",
            &obj(vec![("reply", obj(vec![("codemodel-v2", jsonfile("codemodel-v2.json"))]))]),
        );
        let mut listed = Vec::new();
        for (id, name, deps, sources) in targets {
            let file = format!("target-{name}.json");
            listed.push(obj(vec![("id", s(id)), ("jsonFile", s(&file))]));
            let doc = obj(vec![
                ("name", s(name)),
                (
                    "dependencies",
                    Value::Array(deps.iter().map(|d| obj(vec![("id", s(d))])).collect()),
                ),
                (
                    "sources",
                    Value::Array(
                        sources
                            .iter()
                            .map(|p| {
                                obj(vec![("path", s(p)), ("compileGroupIndex", Value::Int(0))])
                            })
                            .collect(),
                    ),
                ),
                ("artifacts", Value::Array(vec![obj(vec![("path", s(&format!("bin/{name}")))])])),
            ]);
            write(&file, &doc);
        }
        write(
            "codemodel-v2.json",
            &obj(vec![(
                "configurations",
                Value::Array(vec![obj(vec![("targets", Value::Array(listed))])]),
            )]),
        );
    }

    /// F1 of review round 1: the selection after the configure, from a file
    /// API reply: the union of the tests' closures, less the excluded units,
    /// and their database entries; an excluded unit outside the closure is
    /// an error.
    #[test]
    fn a_closure_target_selects_the_union_of_its_tests_less_the_excluded() {
        let scratch =
            crate::case_scratch::Scratch::in_absolute_test_root_or_temp("wp-targets-select", "")
                .unwrap();
        let build = scratch.path().join("build");
        write_reply(
            &build,
            &[
                ("t1#", "T1", &["lib#"], &["unittests/a.cpp"]),
                ("t2#", "T2", &["lib#", "g#"], &["unittests/b.cpp"]),
                ("lib#", "Lib", &[], &["lib/l.cpp"]),
                ("g#", "gtest", &[], &["/c/tiny/src/third-party/g.cc"]),
                ("x#", "Other", &[], &["lib/x.cpp"]),
            ],
        );
        let model = closure::read_codemodel(&build).unwrap();
        let (source_dir, src) = (Path::new("/c/tiny/src/llvm"), Path::new("/c/tiny/src"));
        let entry = |f: &str| {
            format!(
                "{{\"directory\":\"/c/tiny/build\",\"file\":\"/c/tiny/src/{f}\",\"command\":\"cc\"}}"
            )
        };
        let db = format!(
            "[\n{}\n]\n",
            [
                "llvm/lib/x.cpp",
                "llvm/unittests/a.cpp",
                "third-party/g.cc",
                "llvm/lib/l.cpp",
                "llvm/unittests/b.cpp"
            ]
            .map(entry)
            .join(",\n")
        );
        let text = "[t]\ncorpus = \"tiny\"\nfrom = \"legacy\"\nto = \"acme\"\ntests = [\"T1\", \"T2\"]\n\
                    tier = \"manual\"\nstate = \"planned\"\n\
                    [[t.excluded]]\nunit = \"third-party/g.cc\"\nwhy = \"w\"\nuntil = \"u\"\n\
                    [t.one]\nbase = \"t\"\ntests = [\"T1\"]\ntier = \"manual\"\nstate = \"planned\"\n\
                    [[t.one.excluded]]\nunit = \"llvm/lib/x.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
        let targets = parse(text).unwrap();
        let sel =
            select(target(&targets, "t"), &model, &build, source_dir, src, db.as_bytes()).unwrap();
        let selection = super::super::support_tests::obj(selection_fields(
            target(&targets, "t"),
            sel.units.len(),
        ));
        assert_eq!(
            migrate::premise_text(false, Some(&selection)),
            "closed_world=false excluded=third-party/g.cc (w)"
        );
        assert_eq!(sel.targets, ["Lib", "T1", "T2", "gtest"]);
        assert_eq!(
            sel.units.iter().map(String::as_str).collect::<Vec<_>>(),
            ["llvm/lib/l.cpp", "llvm/unittests/a.cpp", "llvm/unittests/b.cpp"],
            "the union of both closures, without the excluded gtest unit"
        );
        assert!(sel.missing.is_empty());
        let want = format!(
            "[\n{}\n]\n",
            ["llvm/unittests/a.cpp", "llvm/lib/l.cpp", "llvm/unittests/b.cpp"]
                .map(entry)
                .join(",\n")
        );
        assert_eq!(String::from_utf8(sel.database).unwrap(), want);
        let err = select(target(&targets, "t.one"), &model, &build, source_dir, src, db.as_bytes())
            .unwrap_err();
        assert!(err.contains("excludes `llvm/lib/x.cpp`, which is not in the closure"), "{err}");
    }

    #[test]
    fn a_base_cycle_and_excluded_without_tests_are_refused() {
        let text = "[a]\nbase = \"b\"\ntier = \"manual\"\nstate = \"planned\"\n\
                    [b]\nbase = \"a\"\ntier = \"manual\"\nstate = \"planned\"\n";
        assert!(
            problems(text).iter().any(|p| p.contains("`base` makes a cycle")),
            "{:?}",
            problems(text)
        );
        let text = "[s]\ncorpus = \"tiny\"\nfrom = \"legacy\"\nto = \"acme\"\nonly = [\"lib/\"]\n\
                    tier = \"manual\"\nstate = \"planned\"\n\
                    [[s.excluded]]\nunit = \"lib/a.cpp\"\nwhy = \"w\"\nuntil = \"u\"\n";
        assert_eq!(
            problems(text),
            ["9: `s.excluded` keeps units out of a closure, and `s` has no `tests`"]
        );
    }

    #[test]
    fn an_owned_expected_diff_of_a_met_target_passes() {
        let text = registry(
            "[[root.expected_diff]]\ntest = \"T1:PassManager.Name\"\n\
             why = \"a pass name derived from the type's spelling\"\n\
             until = \"never: the name is the namespace's\"\nowner = \"Slip package P-9\"\n",
        );
        assert_eq!(problems(&text), Vec::<String>::new());
        let targets = parse(&text).unwrap();
        assert_eq!(
            target(&targets, "root").expected_diff[0].owner.as_deref(),
            Some("Slip package P-9")
        );
    }

    #[test]
    fn the_repository_registry_passes_and_declares_every_design_target() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let text = fs::read_to_string(repo.join(REGISTRY)).unwrap();
        let found = check(&text, &|rel| fs::read_to_string(repo.join(rel)).ok());
        assert_eq!(found, Vec::new());
        let targets = parse(&text).unwrap();
        for name in [
            "support",
            "tp.dependency-stays",
            "ir.dependency-stays",
            "support.stay-sys",
            "support.stay-vocab",
            "support.rename-sys",
            "lib-support-slice",
            "lib-ir-slice",
        ] {
            assert_eq!(target(&targets, name).state, "planned", "{name}");
        }
        // A-series children, B1, and B7 keep broad ownership and stay parked
        // until narrowed at fan-out.
        for name in [
            "adt",
            "ir-small",
            "leaves",
            "object",
            "object.rename-yaml",
            "debuginfo",
            "analysis",
            "passes",
            "codegen",
            "support.dependents-stay",
        ] {
            let t = target(&targets, name);
            assert_eq!(t.state, "parked", "{name}");
            assert_eq!(t.why.as_deref(), Some("narrowed at fan-out"), "{name}");
            assert_eq!(t.until.as_deref(), Some("narrowed at fan-out"), "{name}");
        }
        // Every target inheriting broad `src/llvm` ownership must be parked
        // so it cannot trip the run-level closure check on uncompiled subtrees.
        for t in &targets {
            if t.owned.iter().any(|o| o == "src/llvm") {
                assert_eq!(
                    t.state, "parked",
                    "{} carries broad src/llvm ownership and must be parked",
                    t.name
                );
            }
        }
        // B5 waits for the `only` directive: no run may record support's
        // migration under its name.
        let only_sys = target(&targets, "support.only-sys");
        assert_eq!(only_sys.state, "parked");
        assert!(only_sys.until.as_deref().is_some_and(|u| u.contains("`only` directive")));
        assert_eq!(target(&targets, "leaves").tests.len(), 16);
        assert_eq!(target(&targets, "codegen").tests.len(), 21);
        // The registry row is `corpus support-tests`'s (WP-364) selection,
        // which is now its alias.
        let support = target(&targets, "support");
        assert_eq!(support.tests, ["SupportTests"]);
        assert_eq!(support.closure_targets, ["LLVMCore"]);
        assert!(support.owned.iter().any(|o| o == "src/llvm/lib/IR"));
        assert!(support.owned.iter().any(|o| o == "src/llvm/lib/Support"));
        assert!(support.owned.iter().any(|o| o == "src/third-party/unittest"));
        assert!(support.excluded.is_empty(), "Kiln WP-5109 covers gtest-all.cc");
        assert_eq!(super::super::support_tests::TARGET, support.name);
        // Non-support targets must not inherit `support`'s LLVMCore closure.
        for name in [
            "adt",
            "ir-small",
            "leaves",
            "object",
            "debuginfo",
            "analysis",
            "passes",
            "codegen",
            "tp.dependency-stays",
            "ir.dependency-stays",
        ] {
            assert!(target(&targets, name).closure_targets.is_empty(), "{name}");
        }
        // B3-B6 are shapes on the [support] closure and intentionally inherit
        // its LLVMCore closure and narrowed ownership.
        for name in
            ["support.stay-sys", "support.stay-vocab", "support.only-sys", "support.rename-sys"]
        {
            let child = target(&targets, name);
            assert_eq!(child.closure_targets, support.closure_targets, "{name}");
            assert_eq!(child.owned, support.owned, "{name}");
            assert_eq!(child.readonly, support.readonly, "{name}");
            assert_eq!(child.unobserved, support.unobserved, "{name}");
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "recorded LLVM SupportTests + LLVMCore codemodel fixture"
    )]
    fn recorded_support_codemodel() -> BTreeMap<String, closure::TargetInfo> {
        let mk = |name: &str, deps: &[&str], compiled: &[&str]| closure::TargetInfo {
            name: name.to_owned(),
            dependencies: deps.iter().map(|s| (*s).to_owned()).collect(),
            compiled: compiled.iter().map(|s| (*s).to_owned()).collect(),
            artifacts: vec![format!("bin/{name}")],
            ..Default::default()
        };
        [
            (
                "st#",
                mk(
                    "SupportTests",
                    &["sup#", "tsup#", "gtest#", "gmain#"],
                    &["unittests/Support/Casting.cpp", "unittests/Support/Path.cpp"],
                ),
            ),
            ("tsup#", mk("LLVMTestingSupport", &["sup#"], &["lib/Testing/Support/Error.cpp"])),
            (
                "sup#",
                mk(
                    "LLVMSupport",
                    &["dem#"],
                    &["lib/Support/Path.cpp", "lib/Support/BLAKE3/blake3.c"],
                ),
            ),
            ("dem#", mk("LLVMDemangle", &[], &["lib/Demangle/Demangle.cpp"])),
            (
                "gtest#",
                mk(
                    "llvm_gtest",
                    &["sup#"],
                    &[
                        "/c/llvm/src/third-party/unittest/googletest/src/gtest-all.cc",
                        "/c/llvm/src/third-party/unittest/googlemock/src/gmock-all.cc",
                    ],
                ),
            ),
            (
                "gmain#",
                mk(
                    "llvm_gtest_main",
                    &["gtest#"],
                    &["/c/llvm/src/third-party/unittest/UnitTestMain/TestMain.cpp"],
                ),
            ),
            (
                "core#",
                mk(
                    "LLVMCore",
                    &["bf#", "dem#", "rem#", "sup#", "tp#", "igen#"],
                    &["lib/IR/Value.cpp"],
                ),
            ),
            ("bf#", mk("LLVMBinaryFormat", &["sup#"], &["lib/BinaryFormat/Dwarf.cpp"])),
            ("rem#", mk("LLVMRemarks", &["bsr#", "sup#"], &["lib/Remarks/RemarkLinker.cpp"])),
            (
                "bsr#",
                mk("LLVMBitstreamReader", &["sup#"], &["lib/Bitstream/Reader/BitstreamReader.cpp"]),
            ),
            ("tp#", mk("LLVMTargetParser", &["sup#"], &["lib/TargetParser/Host.cpp"])),
            ("igen#", mk("intrinsics_gen", &["mtbl#"], &[])),
            (
                "mtbl#",
                mk(
                    "llvm-min-tblgen",
                    &["tbl#", "tblb#", "sup#"],
                    &[
                        "utils/TableGen/ARMTargetDefEmitter.cpp",
                        "utils/TableGen/Attributes.cpp",
                        "utils/TableGen/DirectiveEmitter.cpp",
                        "utils/TableGen/IntrinsicEmitter.cpp",
                        "utils/TableGen/RISCVTargetDefEmitter.cpp",
                        "utils/TableGen/TableGen.cpp",
                        "utils/TableGen/VTEmitter.cpp",
                    ],
                ),
            ),
            ("tbl#", mk("LLVMTableGen", &["sup#"], &["lib/TableGen/Record.cpp"])),
            (
                "tblb#",
                mk("LLVMTableGenBasic", &["tbl#"], &["utils/TableGen/Basic/CodeGenIntrinsics.cpp"]),
            ),
            // Sibling targets outside SupportTests + LLVMCore:
            (
                "cli#",
                mk(
                    "CommandLineInitTests",
                    &["sup#", "gtest#"],
                    &["unittests/Support/CommandLineInit/CommandLineInitTest.cpp"],
                ),
            ),
            (
                "dl#",
                mk(
                    "DynamicLibraryTests",
                    &["sup#", "gtest#", "gmain#"],
                    &[
                        "unittests/Support/DynamicLibrary/DynamicLibraryTest.cpp",
                        "unittests/Support/DynamicLibrary/ExportedFuncs.cpp",
                        "unittests/Support/DynamicLibrary/PipSqueak.cpp",
                    ],
                ),
            ),
        ]
        .into_iter()
        .map(|(id, t)| (id.to_owned(), t))
        .collect()
    }

    /// Registry guard for `[support]`: every compiled unit of the recorded
    /// `SupportTests` + `LLVMCore` closure lies under `owned`, and sibling
    /// uncompiled C/C++ sources under `owned` (separate test binaries in
    /// `unittests/Support`, unused upstream gtest mains, non-host platform
    /// files) are accounted for in `unobserved` (and `readonly` where
    /// applicable) so the run-level closure check passes.
    #[test]
    fn support_owned_closure_covers_uncompiled_subtrees_as_unobserved_and_readonly() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let targets = parse(&fs::read_to_string(repo.join(REGISTRY)).unwrap()).unwrap();
        let support = target(&targets, "support");

        let covered = |path: &str, entries: &[String]| {
            entries.iter().any(|e| path == e || path.starts_with(&format!("{e}/")))
        };
        let model = recorded_support_codemodel();

        let src = Path::new("/c/llvm/src");
        let source_dir = Path::new("/c/llvm/src/llvm");
        let build = Path::new("/c/llvm/build");
        let sel = select(support, &model, build, source_dir, src, b"[]").unwrap();

        // 1. Every compiled unit in SupportTests + LLVMCore is covered by `owned`.
        for unit in &sel.units {
            let corpus_rel = format!("src/{unit}");
            assert!(
                covered(&corpus_rel, &support.owned),
                "compiled closure unit `{corpus_rel}` is outside [support].owned"
            );
            if !unit.contains("/BLAKE3/") {
                assert!(
                    !covered(&corpus_rel, &support.readonly),
                    "compiled closure unit `{corpus_rel}` is unexpectedly in [support].readonly"
                );
                assert!(
                    !covered(&corpus_rel, &support.unobserved),
                    "compiled closure unit `{corpus_rel}` is unexpectedly in [support].unobserved"
                );
            }
        }

        // 2. Sibling uncompiled sources under [support].owned are accounted for
        //    in `unobserved` (and in `readonly` for non-Windows C/C++ files).
        let uncompiled_sources = [
            ("src/llvm/unittests/Support/CommandLineInit/CommandLineInitTest.cpp", true),
            ("src/llvm/unittests/Support/DynamicLibrary/DynamicLibraryTest.cpp", true),
            ("src/llvm/unittests/Support/DynamicLibrary/ExportedFuncs.cpp", true),
            ("src/llvm/unittests/Support/DynamicLibrary/PipSqueak.cpp", true),
            ("src/third-party/unittest/googlemock/src/gmock_main.cc", true),
            ("src/third-party/unittest/googletest/src/gtest_main.cc", true),
            ("src/llvm/lib/Support/BLAKE3/blake3_avx2.c", true),
            ("src/llvm/lib/Support/rpmalloc/rpmalloc.c", true),
            ("src/llvm/lib/Support/Windows/Path.inc", false),
            ("src/llvm/lib/TargetParser/Windows/Host.inc", false),
        ];
        for (path, must_be_readonly) in uncompiled_sources {
            assert!(covered(path, &support.owned), "expected `{path}` under [support].owned");
            assert!(
                !sel.units.contains(path.strip_prefix("src/").unwrap()),
                "unexpectedly in closure: `{path}`"
            );
            assert!(
                covered(path, &support.unobserved),
                "uncompiled owned source `{path}` must be covered by [support].unobserved"
            );
            if must_be_readonly {
                assert!(
                    covered(path, &support.readonly),
                    "uncompiled owned source `{path}` must be covered by [support].readonly"
                );
            }
        }
    }

    #[test]
    fn closure_targets_validation_and_selection() {
        // Rejected with `only`, without `tests`, on duplicate, or overlapping `tests`.
        let with_only = "[s]\ncorpus = \"tiny\"\nfrom = \"a\"\nto = \"b\"\nonly = [\"lib/\"]\n\
                         closure_targets = [\"Extra\"]\ntier = \"manual\"\nstate = \"planned\"\n";
        assert!(
            problems(with_only).iter().any(|p| p.contains("both `closure_targets` and `only`"))
        );

        let no_tests = "[s]\ncorpus = \"tiny\"\nfrom = \"a\"\nto = \"b\"\n\
                        closure_targets = [\"Extra\"]\ntier = \"manual\"\nstate = \"planned\"\n";
        assert!(problems(no_tests).iter().any(|p| p.contains("has no `tests`")));

        let dup = "[s]\ncorpus = \"tiny\"\nfrom = \"a\"\nto = \"b\"\ntests = [\"T1\"]\n\
                   closure_targets = [\"Extra\", \"Extra\"]\ntier = \"manual\"\nstate = \"planned\"\n";
        assert!(problems(dup).iter().any(|p| p.contains("more than once")));

        let overlap = "[s]\ncorpus = \"tiny\"\nfrom = \"a\"\nto = \"b\"\ntests = [\"T1\"]\n\
                       closure_targets = [\"T1\"]\ntier = \"manual\"\nstate = \"planned\"\n";
        assert!(problems(overlap).iter().any(|p| p.contains("both `tests` and `closure_targets`")));

        // Valid target inherits and overrides `closure_targets`, and `select`
        // unions `tests` and `closure_targets` link closures.
        let text = "\
[root]
corpus = \"tiny\"
from = \"legacy\"
to = \"acme\"
tests = [\"T1\"]
closure_targets = [\"ExtraLib\"]
tier = \"landing\"
state = \"planned\"

[child]
base = \"root\"
closure_targets = []
tier = \"daily\"
state = \"planned\"
";
        assert_eq!(problems(text), Vec::<String>::new());
        let parsed = parse(text).unwrap();
        let root = target(&parsed, "root");
        assert_eq!(root.closure_targets, ["ExtraLib"]);
        assert!(target(&parsed, "child").closure_targets.is_empty());

        let mut model = BTreeMap::new();
        model.insert(
            "t1".to_owned(),
            closure::TargetInfo {
                name: "T1".to_owned(),
                dependencies: vec!["sup".to_owned()],
                compiled: vec!["unittests/t1.cpp".to_owned()],
                artifacts: vec!["bin/T1".to_owned()],
                ..Default::default()
            },
        );
        model.insert(
            "sup".to_owned(),
            closure::TargetInfo {
                name: "Support".to_owned(),
                dependencies: vec![],
                compiled: vec!["lib/s.cpp".to_owned()],
                artifacts: vec!["lib/libSupport.a".to_owned()],
                ..Default::default()
            },
        );
        model.insert(
            "extra".to_owned(),
            closure::TargetInfo {
                name: "ExtraLib".to_owned(),
                dependencies: vec!["extra_dep".to_owned()],
                compiled: vec!["lib/ir.cpp".to_owned()],
                artifacts: vec!["lib/libExtraLib.a".to_owned()],
                ..Default::default()
            },
        );
        model.insert(
            "extra_dep".to_owned(),
            closure::TargetInfo {
                name: "ExtraDep".to_owned(),
                dependencies: vec![],
                compiled: vec!["lib/rem.cpp".to_owned()],
                artifacts: vec![],
                ..Default::default()
            },
        );
        let src = Path::new("/c/tiny/src");
        let build = Path::new("/c/tiny/build");
        let db = br#"[
          {"directory":"/c/tiny/build","command":"cc -c ../src/unittests/t1.cpp","file":"../src/unittests/t1.cpp"},
          {"directory":"/c/tiny/build","command":"cc -c ../src/lib/s.cpp","file":"../src/lib/s.cpp"},
          {"directory":"/c/tiny/build","command":"cc -c ../src/lib/ir.cpp","file":"../src/lib/ir.cpp"},
          {"directory":"/c/tiny/build","command":"cc -c ../src/lib/rem.cpp","file":"../src/lib/rem.cpp"}
        ]"#;
        let sel = select(root, &model, build, src, src, db).unwrap();
        assert_eq!(sel.targets, ["ExtraDep", "ExtraLib", "Support", "T1"]);
        assert_eq!(
            sel.units,
            BTreeSet::from([
                "lib/ir.cpp".to_owned(),
                "lib/rem.cpp".to_owned(),
                "lib/s.cpp".to_owned(),
                "unittests/t1.cpp".to_owned(),
            ])
        );
        assert!(sel.missing.is_empty());
    }

    /// WP-432, spec/harness.md §6.6.1 and spec/edits.md §2.1.
    #[test]
    fn dependency_stays_generated_headers_are_readonly_inside_rebuilt_build() {
        use slip_model::transform::{FileClass, Ownership};

        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let targets = parse(&fs::read_to_string(repo.join(REGISTRY)).unwrap()).unwrap();
        let b2 = target(&targets, "tp.dependency-stays");
        let opts = migrate_options(repo, b2, &RunOptions::default());
        assert!(opts.closed_world, "the closure includes gtest-all.cc");

        let layout = Layout::new(Path::new("/corpus"), &b2.corpus);
        let (owned, readonly, rebuilt) =
            migrate::resolve_ownership(&b2.corpus, &layout, &opts).unwrap();
        let paths = |paths: Vec<PathBuf>| {
            let mut bytes: Vec<Vec<u8>> =
                paths.iter().map(|path| path.as_os_str().as_encoded_bytes().to_vec()).collect();
            bytes.sort();
            bytes
        };
        let mut files =
            Ownership { owned: paths(owned), readonly: paths(readonly), rebuilt: paths(rebuilt) };
        files.validate().unwrap();
        for header in
            ["build/include/llvm/Config/abi-breaking.h", "build/include/llvm/Support/Extension.def"]
        {
            let path = layout.dir.join(header);
            let (class, entry) = files.class_of(path.as_os_str().as_encoded_bytes());
            assert_eq!(class, FileClass::ReadOnly, "{header}");
            assert!(entry.is_some(), "{header} is covered by an explicit entry");
        }
        assert_eq!(
            files.class(b"/corpus/llvm/build/include/llvm/IR/IntrinsicEnums.inc"),
            FileClass::Rebuilt
        );

        files.readonly.push(b"/corpus/llvm/build".to_vec());
        files.readonly.sort();
        assert_eq!(
            files.validate().unwrap_err(),
            "rebuilt[0]: a rebuilt entry is also in readonly"
        );
    }

    /// WP-724, spec/harness.md §6.6.1 and spec/edits.md §2.1: only LLVM's IR
    /// library migrates, and what is generated from it is rebuilt.
    #[test]
    fn ir_dependency_stays_owns_the_ir_library_and_nothing_else() {
        use slip_model::transform::{FileClass, Ownership};

        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let targets = parse(&fs::read_to_string(repo.join(REGISTRY)).unwrap()).unwrap();
        let (slice, stays) =
            (target(&targets, "lib-ir-slice"), target(&targets, "ir.dependency-stays"));
        assert_eq!(stays.owned, slice.owned);
        assert_eq!(stays.only, slice.only);
        assert!(slice.readonly.is_empty() && slice.unobserved.is_empty(), "the slice is as it was");

        let opts = migrate_options(repo, stays, &RunOptions::default());
        let layout = Layout::new(Path::new("/corpus"), &stays.corpus);
        let (owned, readonly, rebuilt) =
            migrate::resolve_ownership(&stays.corpus, &layout, &opts).unwrap();
        let bytes = |paths: Vec<PathBuf>| {
            let mut bytes: Vec<Vec<u8>> =
                paths.iter().map(|path| path.as_os_str().as_encoded_bytes().to_vec()).collect();
            bytes.sort();
            bytes
        };
        let files =
            Ownership { owned: bytes(owned), readonly: bytes(readonly), rebuilt: bytes(rebuilt) };
        files.validate().unwrap();
        // An unlisted file is read-only too, so the rows below cannot tell
        // whether these two are listed.
        for dir in ["src/llvm", "src/third-party"] {
            let dir = layout.dir.join(dir).as_os_str().as_encoded_bytes().to_vec();
            assert!(files.readonly.contains(&dir));
        }
        for (file, class) in [
            ("src/llvm/include/llvm/IR/Value.h", FileClass::Owned),
            ("src/llvm/lib/IR/Value.cpp", FileClass::Owned),
            ("build/include/llvm/IR/IntrinsicEnums.inc", FileClass::Rebuilt),
            ("src/llvm/include/llvm/ADT/DenseMap.h", FileClass::ReadOnly),
            ("src/llvm/include/llvm/IRReader/IRReader.h", FileClass::ReadOnly),
            ("src/llvm/include/llvm/Support/Casting.h", FileClass::ReadOnly),
            ("src/llvm/include/llvm-c/Core.h", FileClass::ReadOnly),
            ("src/llvm/lib/Support/APInt.cpp", FileClass::ReadOnly),
            ("build/include/llvm/CodeGen/GenVT.inc", FileClass::ReadOnly),
            ("build/include/llvm/Config/llvm-config.h", FileClass::ReadOnly),
            ("build/include/llvm/Frontend/OpenACC/ACC.inc", FileClass::ReadOnly),
            ("build/include/llvm/Support/Extension.def", FileClass::ReadOnly),
            ("build/include/llvm/TargetParser/ARMTargetParserDef.inc", FileClass::ReadOnly),
        ] {
            let path = layout.dir.join(file);
            assert_eq!(files.class(path.as_os_str().as_encoded_bytes()), class, "{file}");
        }
    }

    #[test]
    fn the_filtered_database_keeps_closure_entries_byte_for_byte() {
        let src = Path::new("/c/tiny/src");
        // Odd but valid spacing, an escaped quote and a bracket inside strings.
        let db = concat!(
            "[\n",
            "{\n  \"directory\": \"/c/tiny/build/lib\",\n  \"command\": \"cc -DQ=\\\"]\\\" -c ../../src/lib/a.cpp\",\n  \"file\": \"../../src/lib/a.cpp\"\n},\n",
            "{ \"directory\": \"/c/tiny/build\", \"file\": \"/c/tiny/src/lib/b.cpp\", \"arguments\": [\"cc\", \"{\"] }  ,\n",
            "{\"directory\":\"/c/tiny/build\",\"file\":\"/elsewhere/c.cpp\",\"command\":\"cc\"},\n",
            "{\"directory\":\"/c/tiny/build\",\"file\":\"/c/tiny/src/lib/a.cpp\",\"command\":\"cc -O2\"}\n",
            "]\n"
        );
        let units: BTreeSet<String> =
            ["lib/a.cpp", "lib/gone.cpp"].into_iter().map(str::to_owned).collect();
        let (out, missing) = filter_database(db.as_bytes(), src, &units).unwrap();
        let want = concat!(
            "[\n",
            "{\n  \"directory\": \"/c/tiny/build/lib\",\n  \"command\": \"cc -DQ=\\\"]\\\" -c ../../src/lib/a.cpp\",\n  \"file\": \"../../src/lib/a.cpp\"\n},\n",
            "{\"directory\":\"/c/tiny/build\",\"file\":\"/c/tiny/src/lib/a.cpp\",\"command\":\"cc -O2\"}\n",
            "]\n"
        );
        assert_eq!(String::from_utf8(out.clone()).unwrap(), want);
        assert!(json::parse(&out).is_ok());
        assert_eq!(missing, ["lib/gone.cpp"]);
        let none = filter_database(b"[]", src, &BTreeSet::new()).unwrap();
        assert_eq!(none, (b"[\n\n]\n".to_vec(), Vec::new()));
        for bad in [&b"{}"[..], b"[{\"a\":1}", b"[{\"a\":1},,{}]", b"[{}] x"] {
            assert!(
                filter_database(bad, src, &units).is_err(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn wp464_target_run_forwards_the_flatten_assertion() {
        let targets = parse(&registry("")).unwrap();
        let t = target(&targets, "root");
        let mut args = vec!["root".to_owned()];
        let options =
            |a: &[String]| migrate_options(Path::new("/repo"), t, &parse_run_args(a).unwrap());
        assert!(!options(&args).assert_flatten_i4);
        args.push("--assert-flatten-i4".to_owned());
        assert!(options(&args).assert_flatten_i4);
        args.push("--assert-flatten-i4".to_owned());
        assert!(parse_run_args(&args).unwrap_err().contains("given twice"));
    }

    #[test]
    fn run_arguments() {
        let args =
            |a: &[&str]| parse_run_args(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        let o = args(&[
            "support",
            "--no-tests",
            "-j",
            "4",
            "--history-dir",
            "curves",
            "--verify-timeout",
            "60",
        ])
        .unwrap();
        assert_eq!(o.target, "support");
        assert!(o.no_tests && !o.plan_only && !o.keep);
        assert_eq!(o.jobs, Some(4));
        assert_eq!(o.verify_timeout, Some(Duration::from_mins(1)));
        assert_eq!(history_dir(Path::new("/r"), o.history_dir.as_deref()), Path::new("/r/curves"));
        assert_eq!(history_dir(Path::new("/r"), None), Path::new("/r/bench/history/targets"));
        assert_eq!(history_dir(Path::new("/r"), Some(Path::new("/abs"))), Path::new("/abs"));
        assert!(args(&[]).is_err());
        assert!(args(&["a", "b"]).is_err());
        assert!(args(&["a", "-j", "0"]).is_err());
        assert!(args(&["a", "--plan-only", "--plan-only"]).is_err());
        assert!(args(&["a", "--bogus"]).is_err());
    }

    #[test]
    fn the_line_prints_moved_percent() {
        let point = json::parse(
            br#"{"target":"t","commit":"abc","kiln_pin":"def","rounds":3,"stop_reason":"stuck","status":"ok",
                "totals":{"total":10,"wrong":0,"verified":6,"verified_by_outcome":1,"refused":1,"verify_rejected":0,
                "clang_rejected":0,"unchanged":2,"indeterminate":0},
                "movers_round1":200,"movers_final":150,"movers":150,"stayers":50,"pins_added":4,"wall_ns":61000000000,
                "peak_rss_sum":2147483648,"peak_rss_max":1073741824}"#,
        )
        .unwrap();
        let result = json::parse(
            br#"{"rounds":[{"wraps":1},{"wraps":5}],"phases":{"survey":{"wall_ns":2000000000}}}"#,
        )
        .unwrap();
        let l = line(&point, Some(&result));
        assert!(
            l.starts_with("target=t commit=abc kiln_pin=def units=10 verified=6 vbo=1 "),
            "{l}"
        );
        for part in [
            "wrong=0",
            "movers=200->150",
            "moved=75.0%",
            "moved_owned=75.0%(150/200)",
            "pins=4",
            "wraps=5",
            "survey=2s",
            "plan=-",
            "wall=61s",
            "rss_sum=2.0G",
            "rss_max=1.0G",
        ] {
            assert!(l.contains(part), "{part}: {l}");
        }
        assert!(!l.contains("unjudged"), "{l}");
        assert_eq!(moved_pct(Some(0), Some(0)), None);

        let with_unobs = json::parse(
            br#"{"target":"lib-support-slice","commit":"abc","kiln_pin":"def","rounds":2,"stop_reason":"refusal_free","status":"ok",
                "totals":{"total":10,"wrong":0,"verified":10,"verified_by_outcome":0,"refused":0,"verify_rejected":0,
                "clang_rejected":0,"unchanged":0,"indeterminate":0},
                "movers_round1":200,"movers_final":195,"movers":195,"stayers":5,"unobserved_count":19,"unread_owned_headers_count":4,
                "pins_added":1,"wall_ns":61000000000}"#,
        )
        .unwrap();
        let lu = line(&with_unobs, None);
        assert!(lu.contains("unobserved=19"), "{lu}");
        assert!(lu.contains("unread_headers=4"), "{lu}");
    }

    #[test]
    fn the_line_prints_judge_fields_and_met_flag() {
        let ok_point = json::parse(
            br#"{"target":"support","commit":"abc","kiln_pin":"def","rounds":3,"stop_reason":"converged","status":"ok",
                "totals":{"total":10,"wrong":0,"verified":10,"verified_by_outcome":0,"refused":0,"verify_rejected":0,
                "clang_rejected":0,"unchanged":0,"indeterminate":0},
                "movers_round1":200,"movers_final":190,"movers":190,"stayers":10,"pins_added":1,"wall_ns":61000000000,
                "met":true,
                "judge":{"build":"ok","link":"ok","met":true,"tests_passed":1339,"tests_total":1339,"tests_skipped":11,"new_failures":[],"lost":[]}}"#,
        )
        .unwrap();
        let l_ok = line(&ok_point, None);
        for part in ["build=ok", "link=ok", "tests=1339/1339", "skipped=11", "met=true"] {
            assert!(l_ok.contains(part), "{part}: {l_ok}");
        }

        let fail_point = json::parse(
            br#"{"target":"lib-support-slice","commit":"abc","kiln_pin":"def","rounds":3,"stop_reason":"converged","status":"ok",
                "totals":{"total":10,"wrong":0,"verified":10,"verified_by_outcome":0,"refused":0,"verify_rejected":0,
                "clang_rejected":0,"unchanged":0,"indeterminate":0},
                "movers_round1":200,"movers_final":190,"movers":190,"stayers":10,"pins_added":1,"wall_ns":61000000000,
                "met":false,
                "judge":{"build":"fail","link":"fail","met":false,"tests_passed":null,"tests_total":null,"new_failures":[],"lost":[]}}"#,
        )
        .unwrap();
        let l_fail = line(&fail_point, None);
        for part in ["build=fail", "link=fail", "tests=-", "met=false"] {
            assert!(l_fail.contains(part), "{part}: {l_fail}");
        }
    }

    #[test]
    fn plot_reads_one_history_per_target_and_refuses_a_foreign_line() {
        let scratch =
            crate::case_scratch::Scratch::in_absolute_test_root_or_temp("wp-targets-plot", "")
                .unwrap();
        let dir = scratch.path().join("curves");
        let point = |target: &str, verified: u64, r1: u64, fin: u64, wrong: u64| {
            format!(
                "{{\"target\":\"{target}\",\"commit\":\"c\",\"kiln_pin\":\"k\",\"rounds\":2,\"status\":\"ok\",\
                 \"totals\":{{\"total\":10,\"wrong\":{wrong},\"verified\":{verified},\"refused\":{},\
                 \"verify_rejected\":0,\"clang_rejected\":0,\"unchanged\":0,\"indeterminate\":0}},\
                 \"movers_round1\":{r1},\"movers_final\":{fin},\"wall_ns\":1}}\n",
                10 - verified - wrong
            )
        };
        let a = history_file(&dir, "a.one");
        migrate::append_history_line(
            &a,
            &json::parse(point("a.one", 5, 100, 80, 0).as_bytes()).unwrap(),
        )
        .unwrap();
        migrate::append_history_line(
            &a,
            &json::parse(point("a.one", 7, 100, 90, 1).as_bytes()).unwrap(),
        )
        .unwrap();
        // Appending keeps the first line as it was.
        let text = fs::read_to_string(&a).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.starts_with("{\"target\":\"a.one\""));
        fs::write(history_file(&dir, "b"), point("b", 9, 0, 0, 0)).unwrap();
        let histories = read_histories(&dir).unwrap();
        assert_eq!(histories.keys().collect::<Vec<_>>(), ["a.one", "b"]);
        let table = render_table(&histories);
        assert!(table.contains("a.one") && table.contains("90.0"), "{table}");
        let svg = render_svg(&histories);
        assert_eq!(svg.matches("<polyline").count(), 2, "{svg}");
        // The run with `wrong` 1 is ringed in both panels.
        assert_eq!(svg.matches("stroke=\"#dc2626\"").count(), 2, "{svg}");
        fs::write(history_file(&dir, "c"), point("b", 9, 0, 0, 0)).unwrap();
        let err = read_histories(&dir).unwrap_err();
        assert!(err.contains("a line of target `b` in the file of `c`"), "{err}");
        assert!(read_histories(&scratch.path().join("none")).unwrap().is_empty());
    }

    #[test]
    fn wp499_target_line_counts_distinct_withheld_files_and_names() {
        let result = json::parse(
            br#"{"assumptions":{"requested":true,"enabled":true,"excluded":[
                {"path":"one.S","class":"touches_run","files":["one.S","config.h"],
                 "macros":[{"name":"OWNED","file":"config.h"}]},
                {"path":"two.S","class":"touches_run","files":["config.h"],
                 "macros":[{"name":"OWNED","file":"config.h"}]}
            ]}}"#,
        )
        .unwrap();
        let text = line(&Value::Null, Some(&result));
        assert!(text.contains("assumptions=on(withheld 2 files, 1 macros)"), "{text}");
    }

    #[test]
    fn wp481_target_line_prints_assumptions() {
        let on_point = json::parse(
            br#"{"target":"slice","commit":"c","kiln_pin":"k","status":"ok","stop_reason":"refusal_free",
                 "rounds":1,"closed_world":true,
                 "assumptions_status":"assumptions=on",
                 "totals":{"total":10,"verified":10,"verified_by_outcome":0,"unchanged":0,"indeterminate":0,
                           "verify_rejected":0,"refused":0,"frozen":0,"broken":0,"wrong":0}}"#,
        )
        .unwrap();
        let l_on = line(&on_point, None);
        assert!(l_on.contains("assumptions=on"), "{l_on}");

        let off_point = json::parse(
            br#"{"target":"slice","commit":"c","kiln_pin":"k","status":"ok","stop_reason":"refusal_free",
                 "rounds":1,"closed_world":true,
                 "assumptions_status":"assumptions=off(1 excluded, 0 unselected, 0 failed)",
                 "totals":{"total":10,"verified":1,"verified_by_outcome":0,"unchanged":0,"indeterminate":0,
                           "verify_rejected":0,"refused":9,"frozen":0,"broken":0,"wrong":0}}"#,
        )
        .unwrap();
        let l_off = line(&off_point, None);
        assert!(l_off.contains("assumptions=off(1 excluded, 0 unselected, 0 failed)"), "{l_off}");
    }

    fn support_generated() -> Vec<String> {
        let config = [
            "AsmParsers.def",
            "AsmPrinters.def",
            "Disassemblers.def",
            "TargetMCAs.def",
            "Targets.def",
            "abi-breaking.h",
            "config.h",
            "llvm-config.h",
        ];
        let targets = [
            "AArch64",
            "AMDGPU",
            "ARM",
            "BPF",
            "DirectX",
            "Hexagon",
            "LoongArch",
            "Mips",
            "NVPTX",
            "PowerPC",
            "R600",
            "RISCV",
            "S390",
            "SPIRV",
            "VE",
            "WebAssembly",
            "X86",
            "XCore",
        ];
        let ir = ["Attributes", "IntrinsicEnums", "IntrinsicImpl"].map(|f| format!("IR/{f}.inc"));
        let config = config.iter().map(|f| format!("Config/{f}"));
        let targets = targets.iter().map(|t| format!("IR/Intrinsics{t}.h"));
        let parser = ["AArch64", "RISCV"].map(|t| format!("TargetParser/{t}TargetParserDef.inc"));
        config
            .chain(ir)
            .chain(targets)
            .chain(parser)
            .map(|f| format!("build/include/llvm/{f}"))
            .collect()
    }

    /// WP-586 §1: what each target of the real registry owns under `build/`,
    /// after inheritance, and that its corpus can be built with it.
    #[test]
    fn the_registry_s_targets_own_these_generated_files() {
        let repo = crate::repo_root();
        let targets = load(&repo).unwrap();
        let corpora = rows::load(&repo).unwrap();
        let support = support_generated();
        assert_eq!(support.len(), 31);
        let none = [
            "lib-support-slice",
            "lib-ir-slice",
            "ir.dependency-stays",
            "adt",
            "ir-small",
            "leaves",
            "object",
            "debuginfo",
            "analysis",
            "passes",
            "codegen",
            "object.rename-yaml",
        ];
        let all = [
            "support",
            "support.dependents-stay",
            "support.stay-sys",
            "support.stay-vocab",
            "support.only-sys",
            "support.rename-sys",
        ];
        for t in &targets {
            let name = t.name.as_str();
            let expected: &[String] = if none.contains(&name) {
                &[]
            } else if all.contains(&name) {
                &support
            } else {
                assert_eq!(name, "tp.dependency-stays", "a target without an expected list");
                &support[29..]
            };
            assert_eq!(t.generated, expected, "{name}");
            if !expected.is_empty() {
                let stage = Stage { build: vec!["llvm-min-tblgen".to_owned()], files: None };
                assert_eq!(t.generated_stages, [stage], "{name}");
                generated::check_configure(rows::find(&corpora, &t.corpus).unwrap()).unwrap();
            }
        }
        assert_eq!(targets.len(), none.len() + all.len() + 1);
    }

    /// WP-586 §1: `generated` is inherited, replaced as a whole, and emptied by
    /// `[]`; the run's options have the effective list.
    #[test]
    fn generated_is_inherited_and_can_be_replaced_or_emptied() {
        let child = |name: &str, base: &str, more: &str| {
            format!("[{name}]\nbase = \"{base}\"\ntier = \"nightly\"\nstate = \"planned\"\n{more}")
        };
        let text = registry(
            &[
                child("root.own", "root", "generated = [\"build/a.inc\", \"build/gen\"]\n"),
                child("root.same", "root.own", ""),
                child("root.other", "root.own", "generated = [\"build/b.inc\"]\n"),
                child("root.none", "root.own", "generated = []\n"),
                child("root.none.child", "root.none", ""),
            ]
            .concat(),
        );
        assert_eq!(problems(&text), Vec::<String>::new());
        let targets = parse(&text).unwrap();
        for (name, expected) in [
            ("root", &[][..]),
            ("root.own", &["build/a.inc", "build/gen"]),
            ("root.same", &["build/a.inc", "build/gen"]),
            ("root.other", &["build/b.inc"]),
            ("root.none", &[]),
            ("root.none.child", &[]),
        ] {
            let t = target(&targets, name);
            let options = migrate_options(Path::new("/repo"), t, &RunOptions::default());
            assert_eq!(options.generated, expected, "{name}");
        }
    }

    /// WP-586 §1: `generated_stages` is inherited, replaced as a whole, and emptied
    /// by `[]`. Without `generated` an inherited one is no problem.
    #[test]
    fn generated_stages_are_inherited_and_can_be_replaced_or_emptied() {
        let child = |name: &str, base: &str, more: &str| {
            format!("[{name}]\nbase = \"{base}\"\ntier = \"nightly\"\nstate = \"planned\"\n{more}")
        };
        let two = "generated = [\"build/gen\"]\ngenerated_stages = [\n    # The first tool.\n    \
                   { build = [\"a-tool\", \"b\"], files = [\"build/gen/a\", \"build/gen/b.inc\"] },\n    \
                   { build = [\"c\"] },\n]\n";
        let text = registry(
            &[
                child("root.two", "root", two),
                child("root.same", "root.two", ""),
                child("root.other", "root.two", "generated_stages = [{ build = [\"d\"] }]\n"),
                child("root.none", "root.two", "generated_stages = []\n"),
                child("root.unowned", "root.two", "generated = []\n"),
            ]
            .concat(),
        );
        assert_eq!(problems(&text), Vec::<String>::new());
        let targets = parse(&text).unwrap();
        let strings = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
        let stage = |build: &[&str], files: Option<&[&str]>| Stage {
            build: strings(build),
            files: files.map(strings),
        };
        let two = vec![
            stage(&["a-tool", "b"], Some(&["build/gen/a", "build/gen/b.inc"])),
            stage(&["c"], None),
        ];
        for (name, expected) in [
            ("root", Vec::new()),
            ("root.two", two.clone()),
            ("root.same", two.clone()),
            ("root.other", vec![stage(&["d"], None)]),
            ("root.none", Vec::new()),
            ("root.unowned", two),
        ] {
            assert_eq!(target(&targets, name).generated_stages, expected, "{name}");
        }
    }

    /// WP-586 §1: each rule of `generated_stages`, when the registry is loaded.
    #[test]
    fn the_lint_refuses_bad_generated_stages() {
        for (stages, message) in [
            ("\"tool\"", "must be an array of"),
            ("[\"tool\"]", "must be an array of"),
            ("[{ build = \"tool\" }]", "`build` must be an array of strings"),
            ("[{ files = [\"build/g/a\"] }]", "a stage without `build`"),
            ("[{ build = [\"t\"], goals = [\"t\"] }]", "unknown key `goals`"),
            ("[{ build = [\"t\"], build = [\"u\"] }]", "key `build` appears twice"),
            ("[{ build = [] }]", "stage 1 has an empty `build`"),
            ("[{ build = [\"-j8\"] }]", "stage 1: `-j8` is no name of a make goal"),
            ("[{ build = [\"X=1\"] }]", "stage 1: `X=1` is no name of a make goal"),
            ("[{ build = [\"t\"], files = [] }]", "stage 1 has an empty `files`"),
            (
                "[{ build = [\"t\"] }, { build = [\"u\"] }]",
                "stage 1 has no `files`, which only the",
            ),
            (
                "[{ build = [\"t\"], files = [\"build/h/a\"] }]",
                "stage 1: `build/h/a` is no plain path under `generated`",
            ),
            (
                "[{ build = [\"t\"], files = [\"build/g/../g/a\"] }]",
                "is no plain path under `generated`",
            ),
            (
                "[{ build = [\"t\"], files = [\"build/g/a\"] }, \
                  { build = [\"u\"], files = [\"build/g\"] }]",
                "stage 2: `build/g` and `build/g/a`: one covers the other",
            ),
        ] {
            let text = registry(&format!(
                "[root.t]\nbase = \"root\"\ntier = \"nightly\"\nstate = \"planned\"\n\
                 generated = [\"build/g\"]\ngenerated_stages = {stages}\n"
            ));
            let found = problems(&text);
            assert!(found.iter().any(|p| p.contains(message)), "{stages}: {found:?}");
        }
    }

    /// WP-586 §1: each rule of the key, when the registry is loaded. An
    /// inherited list is checked against the child's own lists.
    #[test]
    fn the_lint_refuses_a_bad_generated_list() {
        let refused = |keys: &str, message: &str| {
            let text = registry(&format!(
                "[root.t]\nbase = \"root\"\ntier = \"nightly\"\nstate = \"planned\"\n{keys}"
            ));
            let found = problems(&text);
            assert!(found.iter().any(|p| p.contains(message)), "{keys}: {found:?}");
        };
        for bad in [
            "build/../src/a.h",
            "/build/a.inc",
            "build/./a.inc",
            ".",
            "build",
            "build/",
            "build/gen/",
            "build//a.inc",
            "src/a.h",
            "builds/a.inc",
            "",
        ] {
            refused(&format!("generated = [\"{bad}\"]\n"), "is not a plain path under `build/`");
        }
        refused("generated = \"build/a\"\n", "`generated` must be an array of strings");
        for twice in
            ["\"build/g\", \"build/g\"", "\"build/g/a\", \"build/g\"", "\"build/g\", \"build/g/a\""]
        {
            refused(&format!("generated = [{twice}]\n"), "one covers the other");
        }
        for (key, list) in [
            ("readonly", "build/include"),
            ("readonly", "build/include/"),
            ("readonly", "build/include/g.inc"),
            ("unobserved", "build/include/g.inc"),
            ("rebuilt", "build/include/g.inc"),
        ] {
            refused(
                &format!("generated = [\"build/include/g.inc\"]\n{key} = [\"{list}\"]\n"),
                &format!("`generated` lists `build/include/g.inc`, and `{key}` lists `{list}`"),
            );
        }
        refused(
            "generated = [\"build/gen\"]\nreadonly = [\"build/gen/a.inc\"]\n",
            "`generated` lists `build/gen`, and `readonly` lists `build/gen/a.inc`",
        );
        refused(
            "generated = [\"build/g\"]\nowned = [\"build/lib\"]\n",
            "a target owns files under `build/` by `generated`",
        );
        refused(
            "generated = [\"build/g\"]\nreadonly = [\"src/../build\"]\n",
            "`readonly`: `src/../build` is not a plain path",
        );

        let base = "[root.b]\nbase = \"root\"\ntier = \"nightly\"\nstate = \"planned\"\n\
                    generated = [\"build/include/g.inc\"]\nrebuilt = [\"build\"]\n\
                    readonly = [\"build/include/g.inc.d\", \"build/lib\"]\n";
        assert_eq!(problems(&registry(base)), Vec::<String>::new());
        let child = "[root.b.c]\nbase = \"root.b\"\ntier = \"nightly\"\nstate = \"planned\"\n\
                     readonly = [\"build\"]\n";
        let found = problems(&registry(&format!("{base}{child}")));
        assert!(
            found.iter().any(|p| p.contains("`root.b.c`") && p.contains("and `readonly` lists")),
            "{found:?}"
        );
    }

    /// The units that stay and the readers that they stay for. A reader that
    /// two searches reject counts once, as does a unit that is named twice.
    #[test]
    fn wp636_the_line_counts_what_stays_after_a_rejection() {
        let point = |searches: &str| {
            let of = format!(r#"{{"site_ladders":true,"judge_rounds":4{searches}}}"#);
            line(&json::parse(of.as_bytes()).unwrap(), None)
        };
        let of = |searches: &str| {
            let line = point(&format!(r#","judged_control":[{searches}]"#));
            let field = line.split(' ').find(|f| f.starts_with("stay_after_reject="));
            field.unwrap_or_else(|| panic!("{line}")).to_owned()
        };
        let stay = |units: &str, readers: &str| {
            let each = |names: &str, key| {
                let named = names.split(' ').map(|n| format!(r#"{{"{key}":"{n}"}}"#));
                named.collect::<Vec<_>>().join(",")
            };
            let [units, readers] = [each(units, "key"), each(readers, "observer")];
            format!(r#"{{"units":[{units}],"unpublished":{{"readers":[{readers}]}}}}"#)
        };
        let [first, second] = [stay("a", "m n"), stay("b c", "m")];
        let search = |stays: &str| format!(r#"{{"stop":"published","stays":[{stays}]}}"#);
        assert_eq!(of(&search(&first)), "stay_after_reject=1/2");
        assert_eq!(of(&search(&format!("{first},{second}"))), "stay_after_reject=3/2");
        let two = format!("{},{}", search(&first), search(&stay("a d", "n o")));
        assert_eq!(of(&two), "stay_after_reject=2/3");
        assert_eq!(of(&search("")), "stay_after_reject=0/0");
        // A run without a rejection has no `stays`.
        assert_eq!(of(r#"{"stop":"published"}"#), "stay_after_reject=0/0");
        // A run without the judged control, and every line from before.
        let old = point("");
        assert!(old.contains("judge_rounds=4") && !old.contains("stay_after_reject"), "{old}");
    }

    /// WP-819 (`spec/harness.md`, "Stays after a rejection"). A unit that is
    /// held before the first judgment stays for no rejection, alone or beside
    /// one that does.
    #[test]
    fn wp819_a_unit_held_before_the_first_judgment_is_no_stay_after_a_rejection() {
        let held = r#"{"units":[{"key":"a","name":"llvm::use(const llvm::Dep &)","reason":"reach","from":["llvm::Dep"]}],"files":[],"reach_folds":2}"#;
        let judged = r#"{"units":[{"key":"b"}],"files":[],"unpublished":{"readers":[{"observer":"m"}]},"reach_folds":1}"#;
        let count = |stays: &str| {
            let control = format!(r#"{{"stop":"published","judgments":1,"stays":[{stays}]}}"#);
            migrate::stay_after_reject(&[json::parse(control.as_bytes()).unwrap()])
        };
        assert_eq!(count(held), "0/0");
        assert_eq!(count(&format!("{held},{judged}")), "1/1");
        // What was given back is not kept, and its reader was still answered (WP-886).
        let back = r#"{"units":[],"files":[],"given_back":[{"key":"b"}],"kept_stays":1,"unpublished":{"readers":[{"observer":"n"}]}}"#;
        assert_eq!(count(&format!("{held},{judged},{back}")), "0/2");
        let other = judged.replace("\"b\"", "\"c\"");
        assert_eq!(count(&format!("{other},{judged},{back},{judged}")), "2/2");
    }
}
