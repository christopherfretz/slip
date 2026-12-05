//! `cargo xtask ci --shard K/N` (`spec/harness.md` §2.1): which of a test
//! step's binaries, and which tests of a split binary, slice `K` of `N`
//! runs.
//!
//! A slice is a selection, never a filter: every binary of the step (and
//! every test of a split binary, as its `--list` names it) is an item, and
//! [`partition`] puts each item in exactly one of the `N` slices. A split
//! binary's tests in one slice run as one process, its record's argv with
//! `--exact` and their names appended; no `--skip` and no substring filter
//! is ever passed. Selection is among the records the gate holds
//! (`docs/design/notes/258r2-test-step-accounting.md` §6): `--shard`
//! never reaches a cargo command line.
//!
//! The slices are weighted by the checked-in cost table [`COST_TABLE`]
//! (expected seconds on the CI runner). The partition is a pure function
//! of the item list and the table, so every slice of one run computes the
//! same partition on any host; the local `slip-ci-times.json` never
//! enters it.

use crate::test_runner::{self, BinarySpec};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;

/// The cost table, relative to the repository root.
pub const COST_TABLE: &str = "bench/ci-shards.toml";

/// Slice `k` (1-based) of `n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shard {
    pub k: usize,
    pub n: usize,
}

impl Shard {
    /// Parses `K/N` with `1 <= K <= N`.
    pub fn parse(s: &str) -> Result<Self, String> {
        let bad = || format!("`--shard` takes K/N with 1 <= K <= N, not `{s}`");
        let (k, n) = s.split_once('/').ok_or_else(bad)?;
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        if !digits(k) || !digits(n) {
            return Err(bad());
        }
        let (k, n): (usize, usize) = (k.parse().map_err(|_| bad())?, n.parse().map_err(|_| bad())?);
        if k == 0 || k > n {
            return Err(bad());
        }
        Ok(Self { k, n })
    }
}

impl std::fmt::Display for Shard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.k, self.n)
    }
}

/// [`COST_TABLE`], parsed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CostTable {
    /// Seconds of a binary the table does not name (a binary added later).
    pub default: f64,
    /// How many seconds of work a slice does per second of wall time when
    /// it runs binaries side by side (`concurrency = <n>`, at least 1;
    /// default 1, a plain sum). [`partition`] uses it.
    pub concurrency: f64,
    /// `step -> seconds` of the step's work outside its test binaries (the
    /// `kiln` step's clippy), which slice 1 runs. The doc tests run in every
    /// slice's B, so they are not here.
    pub fixed: BTreeMap<String, f64>,
    /// `binary key -> seconds` (the key is `<package>::<kind>::<target>`,
    /// the test runner's `timing_key`).
    pub binaries: BTreeMap<String, f64>,
    /// The binaries partitioned test by test.
    pub split: BTreeSet<String>,
    /// `<binary key>::<test name> -> seconds`, for tests of split binaries
    /// heavy enough to place by name. The other tests of a split binary
    /// share what is left of its seconds equally.
    pub tests: BTreeMap<String, f64>,
}

impl CostTable {
    /// Reads [`COST_TABLE`] under `root`.
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join(COST_TABLE);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("cannot read {COST_TABLE}: {e}"))?;
        Self::parse(&text).map_err(|e| format!("{COST_TABLE}: {e}"))
    }

    /// Parses the table: `default = <seconds>` (and optionally
    /// `concurrency = <n>`, at least 1) at top level, then the
    /// sections `[fixed]`, `[binaries]` and `[tests]` of `"<key>" =
    /// <seconds>` (a bare key in `[fixed]`), and `[split]` of `"<key>" =
    /// true`. Comments start with `#`. Anything else is an error.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut t = CostTable { default: -1.0, concurrency: -1.0, ..Self::default() };
        let mut section = "";
        for (i, raw) in text.lines().enumerate() {
            let line = raw.split_once('#').map_or(raw, |(code, _)| code).trim();
            let at = |m: &str| format!("line {}: {m}", i + 1);
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                if !matches!(name, "fixed" | "binaries" | "split" | "tests") {
                    return Err(at(&format!("unknown section `[{name}]`")));
                }
                section = match name {
                    "fixed" => "fixed",
                    "binaries" => "binaries",
                    "split" => "split",
                    _ => "tests",
                };
                continue;
            }
            let (key, value) = line.split_once('=').ok_or_else(|| at("expected `key = value`"))?;
            let (key, value) = (key.trim(), value.trim());
            let key = match key.strip_prefix('"').and_then(|k| k.strip_suffix('"')) {
                Some(k) if !k.is_empty() && !k.contains(['"', '\\']) => k.to_owned(),
                _ if section == "fixed" || section.is_empty() => key.to_owned(),
                _ => return Err(at(&format!("expected a quoted key, not `{key}`"))),
            };
            let seconds = || -> Result<f64, String> {
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|s| s.is_finite() && *s >= 0.0)
                    .ok_or_else(|| at(&format!("expected seconds, not `{value}`")))
            };
            let fresh = match section {
                "" if key == "default" => {
                    let first = t.default < 0.0;
                    t.default = seconds()?;
                    first
                }
                "" if key == "concurrency" => {
                    let first = t.concurrency < 0.0;
                    t.concurrency = seconds()?;
                    if t.concurrency < 1.0 {
                        return Err(at("`concurrency` is at least 1"));
                    }
                    first
                }
                "" => return Err(at(&format!("unknown key `{key}` before any section"))),
                "fixed" => t.fixed.insert(key, seconds()?).is_none(),
                "binaries" => t.binaries.insert(key, seconds()?).is_none(),
                "tests" => t.tests.insert(key, seconds()?).is_none(),
                _ => {
                    if value != "true" {
                        return Err(at(&format!("a [split] entry is `true`, not `{value}`")));
                    }
                    t.split.insert(key)
                }
            };
            if !fresh {
                return Err(at("duplicate key"));
            }
        }
        if t.default < 0.0 {
            return Err("no `default = <seconds>`".into());
        }
        if t.concurrency < 0.0 {
            t.concurrency = 1.0;
        }
        Ok(t)
    }

    /// The expected seconds of a binary.
    pub fn binary(&self, key: &str) -> f64 {
        self.binaries.get(key).copied().unwrap_or(self.default)
    }
}

/// One unit a slice runs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    /// A whole binary, by key.
    Binary(String),
    /// One test of a split binary: the binary's key and the test's name.
    Test(String, String),
}

impl Item {
    /// The binary's key.
    pub fn binary(&self) -> &str {
        match self {
            Item::Binary(b) | Item::Test(b, _) => b,
        }
    }

    /// The item's name in an accounting file: the key, or
    /// `<key>::<test>`.
    pub fn name(&self) -> String {
        match self {
            Item::Binary(b) => b.clone(),
            Item::Test(b, t) => format!("{b}::{t}"),
        }
    }
}

/// The items of a step: every binary of `binaries` whole, except a split
/// one with a non-empty `tests_of` list, whose tests are items instead. A
/// split binary that lists no test stays whole, so it is never in no slice.
pub fn items(
    binaries: &[String],
    table: &CostTable,
    tests_of: &BTreeMap<String, Vec<String>>,
) -> Vec<Item> {
    let mut items = Vec::new();
    for b in binaries {
        match tests_of.get(b).filter(|t| table.split.contains(b) && !t.is_empty()) {
            Some(tests) => items.extend(tests.iter().map(|t| Item::Test(b.clone(), t.clone()))),
            None => items.push(Item::Binary(b.clone())),
        }
    }
    items.sort();
    items.dedup();
    items
}

/// The expected seconds of each item: a binary's from the table; a test's
/// from `[tests]` when named, else an equal share of what its binary's
/// seconds leave after the named tests (at least 0.1 s).
fn weights(items: &[Item], table: &CostTable) -> Vec<f64> {
    let mut named: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
    for item in items {
        if let Item::Test(b, t) = item {
            let e = named.entry(b.as_str()).or_insert((0.0, 0));
            match table.tests.get(&format!("{b}::{t}")) {
                Some(s) => e.0 += s,
                None => e.1 += 1,
            }
        }
    }
    items
        .iter()
        .map(|item| match item {
            Item::Binary(b) => table.binary(b),
            Item::Test(b, t) => {
                table.tests.get(&format!("{b}::{t}")).copied().unwrap_or_else(|| {
                    let (sum, rest) = named[b.as_str()];
                    ((table.binary(b) - sum)
                        / f64::from(u32::try_from(rest.max(1)).unwrap_or(u32::MAX)))
                    .max(0.1)
                })
            }
        })
        .collect()
}

/// Splits `items` into `n` slices: slice 1 starts with the step's
/// `[fixed]` seconds, then each item, heaviest first (ties by item order),
/// goes to the slice whose expected wall time with it is least (ties to the
/// least load, then the lowest slice). A slice's expected wall time is its
/// heaviest item or its load divided by the table's `concurrency`,
/// whichever is longer, so one long item's slice also takes the short ones
/// that run beside it; with `concurrency = 1` this is the least load. Every
/// item lands in exactly one slice; each slice is sorted.
pub fn partition(items: &[Item], table: &CostTable, step: &str, n: usize) -> Vec<Vec<Item>> {
    let n = n.max(1);
    let w = weights(items, table);
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| w[b].total_cmp(&w[a]).then_with(|| items[a].cmp(&items[b])));
    let mut load = vec![0.0f64; n];
    let mut top = vec![0.0f64; n];
    load[0] = table.fixed.get(step).copied().unwrap_or(0.0);
    let wall = |s: usize, load: &[f64], top: &[f64], w: f64| {
        top[s].max(w).max((load[s] + w) / table.concurrency)
    };
    let mut slices: Vec<Vec<Item>> = vec![Vec::new(); n];
    for i in order {
        let mut best = 0;
        for s in 1..n {
            let (a, b) = (wall(s, &load, &top, w[i]), wall(best, &load, &top, w[i]));
            if a.total_cmp(&b).then(load[s].total_cmp(&load[best])).is_lt() {
                best = s;
            }
        }
        load[best] += w[i];
        top[best] = top[best].max(w[i]);
        slices[best].push(items[i].clone());
    }
    for s in &mut slices {
        s.sort();
    }
    slices
}

/// Parses libtest's `--list` output: one `<name>: test` (or `: benchmark`)
/// line per test, then `<n> tests, <m> benchmarks`. The count must match
/// and the list must be libtest's, or this fails closed.
pub fn parse_libtest_list(text: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let (mut tests, mut benches) = (0, 0);
    let mut summary = None;
    for line in text.lines() {
        let (name, bench) = match (line.strip_suffix(": test"), line.strip_suffix(": benchmark")) {
            (Some(name), _) => (Some(name), false),
            (None, name) => (name, true),
        };
        if let Some(name) = name {
            if summary.is_some() {
                return Err(format!("a test after the summary line: `{line}`"));
            }
            if name.is_empty() || name.starts_with('-') || name.chars().any(char::is_whitespace) {
                return Err(format!("not a test name: `{line}`"));
            }
            names.push(name.to_owned());
            if bench {
                benches += 1;
            } else {
                tests += 1;
            }
        } else if let Some((t, b)) = line.split_once(", ")
            && let (Some(t), Some(b)) = (
                t.strip_suffix(" tests").or_else(|| t.strip_suffix(" test")),
                b.strip_suffix(" benchmarks").or_else(|| b.strip_suffix(" benchmark")),
            )
            && let (Ok(t), Ok(b)) = (t.parse::<usize>(), b.parse::<usize>())
        {
            if summary.replace((t, b)).is_some() {
                return Err("two summary lines".into());
            }
        } else if !line.trim().is_empty() {
            return Err(format!("not a libtest list line: `{line}`"));
        }
    }
    match summary {
        None => Err("no `<n> tests, <m> benchmarks` summary line".into()),
        Some(count) if count != (tests, benches) => Err(format!(
            "the summary counts {} tests and {} benchmarks, the list names {tests} and {benches}",
            count.0, count.1
        )),
        Some(_) => {
            let unique: BTreeSet<&String> = names.iter().collect();
            if unique.len() != names.len() {
                return Err("a test name listed twice".into());
            }
            Ok(names)
        }
    }
}

/// Runs the record's argv with `--list` appended, in the record's cwd
/// and environment and nothing else, stdin `/dev/null`, and parses it.
fn list_tests(spec: &BinarySpec) -> Result<Vec<String>, String> {
    let mut cmd = test_runner::command_with_env(&spec.executable, &spec.env);
    cmd.args(&spec.args).arg("--list");
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    cmd.stdin(Stdio::null());
    let out = cmd.output().map_err(|e| format!("cannot run `{} --list`: {e}", spec.name))?;
    if !out.status.success() {
        return Err(format!("`{} --list` failed ({})", spec.name, out.status));
    }
    let text = String::from_utf8(out.stdout)
        .map_err(|_| format!("`{} --list` wrote non-UTF-8 output", spec.name))?;
    parse_libtest_list(&text).map_err(|e| format!("`{} --list`: {e}", spec.name))
}

/// What slice `shard` of a step runs.
#[derive(Debug)]
pub struct Selection {
    /// The binaries to run: whole ones unchanged, a split binary's part
    /// with `--exact <names>` after its arguments.
    pub specs: Vec<BinarySpec>,
    /// Lines for the step's log: which items the slice holds.
    pub notes: Vec<String>,
    /// Every item of the step, sorted.
    pub items: Vec<Item>,
    /// The partition: slice `k` is `slices[k - 1]`.
    pub slices: Vec<Vec<Item>>,
}

/// Selects slice `shard` of `specs` (the specs of the step's records,
/// after the `NOT_IN_GATE` drop), listing each split binary's tests
/// through `list` (in tests a fake).
pub fn select_with(
    specs: Vec<BinarySpec>,
    shard: Shard,
    step: &str,
    table: &CostTable,
    list: &dyn Fn(&BinarySpec) -> Result<Vec<String>, String>,
) -> Result<Selection, String> {
    let keys: Vec<String> = specs.iter().map(|s| s.timing_key.clone()).collect();
    let mut tests_of = BTreeMap::new();
    for spec in &specs {
        if table.split.contains(&spec.timing_key) {
            tests_of.insert(spec.timing_key.clone(), list(spec)?);
        }
    }
    let all = items(&keys, table, &tests_of);
    let slices = partition(&all, table, step, shard.n);
    let slice = slices[shard.k - 1].clone();
    // Expected seconds per binary of the slice (a part: its tests'), so the
    // slice starts its heaviest first, as the step does from recorded times.
    let mut cost: BTreeMap<&str, f64> = BTreeMap::new();
    let weight: BTreeMap<&Item, f64> = all.iter().zip(weights(&all, table)).collect();
    for i in &slice {
        let b = match i {
            Item::Binary(b) | Item::Test(b, _) => b.as_str(),
        };
        *cost.entry(b).or_default() += weight[i];
    }
    let whole: BTreeSet<&str> = slice
        .iter()
        .filter_map(|i| match i {
            Item::Binary(b) => Some(b.as_str()),
            Item::Test(..) => None,
        })
        .collect();
    let mut parts: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for i in &slice {
        if let Item::Test(b, t) = i {
            parts.entry(b.as_str()).or_default().push(t.as_str());
        }
    }
    let mut notes = vec![format!(
        "{step}: shard {shard}: {} of {} binaries whole, parts of {} split ({COST_TABLE})",
        whole.len(),
        keys.len(),
        parts.len()
    )];
    let mut selected = Vec::new();
    for mut spec in specs {
        let c = cost.get(spec.timing_key.as_str()).copied().unwrap_or(0.0);
        if whole.contains(spec.timing_key.as_str()) {
            selected.push((c, spec));
        } else if let Some(names) = parts.get(spec.timing_key.as_str()) {
            let total = tests_of.get(&spec.timing_key).map_or(0, Vec::len);
            notes.push(format!(
                "{step}: shard {shard}: {} runs {} of its {total} tests (--exact)",
                spec.timing_key,
                names.len()
            ));
            // Appended: the record's argv begins with the runner's words.
            spec.args.push("--exact".into());
            spec.args.extend(names.iter().map(OsString::from));
            spec.expected_tests = Some(names.len());
            spec.display_path = format!("{} [shard {shard}]", spec.display_path);
            spec.timing_key = format!("{}#{shard}", spec.timing_key);
            selected.push((c, spec));
        }
    }
    selected.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.timing_key.cmp(&b.1.timing_key)));
    Ok(Selection {
        specs: selected.into_iter().map(|(_, s)| s).collect(),
        notes,
        items: all,
        slices,
    })
}

/// [`select_with`], listing a split binary by running its record with
/// `--list`.
pub fn select(
    specs: Vec<BinarySpec>,
    shard: Shard,
    step: &str,
    table: &CostTable,
) -> Result<Selection, String> {
    select_with(specs, shard, step, table, &list_tests)
}
