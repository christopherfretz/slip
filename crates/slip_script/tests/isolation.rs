//! Isolation and determinism of runs (`spec/api.md` §2.4 rule 3, §2.7;
//! `docs/wp/WP-091.md`, "Tests"), over the transforms of the script tests
//! under `tests/api/`.
//!
//! Every script test whose expectation is a completed run (not an
//! `xfail`) takes part. The directories that share a command line (the
//! groups of `spec/landed/api/WP-090.md`: one compile) run in one session,
//! [`N`] times each in two orders, the second interleaved with a run that
//! fails (the step budget of one step, §2.5): every completed run of a
//! directory renders the same output, its counters `api.steps`,
//! `api.host_calls` and `api.peak_bytes` included, and every failed run
//! renders the same failure. So no run sees what an earlier one did
//! (whether a template was instantiated, a host value it made, a failure),
//! through its output or its step count.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use slip_script::driver::Budgets;
use slip_script::script_test::{self, Ran, Script};

/// How many times each directory runs in each of the two orders.
const N: usize = 3;

/// The evaluator's counters (§7.6 rule 6), rendered for every run.
const COUNTERS: [&str; 3] = ["api.steps", "api.host_calls", "api.peak_bytes"];

/// The marker of a completed run's rendering (`spec/landed/api/WP-090.md`).
const COMPLETED: &[u8] = b"transform <id>\n";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The scripts of the suite that complete, grouped by command line.
fn groups(root: &Path) -> Vec<Vec<Script>> {
    let mut keyed = Vec::new();
    for (i, dir) in script_test::discover(root).unwrap().into_iter().enumerate() {
        let script = script_test::load_script(&dir).unwrap();
        let expect = std::fs::read(dir.join(script_test::EXPECT)).unwrap();
        if script.xfail.is_some() || !expect.starts_with(COMPLETED) {
            continue;
        }
        let key = script_test::group_key(&script).unwrap();
        keyed.push((i, key, script));
    }
    script_test::groups(keyed)
        .into_iter()
        .map(|g| g.into_iter().map(|(_, s)| s).collect())
        .collect()
}

/// `script` with the evaluator's counters rendered as well as its own.
fn counted(script: &Script) -> Script {
    let mut s = script.clone();
    for c in COUNTERS {
        if !s.counters.iter().any(|x| x == c) {
            s.counters.push(c.to_owned());
        }
    }
    s
}

/// What one group's session gave that it should not have: an empty list
/// when every run of a directory rendered alike.
fn check_group(group: &[Script], resource: &Path, root: &Path) -> Vec<String> {
    let scripts: Vec<Script> = group.iter().map(counted).collect();
    let mut failing = scripts[0].clone();
    failing.budgets = Budgets { steps: 1, ..failing.budgets };
    // `None` is the failing run.
    let mut order: Vec<Option<usize>> = Vec::new();
    for _ in 0..N {
        order.extend((0..scripts.len()).map(Some));
    }
    for _ in 0..N {
        for i in (0..scripts.len()).rev() {
            order.push(None);
            order.push(Some(i));
        }
    }
    order.push(None);
    let refs: Vec<&Script> = order.iter().map(|o| o.map_or(&failing, |i| &scripts[i])).collect();
    let ran = script_test::run_group(&refs, resource);
    let mut problems = Vec::new();
    let mut first: BTreeMap<Option<usize>, String> = BTreeMap::new();
    for (k, (o, r)) in order.iter().zip(ran).enumerate() {
        let name = o.map_or_else(
            || format!("{} (failing)", script_test::case_name(root, &failing.dir)),
            |i| script_test::case_name(root, &scripts[i].dir),
        );
        let text = match r {
            Ran::Rendered(t) => t,
            other => {
                problems.push(format!("{name}, run {k}: no rendering: {other:?}"));
                continue;
            }
        };
        let completed = text.as_bytes().starts_with(COMPLETED);
        if completed != o.is_some() {
            problems.push(format!("{name}, run {k}: unexpected outcome:\n{text}"));
            continue;
        }
        match first.get(o) {
            None => {
                first.insert(*o, text);
            }
            Some(f) if *f != text => problems.push(format!(
                "{name}, run {k} differs from its first run:\n--- first\n{f}--- run {k}\n{text}"
            )),
            Some(_) => {}
        }
    }
    problems
}

/// Number of shards into which the isolation/determinism groups are split
/// (`docs/wp/WP-206.md` item 2).
const ISOLATION_SHARDS: usize = 16;

/// 64-bit FNV-1a hash: stable across processes and Rust versions.
fn stable_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Stable identifier of a group: the relative case name of its first script.
fn group_label(root: &Path, group: &[Script]) -> String {
    script_test::case_name(root, &group[0].dir)
}

fn isolation_shard_of(label: &str) -> usize {
    (stable_hash(label.as_bytes()) as usize) % ISOLATION_SHARDS
}

fn isolation_shard_groups(root: &Path, shard: usize) -> Vec<Vec<Script>> {
    groups(root)
        .into_iter()
        .filter(|g| isolation_shard_of(&group_label(root, g)) == shard)
        .collect()
}

/// §2.4 rule 3, §2.7: every group in `shard`, run `N` times in two orders
/// in its group's session, with failing runs in between: equal outputs and
/// equal step counts. Libtest's threads run the 16 shards in parallel.
fn run_isolation_shard(shard: usize) {
    let root = crate_dir().join("tests/api");
    let resource = std::fs::canonicalize(crate_dir().join("../../resource")).unwrap();
    let shard_groups = isolation_shard_groups(&root, shard);
    let mut problems = Vec::new();
    for group in &shard_groups {
        problems.extend(check_group(group, &resource, &root));
    }
    assert!(
        problems.is_empty(),
        "shard {shard:02}: {} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

macro_rules! isolation_shards {
    ($($name:ident => $idx:expr),+ $(,)?) => {
        const ACTIVE_ISOLATION_SHARDS: &[usize] = &[$($idx),+];
        $(
            #[test]
            fn $name() {
                run_isolation_shard($idx);
            }
        )+
    };
}

isolation_shards! {
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_00 => 0,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_01 => 1,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_02 => 2,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_03 => 3,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_04 => 4,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_05 => 5,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_06 => 6,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_07 => 7,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_08 => 8,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_09 => 9,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_10 => 10,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_11 => 11,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_12 => 12,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_13 => 13,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_14 => 14,
    s2_4_rule3_s2_7_runs_are_isolated_and_deterministic_shard_15 => 15,
}

/// WP-206 item 2: the union of all isolation shards covers every group of
/// `groups(root)` exactly once.
#[test]
fn s2_4_rule3_s2_7_isolation_shards_cover_all_groups() {
    let root = crate_dir().join("tests/api");
    let all = groups(&root);
    assert!(all.len() > 1, "the suite has groups");
    let mut seen: HashSet<String> = HashSet::new();
    let mut total = 0usize;
    for &shard in ACTIVE_ISOLATION_SHARDS {
        let part = isolation_shard_groups(&root, shard);
        total += part.len();
        for g in part {
            let label = group_label(&root, &g);
            assert!(seen.insert(label.clone()), "group `{label}` landed in more than one shard");
        }
    }
    assert_eq!(total, all.len(), "sum of shard counts must equal unsharded groups");
    let expected: HashSet<String> = all.iter().map(|g| group_label(&root, g)).collect();
    assert_eq!(seen, expected, "union of shards must equal unsharded groups");
}
