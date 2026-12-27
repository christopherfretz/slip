//! The gate on GitHub Actions (`spec/harness.md` §2.1, `docs/wp/WP-275.md`):
//! the slices of `cargo xtask ci --shard K/N` (`xtask::ci_shard`) and the
//! shape of `.github/workflows/ci.yml`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::ci::{self, STEPS};
use xtask::ci_shard::{self, CostTable, Item, Shard};
use xtask::test_runner::BinarySpec;

mod common;

use common::Fixture;

fn repo() -> PathBuf {
    xtask::repo_root()
}

fn table(text: &str) -> CostTable {
    CostTable::parse(text).unwrap()
}

/// Asserts that `slices` hold every item of `items` exactly once.
fn assert_exact_cover(items: &[Item], slices: &[Vec<Item>], what: &str) {
    let mut seen: BTreeMap<&Item, usize> = BTreeMap::new();
    for (k, s) in slices.iter().enumerate() {
        for i in s {
            if let Some(first) = seen.insert(i, k) {
                panic!("{what}: {i:?} is in slices {} and {}", first + 1, k + 1);
            }
        }
    }
    for i in items {
        assert!(seen.contains_key(i), "{what}: {i:?} is in no slice");
    }
    assert_eq!(seen.len(), items.len(), "{what}: a slice holds an item of no binary");
}

// --- `--shard K/N` -------------------------------------------------------

#[test]
fn shard_parses_k_of_n() {
    assert_eq!(Shard::parse("1/1"), Ok(Shard { k: 1, n: 1 }));
    assert_eq!(Shard::parse("3/6"), Ok(Shard { k: 3, n: 6 }));
    for bad in ["0/3", "4/3", "3", "/3", "1/", "a/3", "1/3/4", "-1/3", "+1/3", " 1/3", "1/0"] {
        assert!(Shard::parse(bad).is_err(), "`{bad}` parsed");
    }
    let opts = ci::parse_args(&["--step".into(), "kiln".into(), "--shard".into(), "2/4".into()]);
    assert_eq!(opts.unwrap().shard, Some(Shard { k: 2, n: 4 }));
    // 1/1 is the whole step: the same run as without `--shard`.
    let whole = ci::parse_args(&["--shard".into(), "1/1".into()]).unwrap();
    assert_eq!(whole, ci::parse_args(&[]).unwrap());
    for bad in [
        &["--shard"][..],
        &["--shard", "2/1"],
        &["--shard", "1/2", "--shard", "1/2"],
        &["--step", "lint", "--shard", "1/2"],
    ] {
        let a: Vec<String> = bad.iter().map(|s| (*s).to_owned()).collect();
        assert!(ci::parse_args(&a).is_err(), "{bad:?} parsed");
    }
}

/// Every `[split]` name being a real binary of one of the steps is
/// checked by `check`, on the slices' accounting files
/// (`.github/scripts/check-step-lists.py` condition 5): listing the `kiln`
/// step's binaries here built the Kiln crates' tests in the `test` job
/// (WP-258 fix round 4, cost ruling (a)).
#[test]
fn the_checked_in_cost_table_parses_and_names_real_binaries() {
    let t = CostTable::load(&repo()).unwrap();
    assert!(t.default > 0.0);
    for k in t.tests.keys() {
        assert!(t.split.iter().any(|b| k.starts_with(&format!("{b}::"))), "[tests] `{k}`");
    }
}

#[test]
fn cost_table_parse_errors() {
    let ok = "default = 1\n[fixed]\nkiln = 2 # c\n[binaries]\n\"a::test::b\" = 3.5\n\
              [split]\n\"a::test::b\" = true\n[tests]\n\"a::test::b::t\" = 1\n";
    let t = table(ok);
    assert_eq!(
        (t.default, t.fixed["kiln"], t.binary("a::test::b"), t.binary("x")),
        (1.0, 2.0, 3.5, 1.0)
    );
    for bad in [
        "",
        "[binaries]\n\"a\" = 1\n",
        "default = 1\ndefault = 2\n",
        "default = 1\n[nope]\n",
        "default = 1\n[binaries]\na = 1\n",
        "default = 1\n[binaries]\n\"a\" = -1\n",
        "default = 1\n[binaries]\n\"a\" = 1\n\"a\" = 2\n",
        "default = 1\n[split]\n\"a\" = 3\n",
        "default = 1\nother = 2\n",
        "default = 1\n[binaries]\n\"a\"\n",
        "default = 1\nconcurrency = 0.5\n",
        "default = 1\nconcurrency = 2\nconcurrency = 3\n",
    ] {
        assert!(CostTable::parse(bad).is_err(), "parsed: {bad:?}");
    }
}

fn bins(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("pkg{}::test::t{i:02}", i % 3)).collect()
}

#[test]
fn every_item_lands_in_exactly_one_slice() {
    let t = table(
        "default = 5\n[fixed]\nkiln = 40\n[split]\n\"pkg0::test::t00\" = true\n\
         [tests]\n\"pkg0::test::t00::heavy\" = 100\n[binaries]\n\"pkg0::test::t00\" = 130\n\
         \"pkg1::test::t01\" = 60\n\"pkg2::test::t02\" = 1\n",
    );
    let tests: BTreeMap<String, Vec<String>> = [(
        "pkg0::test::t00".to_owned(),
        ["heavy", "a", "b", "c", "m::d"].iter().map(|s| (*s).to_owned()).collect(),
    )]
    .into();
    let binaries = bins(23);
    let items = ci_shard::items(&binaries, &t, &tests);
    assert_eq!(items.len(), 22 + 5);
    for n in 1..=9 {
        let slices = ci_shard::partition(&items, &t, "kiln", n);
        assert_eq!(slices.len(), n);
        assert_exact_cover(&items, &slices, &format!("n={n}"));
        // The same inputs give the same partition.
        assert_eq!(slices, ci_shard::partition(&items, &t, "kiln", n));
    }
    // A binary added after the table was written gets the default weight
    // and still exactly one slice; so does a test added to a split binary.
    let mut later = binaries.clone();
    later.push("pkg9::test::new_binary".to_owned());
    let mut tests2 = tests.clone();
    tests2.get_mut("pkg0::test::t00").unwrap().push("new_test".to_owned());
    let items2 = ci_shard::items(&later, &t, &tests2);
    assert!(items2.contains(&Item::Binary("pkg9::test::new_binary".into())));
    assert!(items2.contains(&Item::Test("pkg0::test::t00".into(), "new_test".into())));
    for n in 1..=9 {
        assert_exact_cover(&items2, &ci_shard::partition(&items2, &t, "kiln", n), "later");
    }
    // A split binary that lists no test is one item, whole.
    let none: BTreeMap<String, Vec<String>> = [("pkg0::test::t00".to_owned(), vec![])].into();
    assert!(
        ci_shard::items(&binaries, &t, &none).contains(&Item::Binary("pkg0::test::t00".into()))
    );
}

#[test]
fn partition_balances_by_the_table() {
    let t = table(
        "default = 1\n[fixed]\nkiln = 50\n[binaries]\n\"a::test::x\" = 100\n\"a::test::y\" = 60\n\
         \"a::test::z\" = 40\n",
    );
    let items: Vec<Item> = ["a::test::x", "a::test::y", "a::test::z"]
        .iter()
        .map(|b| Item::Binary((*b).into()))
        .collect();
    let s = ci_shard::partition(&items, &t, "kiln", 2);
    // Slice 1 starts at 50 (the fixed work): x goes to slice 2, y to 1, z to 2.
    assert_eq!(s[0], vec![Item::Binary("a::test::y".into())]);
    assert_eq!(s[1], vec![Item::Binary("a::test::x".into()), Item::Binary("a::test::z".into())]);
    assert!((t.concurrency - 1.0).abs() < f64::EPSILON, "the default is a plain sum");

    // A slice running 3 binaries side by side does 3 s of work per second:
    // the shorts fill the other slice until its wall (load / 3) reaches the
    // long binary's 90 s, and the rest run beside the long one at no cost
    // (walls 90 and 86.7). A plain sum evens the loads instead (200 and
    // 190), leaving the other slice's wall at 63 s.
    let mut bins = vec![("a::test::long".to_owned(), 90.0)];
    bins.extend((0..30).map(|i| (format!("a::test::s{i:02}"), 10.0)));
    let mut body = String::new();
    for (b, s) in &bins {
        use std::fmt::Write as _;
        writeln!(body, "\"{b}\" = {s}").unwrap();
    }
    let items: Vec<Item> = bins.iter().map(|(b, _)| Item::Binary(b.clone())).collect();
    let long = Item::Binary("a::test::long".into());
    let of = |c: &str| {
        let t = table(&format!("default = 1\n{c}[binaries]\n{body}"));
        let s = ci_shard::partition(&items, &t, "kiln", 2);
        let k = usize::from(!s[0].contains(&long));
        (s[k].len() - 1, s[1 - k].len())
    };
    assert_eq!(of(""), (11, 19));
    assert_eq!(of("concurrency = 3\n"), (4, 26));
}

/// The union of all slices is the unsharded step, with the checked-in
/// table, for every N up to 12 and the workflow's N, for both steps, on a
/// synthetic list: every binary the table names (a split one with the
/// tests the table names and 40 more) and 60 it does not. The real lists'
/// size, order and contents are `check-step-lists.py`'s (conditions 1 to
/// 4, on the accounting files `check` downloads), and the real cover at
/// the workflow's N is `check-accounting.py`'s, on every run (WP-258 fix
/// round 4 cost ruling (a); fix round 5, re-check e Q4: this binary runs
/// no A0, so the `test` job does not build the workspace's tests twice).
#[test]
fn the_checked_in_table_slices_cover_both_steps() {
    let t = CostTable::load(&repo()).unwrap();
    let wf_n = workflow_kiln_shards().len();
    let mut binaries: Vec<String> = t.binaries.keys().chain(&t.split).cloned().collect();
    binaries.extend((0..60).map(|i| format!("synthetic::test::b{i:02}")));
    binaries.sort();
    binaries.dedup();
    let tests: BTreeMap<String, Vec<String>> = t
        .split
        .iter()
        .map(|b| {
            let prefix = format!("{b}::");
            let named = t.tests.keys().filter_map(|k| k.strip_prefix(&prefix)).map(str::to_owned);
            (b.clone(), named.chain((0..40).map(|i| format!("m::t{i}"))).collect())
        })
        .collect();
    let items = ci_shard::items(&binaries, &t, &tests);
    assert!(items.len() > binaries.len(), "a split binary is split: {items:?}");
    for step in ["test", "kiln"] {
        for n in (1..=12).chain([wf_n]) {
            let slices = ci_shard::partition(&items, &t, step, n);
            assert_eq!(slices.len(), n, "{step} n={n}");
            assert_exact_cover(&items, &slices, &format!("{step} n={n}"));
        }
    }
}

/// `--list-binaries` takes the two test steps only. Which binaries the real
/// steps list is checked in `check`, on the accounting files
/// (`check-step-lists.py` conditions 1, 3 and 4; WP-258 fix round 4 cost
/// ruling (a) and fix round 5, re-check e Q4).
#[test]
fn list_binaries_takes_only_the_test_steps() {
    let env = ci::StepEnv::from_process();
    for step in ["lint", "clippy", "fmt", "", "tests"] {
        let err = ci::list_binaries(step, &repo(), &env.cargo(), &env).unwrap_err();
        assert!(err.contains("takes `test` or `kiln`"), "{step}: {err}");
    }
}

#[test]
fn libtest_list_parsing() {
    let ok = "a::b: test\nc: test\nd: benchmark\n\n3 tests, 0 benchmarks\n";
    // libtest counts benchmarks apart: 2 tests, 1 benchmark.
    let ok2 = "a::b: test\nc: test\nd: benchmark\n\n2 tests, 1 benchmark\n";
    assert_eq!(ci_shard::parse_libtest_list(ok2).unwrap(), vec!["a::b", "c", "d"]);
    assert!(ci_shard::parse_libtest_list(ok).is_err(), "a count that does not match");
    assert_eq!(
        ci_shard::parse_libtest_list("0 tests, 0 benchmarks\n").unwrap(),
        Vec::<String>::new()
    );
    for bad in [
        "a: test\n",
        "a: test\nnoise\n1 test, 0 benchmarks\n",
        "a: test\na: test\n2 tests, 0 benchmarks\n",
        "1 test, 0 benchmarks\na: test\n",
        "a b: test\n1 test, 0 benchmarks\n",
    ] {
        assert!(ci_shard::parse_libtest_list(bad).is_err(), "parsed: {bad:?}");
    }
    // The real format: this binary's own `--list`.
    let out = Command::new(std::env::current_exe().unwrap()).arg("--list").output().unwrap();
    let names = ci_shard::parse_libtest_list(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert!(names.iter().any(|n| n == "libtest_list_parsing"), "{names:?}");
}

fn spec(key: &str) -> BinarySpec {
    BinarySpec {
        name: key.rsplit("::").next().unwrap().to_owned(),
        timing_key: key.to_owned(),
        display_path: key.to_owned(),
        target_key: None,
        executable: PathBuf::from(format!("/bins/{key}")),
        args: vec!["--show-output".into()],
        cwd: None,
        env: Vec::new(),
        replace_env: false,
        has_runner: false,
        expected_tests: None,
        member: 0,
    }
}

/// Every slice of a step, selected as the step selects it: each whole
/// binary runs in exactly one slice, and each test of a split binary is
/// named by `--exact` in exactly one slice, never with `--skip`.
#[test]
fn selections_run_each_binary_and_each_test_once() {
    let t = table(
        "default = 10\n[split]\n\"p::test::big\" = true\n\"p::test::empty\" = true\n\
         [binaries]\n\"p::test::big\" = 200\n",
    );
    let keys = ["p::test::a", "p::test::b", "p::test::big", "p::test::c", "p::test::empty"];
    let names: Vec<String> = (0..17).map(|i| format!("m::case_{i}")).collect();
    let list = |s: &BinarySpec| -> Result<Vec<String>, String> {
        Ok(if s.timing_key == "p::test::big" { names.clone() } else { Vec::new() })
    };
    for n in 1..=6 {
        let mut whole: Vec<String> = Vec::new();
        let mut exact: Vec<String> = Vec::new();
        for k in 1..=n {
            let specs: Vec<BinarySpec> = keys.iter().map(|k| spec(k)).collect();
            let sel = ci_shard::select_with(specs, Shard { k, n }, "kiln", &t, &list).unwrap();
            for s in sel.specs {
                let args: Vec<String> =
                    s.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
                assert!(!args.iter().any(|a| a == "--skip"), "{args:?}");
                // The record's argv first; a part appends `--exact` and
                // its names (Design 258r2, WP-275 contract change 2).
                assert_eq!(args.first().map(String::as_str), Some("--show-output"), "{args:?}");
                if args.get(1).is_some_and(|a| a == "--exact") {
                    assert!(s.timing_key.starts_with("p::test::big#"), "{}", s.timing_key);
                    exact.extend(args[2..].iter().cloned());
                } else {
                    assert_eq!(args, vec!["--show-output"]);
                    whole.push(s.timing_key);
                }
            }
        }
        whole.sort();
        assert_eq!(whole, vec!["p::test::a", "p::test::b", "p::test::c", "p::test::empty"]);
        exact.sort();
        let mut want = names.clone();
        want.sort();
        assert_eq!(exact, want, "n={n}");
    }
    // A failing list fails the selection.
    let fail = |_: &BinarySpec| -> Result<Vec<String>, String> { Err("boom".into()) };
    let specs: Vec<BinarySpec> = keys.iter().map(|k| spec(k)).collect();
    assert!(ci_shard::select_with(specs, Shard { k: 1, n: 2 }, "kiln", &t, &fail).is_err());
}

/// A slice starts its heaviest binary first (by the table; a part weighs
/// its tests), so a fresh runner without recorded times does not start a
/// long binary last.
#[test]
fn a_slice_starts_heaviest_first() {
    let t = table(
        "default = 1\n[split]\n\"p::test::big\" = true\n[binaries]\n\"p::test::a\" = 5\n\
         \"p::test::b\" = 50\n\"p::test::c\" = 20\n\"p::test::big\" = 30\n",
    );
    let keys = ["p::test::a", "p::test::b", "p::test::big", "p::test::c"];
    let list = |s: &BinarySpec| -> Result<Vec<String>, String> {
        Ok(if s.timing_key == "p::test::big" { vec!["x".into(), "y".into()] } else { Vec::new() })
    };
    let specs: Vec<BinarySpec> = keys.iter().map(|k| spec(k)).collect();
    let sel = ci_shard::select_with(specs, Shard { k: 1, n: 1 }, "kiln", &t, &list).unwrap();
    let order: Vec<&str> = sel.specs.iter().map(|s| s.timing_key.as_str()).collect();
    assert_eq!(order, vec!["p::test::b", "p::test::big#1/1", "p::test::c", "p::test::a"]);
}

// --- `.github/workflows/ci.yml` -------------------------------------------

/// The workflow's text and its jobs: each two-space-indented `<id>:` line
/// under `jobs:` and the lines that follow it.
fn workflow() -> (String, Vec<(String, String)>) {
    parsed(std::fs::read_to_string(repo().join(".github/workflows/ci.yml")).unwrap())
}

/// The reviewed text of the job `slice` (`spec/landed/harness/WP-813.md`),
/// as it stands in the workflow before `check`.
const SLICE_JOB: &str = include_str!("fixtures/ci_slice_job.yml");

/// The workflow as it is, and, while it has no job `slice`, also with
/// [`SLICE_JOB`] put before `check`: the rules hold before and after the job
/// is added.
fn workflows() -> Vec<(String, Vec<(String, String)>)> {
    let (yml, jobs) = workflow();
    if jobs.iter().any(|(n, _)| n == "slice") {
        return vec![(yml, jobs)];
    }
    // The comment above `check` belongs to it.
    let at = yml.find("  # Fan-in: ").expect("the comment above `check`");
    let with = parsed(format!("{}{SLICE_JOB}{}", &yml[..at], &yml[at..]));
    vec![(yml, jobs), with]
}

fn parsed(yml: String) -> (String, Vec<(String, String)>) {
    let jobs = &yml[yml.find("\njobs:\n").expect("a jobs: map")..];
    let mut blocks: Vec<(String, String)> = Vec::new();
    for line in jobs.lines().skip(2) {
        let top = line.len() > 2 && line.starts_with("  ") && !line[2..].starts_with([' ', '#']);
        if top {
            blocks.push((line.trim().trim_end_matches(':').to_owned(), String::new()));
        } else if let Some((_, b)) = blocks.last_mut() {
            b.push_str(line);
            b.push('\n');
        }
    }
    (yml, blocks)
}

fn job<'a>(jobs: &'a [(String, String)], id: &str) -> &'a str {
    &jobs.iter().find(|(n, _)| n == id).unwrap_or_else(|| panic!("no job `{id}`")).1
}

fn workflow_kiln_shards() -> Vec<usize> {
    let (_, jobs) = workflow();
    let kiln = job(&jobs, "kiln");
    let list = kiln
        .lines()
        .find_map(|l| l.trim().strip_prefix("shard: [")?.strip_suffix(']'))
        .expect("kiln has a shard list");
    list.split(',').map(|s| s.trim().parse().unwrap()).collect()
}

/// A read-only token at top level. Check can also read Actions timing.
#[test]
fn workflow_defaults_to_a_read_only_token() {
    let (yml, jobs) = workflow();
    let head = &yml[..yml.find("\njobs:\n").unwrap()];
    assert!(
        head.contains("\npermissions:\n  contents: read\n"),
        "no `permissions: contents: read`"
    );
    let block = &head[head.find("\npermissions:\n").unwrap() + 14..];
    let more = block.lines().skip(1).take_while(|l| l.starts_with("  ")).count();
    assert_eq!(more, 0, "the token grants more than contents: read");
    for (name, b) in &jobs {
        if name == "check" {
            let permissions = b.split_once("\n    permissions:\n").expect("check permissions").1;
            let permissions: Vec<_> =
                permissions.lines().take_while(|l| l.starts_with("      ")).collect();
            assert_eq!(permissions, ["      contents: read", "      actions: read"]);
            assert_eq!(b.matches("permissions:").count(), 1, "{b}");
        } else {
            assert!(!b.contains("permissions:"), "job `{name}` raises its token");
        }
    }
    assert!(!yml.contains("secrets."), "the workflow reads a secret");
    assert_eq!(yml.matches("GITHUB_TOKEN:").count(), 1);
    assert!(!yml.contains("pull_request_target"));
}

/// `check` is the fan-in: it needs every other job but `slice`, which blocks
/// no merge (WP-813), runs `always()`, and fails unless every needed job's
/// result is `success`.
#[test]
fn check_needs_every_other_job_and_runs_always() {
    for (_, jobs) in workflows() {
        check_needs_the_gates_jobs(&jobs);
    }
}

fn check_needs_the_gates_jobs(jobs: &[(String, String)]) {
    let check = job(jobs, "check");
    let needs: BTreeSet<&str> = check
        .lines()
        .find_map(|l| l.trim().strip_prefix("needs: [")?.strip_suffix(']'))
        .expect("check has `needs: [...]`")
        .split(',')
        .map(str::trim)
        .collect();
    let others: BTreeSet<&str> =
        jobs.iter().map(|(n, _)| n.as_str()).filter(|n| !["check", "slice"].contains(n)).collect();
    assert_eq!(needs, others, "check must need every job of the gate");
    assert!(check.lines().any(|l| l.trim() == "if: always()"), "check must run `if: always()`");
    assert!(check.contains("RESULTS: ${{ toJSON(needs) }}"), "{check}");
    assert!(check.contains(r#"if v["result"] != "success""#), "{check}");
    assert!(check.contains("if not needs or bad:"), "{check}");
    // And the records (re-check SF-1): every gate artifact, then the check of
    // what they say, after the results.
    let download = check.find("uses: actions/download-artifact@").expect("check downloads");
    assert!(check[download..].contains("with: { pattern: gate-*, path: .build/records }"));
    let verify = check
        .find("run: python3 -I .github/scripts/check-records.py .build/records\n")
        .expect("check runs check-records.py on the records");
    assert!(check.find("RESULTS").unwrap() < download && download < verify, "{check}");
    assert!(check.contains("sparse-checkout: |\n            .github/scripts\n"), "{check}");
}

/// A pull request's runs share a group, so a newer push cancels the older
/// run. Every other run has its commit's own group: GitHub keeps one running
/// and one pending run per group and cancels the pending one when a newer
/// run arrives, whatever `cancel-in-progress` says, so with a group per
/// branch a push to `main` between two others would get no verdict (WP-275
/// re-check SF-2).
#[test]
fn pull_request_runs_share_a_group_and_every_other_run_has_its_own() {
    let (yml, _) = workflow();
    assert!(
        yml.contains(
            "\nconcurrency:\n  group: ci-${{ github.event_name == 'pull_request' && github.ref || \
             github.sha }}\n  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n"
        ),
        "a pull request's runs share a group; any other run's group is its commit's"
    );
    assert_eq!(yml.matches("concurrency:").count(), 1, "one concurrency rule");
    assert_eq!(yml.matches("cancel-in-progress:").count(), 1, "one concurrency rule");
}

/// A waived failure belongs only to the two advisory timing steps.
#[test]
fn only_runner_timing_steps_continue_on_error() {
    let (yml, jobs) = workflow();
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    assert_eq!(yml.matches("continue-on-error:").count(), 2, "ci.yml");
    let check = workflow_steps(job(&jobs, "check"));
    for step in &check[6..] {
        assert!(step.lines().any(|line| line == "        continue-on-error: true"), "{step}");
    }
    assert!(!action.contains("continue-on-error"), "action.yml");
}

/// The steps of the workflow, each a `      - ` item with its continuation
/// lines (the indentation every job's steps use).
fn workflow_steps(yml: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in yml.lines() {
        if line.starts_with("      - ") {
            out.push(format!("{line}\n"));
            open = true;
        } else if open && line.starts_with("        ") {
            let last = out.last_mut().unwrap();
            last.push_str(line);
            last.push('\n');
        } else if !line.trim().is_empty() {
            open = false;
        }
    }
    out
}

fn gate_steps(yml: &str) -> Vec<String> {
    let steps: Vec<String> = workflow_steps(yml)
        .into_iter()
        .filter(|s| s.contains(".github/scripts/gate-slice.sh"))
        .collect();
    assert_eq!(steps.len(), 5, "one gate step per work job");
    steps
}

/// The step that runs the gate has no condition and no shell of its own,
/// in any key order, so a job cannot succeed without running it (review
/// SF-1 R2; re-check N1, `if: false` after `run:`).
#[test]
fn the_gate_step_has_no_condition_and_no_shell() {
    let (yml, _) = workflow();
    for s in gate_steps(&yml) {
        for l in s.lines() {
            let t = l.trim_start().trim_start_matches("- ");
            assert!(!t.starts_with("if:"), "a gate step has a condition:\n{s}");
            assert!(!t.starts_with("shell:"), "a gate step has a shell of its own:\n{s}");
            assert!(!t.starts_with("continue-on-error"), "{s}");
        }
    }
}

/// The gate step runs `gate-slice.sh` and nothing after it: `|| true`,
/// `; true`, `| tee` would each make the step's status something other than
/// the gate's (re-check N2).
#[test]
fn the_gate_step_runs_only_the_gate() {
    let (yml, _) = workflow();
    for s in gate_steps(&yml) {
        let cmd = s.replace('\n', " ");
        let at = cmd.find(".github/scripts/gate-slice.sh").unwrap();
        let before = cmd[..at].trim_end();
        assert!(
            before.ends_with("run:") || before.ends_with("run: >-"),
            "the gate step runs something before the gate:\n{s}"
        );
        for w in cmd[at..].split_whitespace().skip(1) {
            assert!(
                w.starts_with("--")
                    || w.chars().all(|c| c.is_ascii_alphanumeric() || "-/${}.".contains(c)),
                "a gate step runs `{w}` after the gate:\n{s}"
            );
            for bad in ["|", ";", "&", ">", "<", "`", "$("] {
                assert!(!w.contains(bad), "a gate step runs `{w}` after the gate:\n{s}");
            }
            assert!(!["true", "exit", "false", ":"].contains(&w), "a gate step runs `{w}`:\n{s}");
        }
    }
}

/// Every `run:` step runs in bash: the only shells the workflow names are
/// the top-level default and `check`'s own, both bash, and every step of
/// the composite action says `shell: bash`. A default of `true {0}` makes
/// every step a no-op that succeeds (re-check N10); `check`'s records catch
/// that on GitHub, and this here.
#[test]
fn every_run_step_runs_in_bash() {
    let (yml, jobs) = workflow();
    let shells: Vec<&str> =
        yml.lines().map(str::trim).filter(|l| !l.starts_with('#') && l.contains("shell")).collect();
    assert_eq!(
        shells,
        vec!["run: { shell: bash }", "run: { shell: bash }"],
        "the workflow's shells: the top-level default and check's"
    );
    assert!(yml.contains("\ndefaults:\n  run: { shell: bash }\n"), "the top-level default");
    assert!(
        job(&jobs, "check").contains("\n    defaults:\n      run: { shell: bash }\n"),
        "check's own default, so the workflow's cannot turn the verdict into a no-op"
    );
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    let runs = action.lines().filter(|l| l.trim_start().starts_with("run:")).count();
    let bash = action.lines().filter(|l| l.trim() == "shell: bash").count();
    assert!(runs > 0);
    assert_eq!(runs, bash, "every step of the composite action runs in bash");
    assert_eq!(action.matches("shell:").count(), bash, "no other shell in the action");
}

/// `gate-slice.sh` exits with the gate's status (review SF-1, R4). A
/// static check: running it needs `/usr/bin/time`, which the development
/// host lacks.
#[test]
fn gate_slice_returns_the_gates_status() {
    let s = std::fs::read_to_string(repo().join(".github/scripts/gate-slice.sh")).unwrap();
    assert!(s.contains("status=\"${PIPESTATUS[0]}\""));
    assert_eq!(s.trim_end().lines().last(), Some("exit \"$status\""));
    assert_eq!(s.matches("exit 0").count(), 0, "gate-slice.sh never exits 0 on its own");
}

/// The jobs never push: the checkout's token does not stay in
/// `.git/config` while the pull request's code runs (review N).
#[test]
fn checkout_does_not_persist_the_token() {
    for (yml, jobs) in workflows() {
        let checkouts = yml.lines().filter(|l| l.contains("uses: actions/checkout@")).count();
        assert_eq!(checkouts, jobs.len(), "one checkout per job");
        for (i, _) in yml.match_indices("uses: actions/checkout@") {
            let rest = &yml[i..yml[i..].find("\n      - ").map_or(yml.len(), |e| i + e)];
            assert!(rest.contains("persist-credentials: false"), "{rest}");
        }
    }
}

/// The gate's per-binary resident-memory cap is the development host's
/// on the runner too (review SF-3).
#[test]
fn the_runner_enforces_the_rss_cap() {
    let (yml, _) = workflow();
    let head = &yml[..=yml.find("\njobs:\n").unwrap()];
    assert!(head.contains("\n  SLIP_TEST_RSS_CAP_KB: \"4194304\"\n"), "{head}");
}

/// The `test` and `kiln` jobs run the tests that need a volume that folds
/// case: a privileged container, the casefold mount before the gate, and
/// a skip for want of one fails the gate (review MF-1).
#[test]
fn the_test_and_kiln_jobs_have_a_volume_that_folds_case() {
    let (_, jobs) = workflow();
    for id in ["test", "kiln"] {
        let b = job(&jobs, id);
        assert!(b.contains(" --privileged\n"), "{id}: the container is not privileged:\n{b}");
        assert!(
            b.contains("\n    env:\n")
                && b.contains("\n      SLIP_CI_REQUIRE_NO_SKIPS: no volume that folds here\n"),
            "{id}: a missing volume must fail, not skip:\n{b}"
        );
        let mount = b.find("- run: .github/scripts/folding-volume.sh\n");
        let gate = b.find(".github/scripts/gate-slice.sh");
        assert!(
            matches!((mount, gate), (Some(m), Some(g)) if m < g),
            "{id}: the mount must come before the gate:\n{b}"
        );
    }
    for (id, b) in &jobs {
        if !["test", "kiln"].contains(&id.as_str()) {
            assert!(!b.contains("--privileged"), "{id} needs no privilege");
        }
    }
    let script = std::fs::read_to_string(repo().join(".github/scripts/folding-volume.sh")).unwrap();
    for needed in [
        "mkfs.ext4 -q -F -O casefold -E encoding=utf8",
        "mount -o loop",
        "chattr +F",
        "link=target/tmp/folding",
        "ln -sfn",
    ] {
        assert!(script.contains(needed), "folding-volume.sh: no `{needed}`");
    }
    // The skip it forbids is the one the folding tests print.
    let support =
        std::fs::read_to_string(repo().join("crates/slip_kiln/tests/common/work_root.rs")).unwrap();
    assert!(support.contains("skipped: no volume that folds here"));
}

/// Third-party actions are pinned by commit and the image by digest; the
/// toolchain is rust-toolchain.toml's alone (review FU).
#[test]
fn actions_and_image_are_pinned_and_the_toolchain_has_one_source() {
    let (yml, _) = workflow();
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    for text in [&yml, &action] {
        for line in text.lines() {
            let Some(used) = line.trim().trim_start_matches("- ").strip_prefix("uses: ") else {
                continue;
            };
            if used.starts_with("./") {
                continue;
            }
            let rev = used.split_once('@').map_or("", |(_, r)| r);
            let sha = rev.split_whitespace().next().unwrap_or("");
            assert!(
                sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
                "not pinned by commit: {line}"
            );
        }
    }
    let images: Vec<&str> = yml.lines().filter(|l| l.trim().starts_with("image:")).collect();
    assert!(!images.is_empty());
    for line in images {
        assert!(line.contains("@sha256:"), "not pinned by digest: {line}");
    }
    let toolchain = std::fs::read_to_string(repo().join("rust-toolchain.toml")).unwrap();
    let channel = toolchain
        .lines()
        .find_map(|l| l.strip_prefix("channel = \"")?.strip_suffix('"'))
        .expect("rust-toolchain.toml names a channel");
    assert!(!action.contains(channel) && !yml.contains(channel), "a second copy of {channel}");
    assert!(action.contains("open(\"rust-toolchain.toml\", \"rb\")"), "{action}");
    assert!(action.contains("toolchain: ${{ steps.toolchain.outputs.channel }}"), "{action}");
}

#[test]
fn workflow_triggers() {
    let (yml, _) = workflow();
    assert!(
        yml.contains(
            "\non:\n  push: { branches: [main] }\n  pull_request:\n  workflow_dispatch:\n"
        ),
        "push to main, pull_request, workflow_dispatch"
    );
}

#[test]
fn every_job_has_a_timeout() {
    let (_, jobs) = workflow();
    assert!(jobs.len() >= 5);
    for (name, b) in &jobs {
        let t = b
            .lines()
            .find_map(|l| l.strip_prefix("    timeout-minutes: "))
            .unwrap_or_else(|| panic!("job `{name}` has no timeout-minutes"));
        let t: u32 = t.trim().parse().unwrap();
        assert!((1..=360).contains(&t), "job `{name}`: {t} minutes");
    }
}

/// The jobs together run every step of the gate, and only through
/// `gate-slice.sh` (`cargo xtask ci`); the kiln step runs as a matrix of
/// `--shard K/N` with N the list's length and the list 1..N. `slice` is no
/// part of the gate and runs no step of it.
#[test]
fn the_jobs_run_every_gate_step() {
    for (_, jobs) in workflows() {
        jobs_run_every_gate_step(&jobs);
    }
}

fn jobs_run_every_gate_step(jobs: &[(String, String)]) {
    let mut steps = BTreeSet::new();
    for (name, b) in jobs {
        let text = b.replace('\n', " ");
        for (i, _) in text.match_indices("--step ") {
            let s = text[i + 7..].split_whitespace().next().unwrap();
            steps.insert(s.to_owned());
        }
        if name == "slice" {
            assert!(!b.contains("gate-slice.sh") && !b.contains("xtask ci"), "{b}");
        } else if name != "check" {
            assert!(b.contains(".github/scripts/gate-slice.sh "), "job `{name}`");
            assert!(b.contains("uses: ./.github/actions/slip-ci"), "job `{name}`");
            assert!(b.contains("submodules: true"), "job `{name}`");
            assert!(b.contains("retention-days: 30"), "job `{name}` keeps no gate log");
        }
    }
    let all: BTreeSet<String> = STEPS.iter().map(|s| s.name.to_owned()).collect();
    assert_eq!(steps, all, "the jobs' steps are not the gate's");
    let shards = workflow_kiln_shards();
    assert_eq!(shards, (1..=shards.len()).collect::<Vec<_>>());
    let kiln = job(jobs, "kiln").replace('\n', " ");
    assert!(kiln.contains("--shard ${{ matrix.shard }}/${{ strategy.job-total }}"), "{kiln}");
}

/// The gate's caller on a runner sets no `SLIP_*` or `KILN_*` variable
/// that is not in the gate environment (`spec/harness.md` §2).
#[test]
fn the_workflow_leaks_no_slip_or_kiln_variable() {
    let (yml, _) = workflow();
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    for text in [&yml, &action] {
        for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.starts_with("SLIP_") || word.starts_with("KILN_") {
                assert!(ci::is_gate_env_var(OsString::from(word).as_os_str()), "{word}");
            }
        }
    }
}

/// No crate or test reads `CARGO_TARGET_DIR` at compile time (`env!` or
/// `option_env!`): the value is the caller's (the development host's
/// scripts/env.sh), absent on a runner, and a build must not depend on it
/// (WP-275). A test that needs a scratch directory reads `SLIP_TEST_ROOT`
/// at run time.
#[test]
fn no_compile_time_read_of_cargo_target_dir() {
    let needle = concat!("env!(\"CARGO_TARGET_", "DIR\")");
    let root = repo();
    let tracked = Command::new("git")
        .args(["ls-files", "-z", "--", "*.rs"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(tracked.status.success(), "{:?}", tracked.stderr);
    let tracked = String::from_utf8(tracked.stdout).unwrap();
    assert!(!tracked.is_empty());
    let bad: Vec<_> = tracked
        .split_terminator('\0')
        .filter(|path| std::fs::read_to_string(root.join(path)).unwrap().contains(needle))
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// The cap and the skip rule are set once each where the tests run them, and
/// no job or step sets either again (re-check N9: a job-level cap of 0).
#[test]
fn no_job_or_step_overrides_the_cap_or_the_skip_rule() {
    let (yml, jobs) = workflow();
    assert_eq!(yml.matches("SLIP_TEST_RSS_CAP_KB:").count(), 1, "the cap is set more than once");
    assert_eq!(yml.matches("SLIP_CI_REQUIRE_NO_SKIPS:").count(), 2, "the skip rule: test, kiln");
    for (id, b) in &jobs {
        let n = usize::from(["test", "kiln"].contains(&id.as_str()));
        assert_eq!(b.matches("SLIP_CI_REQUIRE_NO_SKIPS:").count(), n, "{id}");
    }
}

// --- the scripts the jobs run, run here ------------------------------------

fn executable(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let p = f.path(rel);
    common::write_executable(&p, body).unwrap();
    p
}

fn path_with(dir: &Path) -> OsString {
    let mut dirs = vec![dir.to_path_buf()];
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    std::env::join_paths(dirs).unwrap()
}

/// A directory folds case here: `a` and `A` are one file.
fn folds(dir: &Path) -> bool {
    std::fs::write(dir.join("fold-probe"), "").unwrap();
    let r = dir.join("FOLD-PROBE").exists();
    std::fs::remove_file(dir.join("fold-probe")).unwrap();
    r
}

/// The folding script fails where its link does not fold: run with
/// stand-ins for `mkfs.ext4`, `mount` and `chattr` that do nothing, on a
/// volume that does not fold, it exits 1 and says so (re-check N8: without
/// the inode check the job would go on, and only the skip rule would catch
/// it).
#[test]
fn the_folding_script_fails_where_the_volume_does_not_fold() {
    let f = Fixture::empty("ci-github-folding");
    assert!(!folds(f.root()), "this test needs a scratch volume that does not fold case");
    for tool in ["mkfs.ext4", "mount", "chattr"] {
        executable(&f, &format!("bin/{tool}"), "#!/bin/sh\nexit 0\n");
    }
    let out = workflow_script(Command::new("bash"), f.root(), path_with(&f.path("bin")))
        .arg(repo().join(".github/scripts/folding-volume.sh"))
        .env("FOLDING_IMAGE", f.path("img"))
        .env("FOLDING_MOUNT", f.path("mnt"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("folding-volume: target/tmp/folding does not fold case"), "{err}");
}

fn workflow_script(mut command: Command, dir: &Path, path: OsString) -> Command {
    command.env_clear().env("PATH", path).current_dir(dir);
    command
}

/// Runs `gate-slice.sh <job> <args>` in `f` with a stand-in `cargo` that
/// prints `log` and exits `status`; returns the script's exit code and the
/// record it wrote.
fn gate_slice(f: &Fixture, job: &str, args: &[&str], log: &str, status: i32) -> (i32, String) {
    executable(
        f,
        "bin/cargo",
        &format!(
            "#!/bin/sh\n[ \"$1 $2\" = \"xtask ci\" ] || exit 99\nprintf '%s' '{log}'\nexit {status}\n"
        ),
    );
    run_gate_slice(f, job, args, Command::new("bash"))
}

fn run_gate_slice(f: &Fixture, job: &str, args: &[&str], shell: Command) -> (i32, String) {
    let out = workflow_script(shell, f.root(), path_with(&f.path("bin")))
        .arg(repo().join(".github/scripts/gate-slice.sh"))
        .arg(job)
        .args(args)
        .output()
        .unwrap();
    let record = std::fs::read_to_string(f.path(".build/ci-out/record.json")).unwrap_or_default();
    (out.status.code().unwrap_or(-1), record)
}

fn check_records(dir: &Path) -> (bool, String) {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let out = workflow_script(Command::new("python3"), dir, path)
        .arg("-I")
        .arg(repo().join(".github/scripts/check-records.py"))
        .arg(dir)
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// The record a passing slice writes is one `check` accepts; a failing gate
/// writes a record that says so and the job fails, even where the gate
/// printed `ok` for its steps; a step the gate never reported is never a
/// pass (re-check SF-1, end to end through `gate-slice.sh`).
#[test]
fn a_slice_record_says_what_the_gate_did() {
    let ok_log =
        "preflight: ok (0.0s)\nlint: ok (1.5s)\nfmt: ok (2.5s)\nclippy: ok (3.5s)\nci: ok\n";
    let cases: &[(&str, &str, i32, bool)] = &[
        ("passes", ok_log, 0, true),
        ("fails", "preflight: ok (0.0s)\nlint: FAILED\nci: FAILED (lint)\n", 1, false),
        ("exit-1-after-ok", ok_log, 1, false),
        (
            "no-step-line",
            "preflight: ok (0.0s)\nlint: ok (1.5s)\nclippy: ok (3.5s)\nci: ok\n",
            0,
            false,
        ),
        ("nothing", "", 0, false),
    ];
    for (tag, log, status, accepted) in cases {
        let f = Fixture::empty(&format!("ci-github-slice-{tag}"));
        let (code, record) = gate_slice(
            &f,
            "lint",
            &steps_args(&["lint", "fmt", "clippy"]).iter().map(String::as_str).collect::<Vec<_>>(),
            log,
            *status,
        );
        assert_eq!(code, *status, "{tag}: the job's status is the gate's\n{record}");
        assert!(record.contains(&format!("\"exit_status\": {status}")), "{tag}: {record}");
        let parsed = slip_model::json::parse(record.as_bytes()).unwrap();
        let host = parsed.get("host").expect("each slice records its host fingerprint");
        assert!(host.get("nproc").and_then(slip_model::json::Value::as_u64).is_some_and(|n| n > 0));
        assert!(host.get("cpu_model").is_some());
        assert!(host.get("cpu_part").is_some());
        assert!(host.get("cpu_implementer").is_some());
        assert!(host.get("region").is_some());
        // The rest of the gate, as passing records.
        let records = f.path("records");
        std::fs::create_dir_all(records.join("gate-lint")).unwrap();
        std::fs::copy(f.path(".build/ci-out/record.json"), records.join("gate-lint/record.json"))
            .unwrap();
        for (job, args) in rest_of_the_gate(&["lint"]) {
            write_record(&records, &job, &args, 0);
        }
        let (pass, err) = check_records(&records);
        assert_eq!(pass, *accepted, "{tag}: {err}");
    }
}

/// The jobs of the workflow as records: (job, `--step`/`--shard` args),
/// leaving out the jobs whose name is in `skip`.
fn rest_of_the_gate(skip: &[&str]) -> Vec<(String, Vec<String>)> {
    let mut jobs: Vec<(String, Vec<String>)> = vec![
        ("lint".into(), steps_args(&["lint", "fmt", "clippy"])),
        ("test".into(), steps_args(&["test"])),
        ("transform".into(), steps_args(&["transform"])),
        ("release".into(), steps_args(&["clang-lint", "release"])),
    ];
    for k in 1..=4 {
        let mut a = steps_args(&["kiln"]);
        a.extend(["--shard".into(), format!("{k}/4")]);
        jobs.push((format!("kiln-{k}"), a));
    }
    jobs.retain(|(j, _)| !skip.contains(&j.as_str()));
    jobs
}

fn steps_args(steps: &[&str]) -> Vec<String> {
    let mut a = vec!["--step".to_owned(), "preflight".to_owned()];
    for s in steps {
        a.extend(["--step".to_owned(), (*s).to_owned()]);
    }
    a
}

fn write_record(dir: &Path, job: &str, args: &[String], status: i32) {
    let mut steps = Vec::new();
    for w in args.windows(2) {
        if w[0] == "--step" {
            steps.push(format!("\"{}\": 1.0", w[1]));
        }
    }
    let args_json: Vec<String> = args.iter().map(|a| format!("\"{a}\"")).collect();
    let text = format!(
        "{{\"job\": \"{job}\", \"args\": [{}], \"exit_status\": {status}, \"steps\": {{{}}}}}\n",
        args_json.join(", "),
        steps.join(", ")
    );
    std::fs::create_dir_all(dir.join(format!("gate-{job}"))).unwrap();
    std::fs::write(dir.join(format!("gate-{job}/record.json")), text).unwrap();
}

// Exercise the Python entry point with the REST boundary and clock replaced.
// The rerun has a different start time from the original workflow creation.
const TIMING_API_FIXTURE: &str = r"
import datetime
import io
import json
import runpy
import sys
import urllib.error
import urllib.request

script, output, mode = sys.argv[1:]
run = 'https://api.example.invalid/repos/fixture/slip/actions/runs/42'
page = run + '/attempts/2/jobs?per_page=100&page='
test = {
    'id': 50, 'name': 'test', 'created_at': '2026-12-04T20:19:35Z',
    'started_at': '2026-12-04T20:19:41Z', 'completed_at': '2026-12-04T20:19:54Z',
    'steps': [
        {'number': 2, 'started_at': '2026-12-04T20:19:44Z'},
        {'number': 1, 'started_at': '2026-12-04T20:19:42Z'},
    ],
}
check = {
    'id': 52, 'name': 'check', 'created_at': '2026-12-04T20:19:55Z',
    'started_at': '2026-12-04T20:19:57Z', 'completed_at': '2026-12-04T20:20:05Z',
    'steps': [{'number': 1, 'started_at': '2026-12-04T20:19:58Z'}],
}
other_jobs = [{**test, 'id': i, 'name': f'test-{i}'} for i in range(100, 200)]
other_jobs[-1]['steps'] = [{'number': 1, 'started_at': '2026-12-04T20:19:35Z'}]
responses = {
    run: {'created_at': '2026-12-04T20:19:29Z', 'run_started_at': '2026-12-04T20:19:35Z'},
    page + '1': {'total_count': 102, 'jobs': [test, *other_jobs[:-1]]},
    page + '2': {'total_count': 102, 'jobs': [other_jobs[-1], check]},
}
if mode == 'no-check':
    responses[page + '1']['total_count'] = 100
elif mode == 'changing-total':
    responses[page + '2'] = {'total_count': 101, 'jobs': [check]}
elif mode == 'overlapping-pages':
    responses[page + '2']['jobs'][0] = other_jobs[-2]
elif mode == 'only-check-rerun':
    responses[run] = {
        'created_at': '2026-12-05T01:53:21Z', 'run_started_at': '2026-12-05T02:14:29Z',
    }
    # Reused transform and fresh check rows from hosted run 47464183042,
    # attempt 2. Keep a reused control with its original creation time too.
    reused = {
        'id': 145503912091, 'name': 'transform', 'run_attempt': 2,
        'created_at': '2026-12-05T02:14:31Z', 'started_at': '2026-12-05T01:53:41Z',
        'completed_at': '2026-12-05T01:58:27Z',
        'steps': [{'number': 1, 'started_at': '2026-12-05T01:53:42Z'}],
    }
    original_creation = {
        **reused, 'id': 145503943928, 'name': 'test',
        'created_at': '2026-12-05T01:53:37Z',
        'completed_at': '2026-12-05T01:59:01Z',
        'steps': [{'number': 1, 'started_at': '2026-12-05T01:53:41Z'}],
    }
    fresh_check = {
        'id': 145508832706, 'name': 'check', 'run_attempt': 2,
        'created_at': '2026-12-05T02:29:09Z', 'started_at': '2026-12-05T02:29:14Z',
        'completed_at': '2026-12-05T02:29:21Z',
        'steps': [{'number': 1, 'started_at': '2026-12-05T02:29:15Z'}],
    }
    responses[page + '1'] = {'total_count': 3, 'jobs': [reused, original_creation, fresh_check]}
    del responses[page + '2']
elif mode == 'unstarted':
    test['steps'] = [test['steps'][0], {'number': 1, 'started_at': None}]
    test['completed_at'] = None
    other_jobs[0]['steps'] = []
    other_jobs[0]['completed_at'] = None


def urlopen(request, *, timeout):
    assert request.get_method() == 'GET'
    assert request.get_header('Authorization') == 'Bearer fixture-token'
    assert 0 < timeout <= 10
    response = responses.pop(request.full_url)
    if mode == 'denied':
        raise urllib.error.HTTPError(request.full_url, 403, 'fixture denied', {}, None)
    if mode == 'malformed':
        return io.BytesIO(b'{')
    return io.BytesIO(json.dumps(response).encode())


class FixedClock(datetime.datetime):
    @classmethod
    def now(cls, tz):
        if mode == 'only-check-rerun':
            return cls(2026, 12, 5, 2, 29, 19, tzinfo=tz)
        return cls(2026, 12, 4, 20, 20, 10, 250000, tzinfo=tz)


urllib.request.urlopen = urlopen
datetime.datetime = FixedClock
sys.argv = [script, output]
runpy.run_path(script, run_name='__main__')
assert not responses, responses
";

fn runner_timing(fixture: &Fixture, mode: &str, output: &Path) -> std::process::Output {
    workflow_script(Command::new("python3"), fixture.root(), path_with(&fixture.path("bin")))
        .args(["-I", "-c", TIMING_API_FIXTURE])
        .arg(repo().join(".github/scripts/runner-timing.py"))
        .arg(output)
        .arg(mode)
        .envs([
            ("GITHUB_API_URL", "https://api.example.invalid"),
            ("GITHUB_REPOSITORY", "fixture/slip"),
            ("GITHUB_RUN_ID", "42"),
            ("GITHUB_RUN_ATTEMPT", "2"),
            ("GITHUB_JOB", "check"),
            ("GITHUB_TOKEN", "fixture-token"),
        ])
        .output()
        .unwrap()
}

#[test]
fn runner_timing_uses_the_first_step_and_observes_check_before_completion() {
    use slip_model::json::{Value, parse};

    let fixture = Fixture::empty("runner-timing");
    let path = fixture.path("timing/runner-timing.json");
    let out = runner_timing(&fixture, "ok", &path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let timing = parse(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(timing.get("run_id"), Some(&Value::Int(42)));
    assert_eq!(timing.get("run_attempt"), Some(&Value::Int(2)));
    assert_eq!(timing.get("created_at").and_then(Value::as_str), Some("2026-12-04T20:19:29Z"));
    assert_eq!(timing.get("run_started_at").and_then(Value::as_str), Some("2026-12-04T20:19:35Z"));
    assert_eq!(
        timing.get("observed_at").and_then(Value::as_str),
        Some("2026-12-04T20:20:10.250000Z")
    );
    assert_eq!(timing.get("elapsed_seconds"), Some(&Value::Float(41.25)));
    let jobs = timing.get("jobs").and_then(Value::as_array).unwrap();
    assert_eq!(jobs.len(), 102);
    let ids: BTreeSet<_> =
        jobs.iter().map(|job| job.get("id").unwrap().as_u64().unwrap()).collect();
    assert_eq!(ids, (100..200).chain([50, 52]).collect());
    assert!(jobs.iter().all(|job| job.get("reused") == Some(&Value::Bool(false))));
    assert!(jobs.iter().all(|job| matches!(job.get("queue_wait_seconds"), Some(Value::Float(_)))));
    let test = &jobs[0];
    let boundary = &jobs[jobs.len() - 2];
    let check = jobs.last().unwrap();
    let stamp = |job: &Value, field| job.get(field).and_then(Value::as_str).map(str::to_owned);
    assert_eq!(stamp(test, "name").as_deref(), Some("test"));
    assert_eq!(stamp(test, "created_at").as_deref(), Some("2026-12-04T20:19:35Z"));
    assert_eq!(stamp(test, "runner_started_at").as_deref(), Some("2026-12-04T20:19:42Z"));
    assert_eq!(stamp(test, "completed_at").as_deref(), Some("2026-12-04T20:19:54Z"));
    assert_eq!(test.get("queue_wait_seconds"), Some(&Value::Float(7.0)));
    assert_eq!(stamp(boundary, "runner_started_at").as_deref(), Some("2026-12-04T20:19:35Z"));
    assert_eq!(boundary.get("queue_wait_seconds"), Some(&Value::Float(0.0)));
    assert_eq!(stamp(check, "name").as_deref(), Some("check"));
    assert_eq!(stamp(check, "runner_started_at").as_deref(), Some("2026-12-04T20:19:58Z"));
    assert_eq!(check.get("queue_wait_seconds"), Some(&Value::Float(3.0)));
    assert_eq!(check.get("completed_at"), Some(&Value::Null));
}

#[test]
fn runner_timing_leaves_reused_jobs_without_queue_waits_on_a_check_only_rerun() {
    use slip_model::json::{Value, parse};

    let fixture = Fixture::empty("runner-timing-reused");
    let path = fixture.path("runner-timing.json");
    let out = runner_timing(&fixture, "only-check-rerun", &path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let timing = parse(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(timing.get("run_started_at").and_then(Value::as_str), Some("2026-12-05T02:14:29Z"));
    let jobs = timing.get("jobs").and_then(Value::as_array).unwrap();
    let [transform, test, check] = jobs else { panic!("expected one fresh job: {jobs:?}") };
    assert_eq!(transform.get("created_at").and_then(Value::as_str), Some("2026-12-05T02:14:31Z"));
    assert_eq!(test.get("created_at").and_then(Value::as_str), Some("2026-12-05T01:53:37Z"));
    for (job, start, completion) in [
        (transform, "2026-12-05T01:53:42Z", "2026-12-05T01:58:27Z"),
        (test, "2026-12-05T01:53:41Z", "2026-12-05T01:59:01Z"),
    ] {
        assert_eq!(job.get("runner_started_at").and_then(Value::as_str), Some(start));
        assert_eq!(job.get("completed_at").and_then(Value::as_str), Some(completion));
        assert_eq!(job.get("reused"), Some(&Value::Bool(true)));
        assert_eq!(job.get("queue_wait_seconds"), Some(&Value::Null));
    }
    assert_eq!(check.get("reused"), Some(&Value::Bool(false)));
    assert_eq!(check.get("queue_wait_seconds"), Some(&Value::Float(6.0)));
    assert_eq!(check.get("completed_at"), Some(&Value::Null));
}

#[test]
fn runner_timing_leaves_unstarted_jobs_without_queue_waits() {
    use slip_model::json::{Value, parse};

    let fixture = Fixture::empty("runner-timing-unstarted");
    let path = fixture.path("runner-timing.json");
    let out = runner_timing(&fixture, "unstarted", &path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let timing = parse(&std::fs::read(path).unwrap()).unwrap();
    let jobs = timing.get("jobs").and_then(Value::as_array).unwrap();
    // The first job has a null first step, while the second has no steps.
    for job in &jobs[..2] {
        assert_eq!(job.get("runner_started_at"), Some(&Value::Null));
        assert_eq!(job.get("completed_at"), Some(&Value::Null));
        assert_eq!(job.get("reused"), Some(&Value::Bool(false)));
        assert_eq!(job.get("queue_wait_seconds"), Some(&Value::Null));
    }
}

/// §2.1, WP-281 re-check 2 N-C. a fresh row (first step after the attempt start) whose
/// first step precedes its own creation must not derive a negative wait.
/// Also: skipped, unstarted, attempt-3 reuse from attempt 1 and 2.
#[test]
fn wp290_runner_timing_rows_never_derive_a_negative_or_reused_wait() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/scripts/runner-timing.py");
    let driver = r#"
import datetime, importlib.util, json, sys
spec = importlib.util.spec_from_file_location("rt", sys.argv[1])
rt = importlib.util.module_from_spec(spec); spec.loader.exec_module(rt)
start = datetime.datetime.fromisoformat("2026-12-05T03:00:00Z")
def job(created, steps): return {"id": 1, "name": "x", "created_at": created, "steps": steps, "completed_at": None}
rows = [
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T03:00:02Z"}]),
  job("2026-12-05T03:00:05Z", []),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": None}]),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T01:00:00Z"}]),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T02:30:00Z"}]),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T03:00:09Z"}]),
  job("2026-12-05T03:00:00Z", [{"number": 1, "started_at": "2026-12-05T03:00:00Z"}]),
]
print(json.dumps([[r["reused"], r["queue_wait_seconds"]] for r in (rt.job_timing(j, "check", start) for j in rows)]))
"#;
    let out =
        Command::new("python3").args(["-I", "-B", "-c", driver]).arg(&script).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "[[false, null], [false, null], [false, null], [true, null], [true, null], [false, 4.0], [false, 0.0]]"
    );
}

#[test]
fn runner_timing_reports_api_and_output_errors() {
    let fixture = Fixture::empty("runner-timing-errors");
    let path = fixture.path("runner-timing.json");
    for (mode, message) in [
        ("malformed", "Expecting property name"),
        ("no-check", "current job 'check' is missing"),
        ("changing-total", "job count changed across pages"),
        ("overlapping-pages", "duplicate job IDs"),
    ] {
        let out = runner_timing(&fixture, mode, &path);
        assert_eq!(out.status.code(), Some(1));
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.starts_with("runner-timing: ") && error.contains(message), "{error}");
        assert!(!error.contains("fixture-token"), "{error}");
        assert!(!path.exists(), "failed collection left an uploadable file");
    }
    let out = runner_timing(&fixture, "ok", fixture.root());
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("runner-timing: "));
}

#[test]
fn runner_timing_failures_leave_the_gate_record_verdict_in_charge() {
    let (_, jobs) = workflow();
    let check = workflow_steps(job(&jobs, "check"));
    let continues =
        |step: usize| check[step].lines().any(|l| l == "        continue-on-error: true");
    let fixture = Fixture::empty("check-with-runner-timing");
    let needs_script = check[1].split_once("        run: |\n").unwrap().1;
    let needs_script = needs_script.lines().map(|line| line.strip_prefix("          ").unwrap());
    let failed_needs =
        workflow_script(Command::new("bash"), fixture.root(), path_with(&fixture.path("bin")))
            .args(["-e", "-c", &needs_script.collect::<Vec<_>>().join("\n")])
            .env("RESULTS", r#"{"test":{"result":"failure"}}"#)
            .output()
            .unwrap();
    assert_eq!(failed_needs.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed_needs.stderr).contains("not every job succeeded"));

    let records = fixture.path("records");
    for (job, args) in rest_of_the_gate(&[]) {
        write_record(&records, &job, &args, 0);
    }
    let (passing_verdict, error) = check_records(&records);
    assert!(passing_verdict, "{error}");
    write_record(&records, "test", &steps_args(&["test"]), 1);
    let (failing_verdict, error) = check_records(&records);
    assert!(!failing_verdict && error.contains("gate-test/record.json"), "{error}");

    let path = fixture.path("runner-timing.json");
    let denied = runner_timing(&fixture, "denied", &path);
    assert_eq!(denied.status.code(), Some(1));
    let error = String::from_utf8_lossy(&denied.stderr);
    assert!(error.starts_with("runner-timing: ") && error.contains("HTTP Error 403"), "{error}");
    assert!(!error.contains("fixture-token") && !path.exists(), "{error}");
    assert!(
        check[6].lines().any(|line| line == "        if: ${{ !cancelled() }}"),
        "the timing step is skipped after a failed records verdict:\n{}",
        check[6]
    );
    let successful = runner_timing(&fixture, "ok", &path);
    assert!(successful.status.success(), "{}", String::from_utf8_lossy(&successful.stderr));
    assert!(path.is_file(), "the failed gate still records timing");

    for (needs_pass, records_pass, timing_passes, upload_passes) in [
        (true, passing_verdict, denied.status.success(), false),
        (true, passing_verdict, successful.status.success(), false),
        (true, failing_verdict, successful.status.success(), true),
        // A failed dependency verdict skips the records verdict.
        (failed_needs.status.success(), true, successful.status.success(), true),
    ] {
        // On a run that hasn't been cancelled, upload depends on the raw
        // timing outcome. GitHub retains a failed required step.
        let check_passes = (needs_pass || continues(1))
            && (records_pass || continues(3))
            && (timing_passes || continues(6))
            && (!timing_passes || upload_passes || continues(7));
        assert_eq!(
            check_passes,
            needs_pass && records_pass,
            "needs={needs_pass}, records={records_pass}, timing={timing_passes}"
        );
    }
}

/// An edit of a fixture record set.
type Edit = fn(&Path);

/// `check-records.py` passes the whole gate and fails each way a slice can
/// be missing, failed, doubled or mislabelled: the absence of a record is
/// never a pass (re-check SF-1; the class "absence of evidence reads as
/// success").
#[test]
#[allow(clippy::too_many_lines, reason = "one case per way a record set fails")]
fn check_records_passes_only_the_whole_gate() {
    let whole = rest_of_the_gate(&[]);
    let f = Fixture::empty("ci-github-records-whole");
    for (job, args) in &whole {
        write_record(f.root(), job, args, 0);
    }
    let (pass, err) = check_records(f.root());
    assert!(pass, "the whole gate: {err}");

    let cases: &[(&str, &[&str], Edit, &str)] = &[
        (
            "no records at all",
            &["lint", "test", "transform", "release", "kiln-1", "kiln-2", "kiln-3", "kiln-4"],
            |_| {},
            "no record",
        ),
        ("a job wrote none", &["transform"], |_| {}, "step `transform` ran in no slice"),
        ("a kiln slice wrote none", &["kiln-3"], |_| {}, "slices [1, 2, 4] ran, not 1..4"),
        (
            "a failed gate",
            &[],
            |d| write_record(d, "test", &steps_args(&["test"]), 1),
            "exit status is 1",
        ),
        (
            "a step without a time",
            &[],
            |d| {
                let p = d.join("gate-release/record.json");
                let t = std::fs::read_to_string(&p)
                    .unwrap()
                    .replace("\"release\": 1.0", "\"release\": null");
                std::fs::write(p, t).unwrap();
            },
            "step `release` has no time",
        ),
        (
            "a step the gate never reported",
            &[],
            |d| {
                let p = d.join("gate-release/record.json");
                let t = std::fs::read_to_string(&p).unwrap().replace(", \"release\": 1.0", "");
                std::fs::write(p, t).unwrap();
            },
            "step `release` has no time (None)",
        ),
        (
            "a status that is not a number",
            &[],
            |d| {
                let p = d.join("gate-lint/record.json");
                let t = std::fs::read_to_string(&p)
                    .unwrap()
                    .replace("\"exit_status\": 0", "\"exit_status\": false");
                std::fs::write(p, t).unwrap();
            },
            "exit status is False",
        ),
        (
            "an unreadable record",
            &[],
            |d| std::fs::write(d.join("gate-lint/record.json"), "{").unwrap(),
            "gate-lint/record.json: not a record",
        ),
        (
            "a slice twice",
            &[],
            |d| {
                let mut a = steps_args(&["kiln"]);
                a.extend(["--shard".into(), "2/4".into()]);
                write_record(d, "kiln-2b", &a, 0);
            },
            "slices [1, 2, 2, 3, 4] ran",
        ),
        (
            "slices that disagree on N",
            &[],
            |d| {
                let mut a = steps_args(&["kiln"]);
                a.extend(["--shard".into(), "4/5".into()]);
                write_record(d, "kiln-4", &a, 0);
            },
            "slices disagree on N",
        ),
        (
            "a step whole and sliced",
            &[],
            |d| write_record(d, "kiln-whole", &steps_args(&["kiln"]), 0),
            "step `kiln` ran both sliced and whole",
        ),
        (
            "a step twice",
            &[],
            |d| write_record(d, "test-again", &steps_args(&["test"]), 0),
            "step `test` ran in 2 records",
        ),
        (
            "a step the gate does not have",
            &[],
            |d| write_record(d, "extra", &steps_args(&["bench"]), 0),
            "step `bench` is not a step of the gate",
        ),
        (
            "no preflight",
            &[],
            |d| {
                let a: Vec<String> = ["--step", "test"].map(String::from).to_vec();
                write_record(d, "test", &a, 0);
            },
            "gate-test/record.json: missing `--step preflight`",
        ),
    ];
    for (what, drop, edit, needle) in cases {
        let f = Fixture::empty("ci-github-records");
        for (job, args) in rest_of_the_gate(drop) {
            write_record(f.root(), &job, &args, 0);
        }
        edit(f.root());
        let (pass, err) = check_records(f.root());
        assert!(!pass, "{what}: check-records passed");
        assert!(err.contains(needle), "{what}: wants `{needle}` in\n{err}");
    }
}

/// §2.1, FR3 SF-1a. A passing time in a neighbouring slice, or a
/// time without the corresponding argument in this record, is insufficient.
#[test]
fn check_records_requires_preflight_in_every_record() {
    let f = Fixture::empty("records-preflight-per-slice");
    for (job, args) in rest_of_the_gate(&["test"]) {
        write_record(f.root(), &job, &args, 0);
    }
    let test = f.path("gate-test/record.json");
    write_record(f.root(), "test", &steps_args(&["test"]), 0);
    let whole = std::fs::read_to_string(&test).unwrap();
    assert!(check_records(f.root()).0, "preflight at 1.0s is valid");
    std::fs::write(&test, whole.replace(r#""--step", "preflight", "#, "")).unwrap();
    let (pass, error) = check_records(f.root());
    assert!(!pass && error.contains("missing `--step preflight`"), "{error}");
    std::fs::write(test, whole.replace(r#""preflight": 1.0"#, r#""preflight": 0"#)).unwrap();
    assert!(check_records(f.root()).0, "preflight at 0s is valid");
}

/// §2.1, FR3 SF-1a. Every work job runs preflight in its gate invocation,
/// including the jobs whose only other step is sliced.
#[test]
fn every_gate_step_runs_preflight() {
    let (yml, _) = workflow();
    for step in gate_steps(&yml) {
        let command = step.replace('\n', " ");
        let invocation = command.split_once(".github/scripts/gate-slice.sh").unwrap().1;
        let first = invocation.find("--step ").expect("a gate step names its steps");
        assert!(invocation[first..].starts_with("--step preflight "), "{step}");
    }
}

/// The required check steps run with the job's shell and working directory.
#[test]
fn no_required_step_of_check_has_a_condition() {
    let (_, jobs) = workflow();
    let check = workflow_steps(job(&jobs, "check"));
    let expected = [
        "uses: actions/checkout@",
        "name: every job succeeded",
        "uses: actions/download-artifact@",
        "name: every slice of the gate ran and passed",
        "name: every item of the test steps ran in exactly one slice",
        "name: the test steps list the binaries the tests expect",
    ];
    assert_eq!(check.len(), expected.len() + 2);
    for (step, expected) in check[..expected.len()].iter().zip(expected) {
        let first = step.lines().next().and_then(|line| line.strip_prefix("      - "));
        assert!(first.is_some_and(|line| line.starts_with(expected)), "{step}");
        for line in step.lines() {
            let key = line.trim_start().trim_start_matches("- ");
            for forbidden in ["if:", "shell:", "working-directory:", "continue-on-error:"] {
                assert!(!key.starts_with(forbidden), "a step of check has `{forbidden}`:\n{step}");
            }
        }
    }
}

#[test]
fn runner_timing_and_its_pinned_upload_follow_the_verdict() {
    let (_, jobs) = workflow();
    let check_job = job(&jobs, "check");
    assert!(check_job.lines().any(|line| line == "    timeout-minutes: 8"));
    let check = workflow_steps(check_job);
    assert_eq!(
        check[3],
        concat!(
            "      - name: every slice of the gate ran and passed\n",
            "        run: python3 -I .github/scripts/check-records.py .build/records\n",
        )
    );
    assert_eq!(
        check[6],
        concat!(
            "      - name: record runner timing\n",
            "        id: runner_timing\n",
            "        if: ${{ !cancelled() }}\n",
            "        continue-on-error: true\n",
            "        timeout-minutes: 1\n",
            "        env:\n",
            "          GITHUB_TOKEN: ${{ github.token }}\n",
            "        run: python3 -I .github/scripts/runner-timing.py .build/check-out/runner-timing.json\n",
        )
    );
    assert_eq!(
        check[7],
        concat!(
            "      - name: upload runner timing\n",
            "        if: ${{ !cancelled() && steps.runner_timing.outcome == 'success' }}\n",
            "        continue-on-error: true\n",
            "        timeout-minutes: 1\n",
            "        uses: actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02 # v4.6.2\n",
            "        with:\n",
            "          name: runner-timing\n",
            "          path: .build/check-out/runner-timing.json\n",
            "          retention-days: 30\n",
            "          if-no-files-found: error\n",
        )
    );
}

/// Reads environment key groups in the workflow's existing block and
/// inline mapping layouts. Unexpected layouts fail the pinned test.
fn environment_groups(yml: &str) -> Vec<Vec<&str>> {
    let mut groups = Vec::new();
    let mut lines = yml.lines().peekable();
    while let Some(line) = lines.next() {
        let key = line.trim_start().trim_start_matches("- ");
        let Some(value) = key.strip_prefix("env:") else { continue };
        let value = value.trim();
        let keys = if value.is_empty() {
            let depth = line.len() - key.len();
            let mut keys = Vec::new();
            while let Some(next) = lines.peek() {
                let code = next.trim();
                if code.is_empty() || code.starts_with('#') {
                    lines.next();
                } else if next.len() - next.trim_start().len() > depth {
                    keys.push(code.split_once(':').expect("an environment assignment").0);
                    lines.next();
                } else {
                    break;
                }
            }
            keys
        } else {
            value
                .strip_prefix('{')
                .and_then(|map| map.strip_suffix('}'))
                .expect("an inline environment map")
                .split(',')
                .map(|item| item.split_once(':').expect("an environment assignment").0.trim())
                .collect()
        };
        let mut keys: Vec<_> = keys;
        keys.sort_unstable();
        groups.push(keys);
    }
    groups
}

/// §2.1, FR3 SF-2. Pin the variables the workflow and its action set and
/// the exact linker flags that enter the gate.
#[test]
fn hosted_gate_has_only_the_reviewed_environment_and_linker_flags() {
    let (yml, _) = workflow();
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    assert_eq!(
        environment_groups(&yml),
        [
            vec![
                "CARGO_BUILD_JOBS",
                "CARGO_INCREMENTAL",
                "CARGO_PROFILE_DEV_DEBUG",
                "CARGO_TERM_COLOR",
                "RUST_TEST_THREADS",
                "SLIP_TEST_RSS_CAP_KB"
            ],
            vec!["SLIP_CI_REQUIRE_NO_SKIPS"],
            vec!["SLIP_CI_REQUIRE_NO_SKIPS"],
            vec!["RESULTS"],
            vec!["GITHUB_TOKEN"],
        ]
    );
    assert_eq!(environment_groups(&action), [vec!["RUSTUP_INIT_SKIP_SUDO_CHECK"]]);
    let assignments: Vec<_> = action
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#') && line.contains("$GITHUB_ENV"))
        .collect();
    assert_eq!(
        assignments,
        [
            r#"echo "RUSTFLAGS=-C link-arg=-fuse-ld=lld -C link-arg=-B/usr/lib/llvm-19/bin" >> "$GITHUB_ENV""#,
        ]
    );
    let exports: Vec<_> =
        action.lines().map(str::trim).filter_map(|line| line.strip_prefix("export ")).collect();
    assert_eq!(exports, ["DEBIAN_FRONTEND=noninteractive"]);
}

/// §2.1, FR3 FU. Hosted CPUs and regions can differ between two valid
/// records. The fingerprint is informational and older records can omit it.
#[test]
fn check_records_accepts_different_host_fingerprints() {
    let f = Fixture::empty("records-hosts");
    for (name, args) in rest_of_the_gate(&[]) {
        write_record(f.root(), &name, &args, 0);
    }
    for (name, cpu, cores, region) in
        [("test", "0xd49", 4, r#""east""#), ("release", "0xd0c", 8, "null")]
    {
        let path = f.path(&format!("gate-{name}/record.json"));
        let record = std::fs::read_to_string(&path).unwrap();
        let original = record.trim_end().strip_suffix('}').unwrap();
        std::fs::write(path, format!(r#"{original}, "host": {{"cpu_part": ["{cpu}"], "nproc": {cores}, "region": {region}}}}}"#))
            .unwrap();
    }
    let (pass, error) = check_records(f.root());
    assert!(pass, "{error}");
}

/// The steps `check-records.py` requires are the gate's own.
#[test]
fn check_records_knows_the_gates_steps() {
    let script = std::fs::read_to_string(repo().join(".github/scripts/check-records.py")).unwrap();
    let block = &script[script.find("GATE_STEPS = (").unwrap()..];
    let block = &block[..block.find(")\n").unwrap()];
    let listed: Vec<&str> =
        block.lines().skip(1).map(|l| l.trim().trim_end_matches(',').trim_matches('"')).collect();
    let gate: Vec<&str> = STEPS.iter().map(|s| s.name).collect();
    assert_eq!(listed, gate);
}

/// The workflow builds `cargo xtask` with the gate's own build settings
/// (`ci::GATE_BUILD_DEFAULTS`), so the gate's cargo does not build `xtask`
/// and its dependencies a second time with other settings (WP-275 re-check
/// FU, cost: the outer build with debug info cost every job a rebuild).
#[test]
fn the_workflow_builds_xtask_with_the_gates_settings() {
    let (yml, _) = workflow();
    let env = &yml[yml.find("\nenv:\n").expect("a workflow env")..=yml.find("\njobs:\n").unwrap()];
    for (k, v) in ci::GATE_BUILD_DEFAULTS {
        assert!(
            env.contains(&format!("\n  {k}: \"{v}\"\n")),
            "{k}={v} not in the workflow env:\n{env}"
        );
        assert_eq!(yml.matches(&format!("{k}:")).count(), 1, "{k} is set more than once");
    }
}

/// §2.1. Work jobs run exactly the path from checkout to artifact upload.
#[test]
fn work_jobs_run_only_the_reviewed_steps() {
    let (_, jobs) = workflow();
    for id in ["lint", "test", "kiln", "transform", "release"] {
        let steps = workflow_steps(job(&jobs, id));
        let mut kinds: Vec<&str> = Vec::new();
        for s in &steps {
            let first = s.lines().next().unwrap().trim();
            let kind = if first.starts_with("- uses: actions/checkout@") {
                "checkout"
            } else if first == "- uses: ./.github/actions/slip-ci" {
                "setup"
            } else if first == "- run: .github/scripts/folding-volume.sh" {
                "folding"
            } else if s.contains(".github/scripts/gate-slice.sh") {
                "gate"
            } else if s.contains("uses: actions/upload-artifact@") {
                "upload"
            } else {
                panic!("job `{id}` has a step outside the reviewed list:\n{s}")
            };
            kinds.push(kind);
        }
        let want: &[&str] = if matches!(id, "test" | "kiln") {
            &["checkout", "setup", "folding", "gate", "upload"]
        } else {
            &["checkout", "setup", "gate", "upload"]
        };
        assert_eq!(kinds, want, "job `{id}`");
    }
}

/// §2.1. The runner environment and PATH receive only the linker setup.
#[test]
fn only_the_reviewed_line_writes_the_job_environment() {
    let (yml, _) = workflow();
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    let timing = std::fs::read_to_string(repo().join(".github/scripts/runner-timing.py")).unwrap();
    for (file, text) in [("ci.yml", yml), ("action.yml", action), ("runner-timing.py", timing)] {
        let code: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.starts_with('#')).collect();
        let env_lines: Vec<_> = code.iter().copied().filter(|l| l.contains("GITHUB_ENV")).collect();
        let path_lines: Vec<_> =
            code.iter().copied().filter(|l| l.contains("GITHUB_PATH")).collect();
        assert!(path_lines.is_empty(), "{file}: {path_lines:?}");
        let want = usize::from(file.ends_with("action.yml"));
        assert_eq!(env_lines.len(), want, "{file}: {env_lines:?}");
        if let [line] = env_lines.as_slice() {
            assert!(line.ends_with(r#">> "$GITHUB_ENV""#), "{line}");
        }
    }
}

/// §2.1. The setup script writes only its action outputs and linker flags.
#[test]
fn the_action_writes_only_its_outputs_and_the_linker_line() {
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    let mut targets: Vec<String> = Vec::new();
    for line in action.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        assert!(!line.contains("sed -i"), "the action edits a file: {line}");
        for word in line.split_whitespace() {
            assert!(
                !["tee", "cp", "mv", "dd", "ln"].contains(&word),
                "the action writes a file: {line}"
            );
        }
        let mut rest = line;
        while let Some(at) = rest.find('>') {
            let after = rest[at + 1..].trim_start_matches('>').trim_start();
            targets.push(after.split_whitespace().next().unwrap_or_default().to_owned());
            rest = &rest[at + 1..];
        }
    }
    targets.retain(|t| !t.is_empty());
    targets.sort();
    targets.dedup();
    assert_eq!(targets, ["\"$GITHUB_ENV\"", "\"$GITHUB_OUTPUT\"", "/dev/null"], "{targets:?}");
}

/// Bash imports exported functions at startup. Check the same shell as the
/// workflow script, even on hosts where `/usr/bin/time` bypasses shell functions.
fn slice_with_caller_cargo(f: &Fixture, body: &str, script: &str) -> (i32, String) {
    executable(f, "bin/cargo", "#!/bin/sh\nprintf 'lint: ok (1.0s)\\n'\n");
    let mut shell = Command::new("bash");
    shell.args(["-c", script, "gate-slice-test"]);
    shell.env("BASH_FUNC_cargo%%", format!("() {{ {body}; }}"));
    run_gate_slice(f, "lint", &["--step", "lint"], shell)
}

#[test]
fn a_callers_shell_function_does_not_replace_the_stand_in() {
    let f = Fixture::empty("ci-github-slice-function");
    let (code, record) = slice_with_caller_cargo(
        &f,
        "return 94",
        "[[ $(type -t cargo) == file ]] || exit 94; exec bash \"$@\"",
    );
    assert_eq!(code, 0, "{record}");
    assert!(record.contains(r#""lint": 1.0"#), "{record}");
}

#[test]
fn gate_slice_leaves_nothing_outside_its_fixture() {
    let parent = Fixture::empty("ci-github-slice-parent");
    let f = Fixture::empty("ci-github-slice-child");
    let mut shell = Command::new("bash");
    shell.env("SLIP_BUILD_ROOT", parent.root());
    shell.env("BASH_FUNC_cargo%%", r#"() { mkdir "$SLIP_BUILD_ROOT/target-slice"; }"#);
    // Cargo functions are ignored by /usr/bin/time, so exercise the actual bash
    // startup before executing the script through the same launcher.
    shell.args([
        "-c",
        r#"if declare -F cargo >/dev/null; then cargo; fi; exec bash "$@""#,
        "gate-slice-test",
    ]);
    executable(&f, "bin/cargo", "#!/bin/sh\nprintf 'lint: ok (1.0s)\\n'\n");
    let (code, record) = run_gate_slice(&f, "lint", &["--step", "lint"], shell);
    assert_eq!(code, 0, "{record}");
    assert!(record.contains(r#""lint": 1.0"#), "{record}");
    assert!(!parent.path("target-slice").exists());
}

/// One accounting file (`docs/design/notes/258r2-test-step-accounting.md`
/// §6) as `xtask ci --accounting` writes it.
#[derive(Clone)]
struct Acc {
    step: &'static str,
    k: usize,
    n: usize,
    mode: &'static str,
    ok: bool,
    items: Vec<&'static str>,
    ran: Vec<(&'static str, bool)>,
    not_in_gate: Vec<&'static str>,
    once: Vec<&'static str>,
}

impl Acc {
    fn json(&self) -> String {
        let strs = |v: &[&str]| v.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ");
        let ran: Vec<String> =
            self.ran.iter().map(|(i, ok)| format!("{{\"item\": \"{i}\", \"ok\": {ok}}}")).collect();
        format!(
            "{{\"schema\": 1, \"step\": \"{}\", \"shard\": {{\"k\": {}, \"n\": {}}}, \
             \"mode\": \"{}\", \"b_ok\": true, \"ok\": {}, \"items\": [{}], \"ran\": [{}], \
             \"not_in_gate\": [{}], \"once\": [{}]}}\n",
            self.step,
            self.k,
            self.n,
            self.mode,
            self.ok,
            strs(&self.items),
            ran.join(", "),
            strs(&self.not_in_gate),
            strs(&self.once)
        )
    }
}

/// A complete, passing set: `test` unsliced, `kiln` in three slices with
/// a split binary's tests spread over two of them and clippy in slice 1.
fn complete_accounting() -> Vec<Acc> {
    let kiln_items = vec!["k::test::a", "k::test::b", "k::test::s::t1", "k::test::s::t2"];
    let kiln = |k: usize, ran: Vec<(&'static str, bool)>, once: Vec<&'static str>| Acc {
        step: "kiln",
        k,
        n: 3,
        mode: "deferred",
        ok: true,
        items: kiln_items.clone(),
        ran,
        not_in_gate: vec!["k::test::render"],
        once,
    };
    vec![
        Acc {
            step: "test",
            k: 1,
            n: 1,
            mode: "deferred",
            ok: true,
            items: vec!["x::test::one", "x::test::two"],
            ran: vec![("x::test::one", true), ("x::test::two", true)],
            not_in_gate: Vec::new(),
            once: Vec::new(),
        },
        kiln(1, vec![("k::test::a", true), ("k::test::s::t1", true)], vec!["clippy"]),
        kiln(2, vec![("k::test::b", true), ("k::test::s::t2", true)], Vec::new()),
        kiln(3, Vec::new(), Vec::new()),
    ]
}

/// Writes `files` as the downloaded artifacts (`gate-<step>-<k>/accounting/`)
/// and runs `check-accounting.py --step test --step kiln` on them.
fn check_accounting(tag: &str, files: &[Acc]) -> (bool, String) {
    check_accounting_edited(tag, files, &|_, json| json)
}

/// [`check_accounting`] with each file's JSON passed through `edit` (its
/// index in `files`, its text) before it is written.
fn check_accounting_edited(
    tag: &str,
    files: &[Acc],
    edit: &dyn Fn(usize, String) -> String,
) -> (bool, String) {
    let f = Fixture::empty(&format!("ci-github-acc-{tag}"));
    let dir = f.path("records");
    for (i, a) in files.iter().enumerate() {
        let sub = dir.join(format!("gate-{}-{i}/accounting", a.step));
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join(format!("{}.{}-of-{}.json", a.step, a.k, a.n)), edit(i, a.json()))
            .unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let out = workflow_script(Command::new("python3"), f.root(), path)
        .arg("-I")
        .arg(repo().join(".github/scripts/check-accounting.py"))
        .args(["--step", "test", "--step", "kiln"])
        .arg(&dir)
        .output()
        .unwrap();
    let text =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

/// Note 258r2 §6: a complete set of accounting files passes the script.
#[test]
fn accounting_check_a_complete_set_passes() {
    let (pass, text) = check_accounting("complete", &complete_accounting());
    assert!(pass, "{text}");
    assert!(text.contains("every item ran in exactly one slice"), "{text}");
}

/// Note 258r2 §6, D4: each way slices can lose, double or disagree about an
/// item, or a slice can claim what it did not do, fails the script.
#[test]
fn accounting_check_fails_each_broken_set() {
    type Break = fn(&mut Vec<Acc>);
    let cases: &[(&str, Break, &str)] = &[
        ("missing-slice", |v| drop(v.remove(2)), "are not 1..3"),
        ("two-files-one-k", |v| v[2].k = 1, "are not 1..3"),
        ("differing-n", |v| v[3].n = 4, "disagree on n"),
        ("differing-items", |v| v[2].items.push("k::test::c"), "items differ"),
        (
            "item-in-no-ran",
            |v| {
                v[2].ran.pop();
            },
            "`k::test::s::t2` ran in 0 slices",
        ),
        ("item-in-two", |v| v[3].ran.push(("k::test::a", true)), "`k::test::a` ran in 2 slices"),
        ("ran-not-ok", |v| v[1].ran[0].1 = false, "`k::test::a` did not pass"),
        ("ran-outside-items", |v| v[3].ran.push(("k::test::z", true)), "ran but is not an item"),
        ("plain-file", |v| v[0].mode = "plain", "not deferred"),
        ("step-with-no-file", |v| drop(v.remove(0)), "test: no accounting file"),
        ("once-in-two", |v| v[2].once.push("clippy"), "`clippy` ran once in 2 slices"),
        ("file-not-ok", |v| v[3].ok = false, "the slice did not pass"),
        ("not-in-gate-differs", |v| v[3].not_in_gate.clear(), "not_in_gate differs"),
        ("item-twice", |v| v[0].items.push("x::test::one"), "an item listed twice"),
    ];
    for (tag, brk, want) in cases {
        let mut files = complete_accounting();
        brk(&mut files);
        let (pass, text) = check_accounting(tag, &files);
        assert!(!pass, "{tag} passed:\n{text}");
        assert!(text.contains(want), "{tag}: wanted `{want}`:\n{text}");
    }
    // No directory at all, and an empty one: never a pass.
    let (pass, text) = check_accounting("empty", &[]);
    assert!(!pass && text.contains("no accounting file"), "{text}");
}

/// WP-258 fix round 5 (re-check e SF1): the slice numbers are compared as
/// integers. A complete, passing set at N = 10 and N = 12 passes (the
/// partition is tested up to 12, and the workflow's N is the constant to
/// retune); the set at N = 10 without slice 10 names the slices in
/// integer order; a `k` or `n` that is not an integer (JSON `true` and
/// `1.0`, which Python compares equal to 1, or a string) fails.
#[test]
fn accounting_check_passes_ten_slices() {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let set = |n: usize| -> Vec<Acc> {
        let items: Vec<&'static str> = (1..=n).map(|k| leak(format!("k::test::t{k:02}"))).collect();
        let mut files = complete_accounting();
        files.truncate(1);
        assert_eq!(files[0].step, "test");
        files.extend((1..=n).map(|k| Acc {
            step: "kiln",
            k,
            n,
            mode: "deferred",
            ok: true,
            items: items.clone(),
            ran: vec![(items[k - 1], true)],
            not_in_gate: Vec::new(),
            once: if k == 1 { vec!["clippy"] } else { Vec::new() },
        }));
        files
    };
    for n in [10, 12] {
        let (pass, text) = check_accounting(&format!("n{n}"), &set(n));
        assert!(pass, "N = {n}:\n{text}");
    }
    let mut missing = set(10);
    missing.pop();
    let (pass, text) = check_accounting("n10-missing", &missing);
    assert!(!pass, "{text}");
    assert!(text.contains("kiln: slices [1, 2, 3, 4, 5, 6, 7, 8, 9] are not 1..10"), "{text}");
    // Index 0 is the `test` file (1/1), index 1 kiln's slice 1 of 10.
    let cases: &[(&str, usize, &str, &str)] = &[
        ("k-true", 1, "\"k\": 1,", "\"k\": true,"),
        ("k-float", 1, "\"k\": 1,", "\"k\": 1.0,"),
        ("k-string", 1, "\"k\": 1,", "\"k\": \"1\","),
        ("n-true", 0, "\"n\": 1}", "\"n\": true}"),
        ("n-float", 2, "\"n\": 10}", "\"n\": 10.0}"),
    ];
    for &(tag, at, from, to) in cases {
        let edit = |i: usize, json: String| {
            if i == at {
                assert!(json.contains(from), "{tag}: {json}");
                json.replace(from, to)
            } else {
                json
            }
        };
        let (pass, text) = check_accounting_edited(tag, &set(10), &edit);
        assert!(!pass, "{tag} passed:\n{text}");
        assert!(text.contains("is not a pair of integers"), "{tag}:\n{text}");
    }
}

/// `check` keeps the accounting step after the records, and the gate's
/// slices write the files it reads (`gate-slice.sh` passes `--accounting`
/// into the uploaded `.build/ci-out`).
#[test]
fn check_runs_the_accounting_step() {
    let (_, jobs) = workflow();
    let check = job(&jobs, "check");
    let records = check
        .find("run: python3 -I .github/scripts/check-records.py .build/records\n")
        .expect("check runs check-records.py");
    let acc = check
        .find(
            "run: python3 -I .github/scripts/check-accounting.py --step test --step kiln \
             .build/records\n",
        )
        .expect("check runs check-accounting.py on both test steps");
    assert!(records < acc, "{check}");
    let script = std::fs::read_to_string(repo().join(".github/scripts/gate-slice.sh")).unwrap();
    assert!(script.contains("cargo xtask ci --accounting \"$out/accounting\" \"$@\""), "{script}");
    assert!(script.contains("out=.build/ci-out"), "{script}");
}

// --- `check-step-lists.py` (WP-258 fix round 4, cost ruling (a)) --------

/// Writes one unsliced accounting file per step (`test` and `kiln`, only
/// the fields `check-step-lists.py` reads), and the cost table with the
/// `[split]` names `split`, and runs the script on them.
fn check_step_lists(
    tag: &str,
    steps: &[(&str, &[String], &[&str])],
    split: &[&str],
) -> (bool, String) {
    let f = Fixture::empty(&format!("ci-github-lists-{tag}"));
    let dir = f.path("records");
    let strs = |v: &mut dyn Iterator<Item = &str>| {
        v.map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ")
    };
    for (step, items, not_in_gate) in steps {
        let sub = dir.join(format!("gate-{step}/accounting"));
        std::fs::create_dir_all(&sub).unwrap();
        let json = format!(
            "{{\"schema\": 1, \"step\": \"{step}\", \"items\": [{}], \"not_in_gate\": [{}]}}\n",
            strs(&mut items.iter().map(String::as_str)),
            strs(&mut not_in_gate.iter().copied()),
        );
        std::fs::write(sub.join(format!("{step}.1-of-1.json")), json).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    let names: Vec<String> = split.iter().map(|b| format!("\"{b}\" = true\n")).collect();
    let toml = format!("default = 1\n[split]\n{}", names.concat());
    let table = f.path("ci-shards.toml");
    std::fs::write(&table, toml).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let out = workflow_script(Command::new("python3"), f.root(), path)
        .arg("-I")
        .arg(repo().join(".github/scripts/check-step-lists.py"))
        .arg(&table)
        .arg(&dir)
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), said)
}

/// A passing pair: `test` with 11 binaries, `xtask::test::ci_github` one
/// of them, `kiln` with 11 binaries (each exactly one over the bound), one
/// of them split into two tests.
fn step_lists() -> (Vec<String>, Vec<String>) {
    let mut test: Vec<String> = (0..10).map(|i| format!("x::test::t{i:02}")).collect();
    test.push("xtask::test::ci_github".to_owned());
    test.sort();
    let mut kiln: Vec<String> = (0..10).map(|i| format!("slip_kiln::test::k{i:02}")).collect();
    kiln.extend(["slip_kiln::test::s::m::t1".to_owned(), "slip_kiln::test::s::m::t2".to_owned()]);
    kiln.sort();
    (test, kiln)
}

const LISTS_NOT_IN_GATE: &[&str] = &["slip_refactor::test::render"];

/// The `test` step's `not_in_gate` in the broken lists (the passing pair's
/// `test` step drops nothing).
const TEST_NOT_IN_GATE: &[&str] = &["xtask::test::zz_render"];

/// The moved checks pass on lists that hold them; a `[split]` name of
/// either step, and a split binary known only by its tests, count as real.
#[test]
fn check_step_lists_passes_lists_that_hold_the_checks() {
    let (test, kiln) = step_lists();
    let steps: &[(&str, &[String], &[&str])] =
        &[("test", &test, &[]), ("kiln", &kiln, LISTS_NOT_IN_GATE)];
    let (pass, said) = check_step_lists("pass", steps, &["slip_kiln::test::s", "x::test::t01"]);
    assert!(pass, "{said}");
    assert!(said.contains("test 11 and kiln 11 binaries"), "{said}");
}

/// Each moved assertion fails the script on its own (WP-258 fix round 4,
/// the mutants of `check-step-lists.py`), and a step without a file is
/// never a pass.
#[test]
fn check_step_lists_fails_each_broken_list() {
    type Break = fn(&mut Vec<String>, &mut Vec<String>, &mut Vec<&'static str>);
    let cases: &[(&str, Break, &str)] = &[
        ("ten-binaries", |_, k, _| drop(k.remove(0)), "kiln: 10 binaries, not more than 10"),
        // Fix round 5 (re-check e Q4): the `test` halves, moved from the
        // real-workspace tests of this binary.
        ("test-ten-binaries", |t, _, _| drop(t.remove(0)), "test: 10 binaries, not more than 10"),
        (
            "no-ci-github",
            |t, _, _| {
                t.retain(|i| i != "xtask::test::ci_github");
                t.push("xtask::test::ci_gitlab".to_owned());
            },
            "test: no `xtask::test::ci_github` binary",
        ),
        (
            "test-not-in-gate-listed",
            |t, _, _| t.push("xtask::test::zz_render".to_owned()),
            "test: `xtask::test::zz_render` is not in the gate",
        ),
        (
            "no-slip-kiln",
            |_, k, _| {
                for i in k.iter_mut() {
                    *i = i.replace("slip_kiln::", "slip_cli::");
                }
            },
            "no `slip_kiln::` binary",
        ),
        ("unsorted", |_, k, _| k.swap(0, 1), "kiln: its items are not sorted and unique"),
        (
            "duplicate",
            |t, _, _| t.push("xtask::test::ci_github".to_owned()),
            "test: its items are not sorted and unique",
        ),
        ("in-both", |t, _, _| t.insert(0, "slip_kiln::test::k00".to_owned()), "is in both steps"),
        (
            "not-in-gate-listed",
            |_, k, _| {
                k.push("slip_refactor::test::render::m::t".to_owned());
                k.sort();
            },
            "is not in the gate",
        ),
        ("split-unknown", |_, _, s| s.push("slip_kiln::test::gone"), "which no step runs"),
    ];
    for (tag, brk, want) in cases {
        let (mut test, mut kiln) = step_lists();
        let mut split = vec!["slip_kiln::test::s"];
        brk(&mut test, &mut kiln, &mut split);
        let steps: &[(&str, &[String], &[&str])] =
            &[("test", &test, TEST_NOT_IN_GATE), ("kiln", &kiln, LISTS_NOT_IN_GATE)];
        let (pass, said) = check_step_lists(tag, steps, &split);
        assert!(!pass, "{tag} passed:\n{said}");
        assert!(said.contains(want), "{tag}: wanted `{want}`:\n{said}");
    }
    let (_, kiln) = step_lists();
    let (pass, said) = check_step_lists("no-test", &[("kiln", &kiln, &[])], &[]);
    assert!(!pass && said.contains("test: no accounting file"), "{said}");
}

/// The script reads the checked-in cost table's `[split]` as `CostTable`
/// does: lists that hold exactly its names pass, and each name is needed.
#[test]
fn check_step_lists_reads_the_real_cost_table() {
    let t = CostTable::load(&repo()).unwrap();
    assert!(!t.split.is_empty());
    let (test, base) = step_lists();
    let mut kiln = base.clone();
    kiln.extend(t.split.iter().map(|b| format!("{b}::m::t")));
    kiln.sort();
    let real = repo().join("bench/ci-shards.toml");
    let run = |tag: &str, kiln: &[String]| {
        let f = Fixture::empty(&format!("ci-github-lists-real-{tag}"));
        let dir = f.path("records");
        for (step, items) in [("test", &test[..]), ("kiln", kiln)] {
            let sub = dir.join(format!("gate-{step}/accounting"));
            std::fs::create_dir_all(&sub).unwrap();
            let list: Vec<String> = items.iter().map(|s| format!("\"{s}\"")).collect();
            std::fs::write(
                sub.join(format!("{step}.1-of-1.json")),
                format!("{{\"items\": [{}], \"not_in_gate\": []}}\n", list.join(", ")),
            )
            .unwrap();
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let out = workflow_script(Command::new("python3"), f.root(), path)
            .arg("-I")
            .arg(repo().join(".github/scripts/check-step-lists.py"))
            .arg(&real)
            .arg(&dir)
            .output()
            .unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (pass, said) = run("all", &kiln);
    assert!(pass, "{said}");
    let gone = t.split.iter().next().unwrap();
    let without: Vec<String> =
        kiln.iter().filter(|i| !i.starts_with(&format!("{gone}::"))).cloned().collect();
    let (pass, said) = run("one-gone", &without);
    assert!(!pass && said.contains(&format!("[split] names `{gone}`")), "{said}");
}

/// `check` runs the moved checks after the accounting proof, on the same
/// artifacts, with the cost table in its sparse checkout.
#[test]
fn check_runs_the_step_lists_step() {
    let (_, jobs) = workflow();
    let check = job(&jobs, "check");
    let acc = check
        .find("run: python3 -I .github/scripts/check-accounting.py --step test --step kiln")
        .expect("check runs check-accounting.py");
    let lists = check
        .find(
            "run: python3 -I .github/scripts/check-step-lists.py bench/ci-shards.toml \
             .build/records\n",
        )
        .expect("check runs check-step-lists.py");
    assert!(acc < lists, "{check}");
    assert!(
        check.contains(
            "          sparse-checkout: |\n            .github/scripts\n            bench\n"
        ),
        "{check}"
    );
}

fn run_rebalance(dir: &Path, extra: &[&str]) -> (bool, String, String) {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let out = workflow_script(Command::new("python3"), dir, path)
        .arg("-I")
        .arg(repo().join(".github/scripts/rebalance-shards.py"))
        .arg(dir)
        .args(extra)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn write_rebalance_fixture(dir: &Path, tail_bound: bool) {
    let test_bins = ["xtask::test::ci_github", "slip_model::test::keys"];
    let kiln_bins = [
        "slip_cli::test::big_multi",
        "slip_cli::test::small_concurrent",
        "slip_kiln::test::single_heavy",
        "slip_digest::test::fast",
    ];
    let write_job = |name: &str, rec: &str, times: &str, log: &str, acc: Option<(&str, &str)>| {
        let jdir = dir.join(format!("gate-{name}"));
        std::fs::create_dir_all(&jdir).unwrap();
        std::fs::write(jdir.join("record.json"), rec).unwrap();
        std::fs::write(jdir.join("slip-ci-times.json"), times).unwrap();
        std::fs::write(jdir.join("gate.log"), log).unwrap();
        if let Some((acc_name, acc_body)) = acc {
            let adir = jdir.join("accounting");
            std::fs::create_dir_all(&adir).unwrap();
            std::fs::write(adir.join(acc_name), acc_body).unwrap();
        }
    };
    let test_acc = format!(
        "{{\"items\": [{}], \"not_in_gate\": []}}\n",
        test_bins.iter().map(|b| format!("\"{b}\"")).collect::<Vec<_>>().join(", ")
    );
    let kiln_acc = format!(
        "{{\"items\": [{}], \"not_in_gate\": []}}\n",
        kiln_bins.iter().map(|b| format!("\"{b}\"")).collect::<Vec<_>>().join(", ")
    );
    write_job(
        "test",
        r#"{"job": "test", "exit_status": 0, "steps": {"test": 10.0}, "cpu_seconds": 50.0, "host": {"nproc": 4}}"#,
        r#"{"xtask::test::ci_github": 1.2, "slip_model::test::keys": 0.0}"#,
        "Running xtask/tests/ci_github.rs (/bin/ci_github-1)\ntest a ... ok\n",
        Some(("test.1-of-1.json", &test_acc)),
    );
    let single_sec = if tail_bound { 2000.0 } else { 250.0 };
    let big_cpu = if tail_bound { 1600.0 } else { 4000.0 };
    write_job(
        "kiln-1",
        r#"{"job": "kiln-1", "exit_status": 0, "steps": {"kiln": 400.0}, "cpu_seconds": 1750.0, "host": {"nproc": 4}}"#,
        r#"{"slip_cli::test::small_concurrent#1/2": 220.0, "slip_digest::test::fast": 10.0}"#,
        "    Finished `dev` profile [unoptimized] target(s) in 1m 20s\n\
         Running crates/slip_cli/tests/small_concurrent.rs (/bin/small_concurrent-1) [shard 1/2]\n\
         test early ... ok\n\
         test med has been running for over 60 seconds\n\
         test slow has been running for over 60 seconds\n\
         test med ... ok\n\
         test slow ... ok\n",
        Some(("kiln.1-of-2.json", &kiln_acc)),
    );
    let big_over60: String = (0..8)
        .map(|i| format!("test t{i} has been running for over 60 seconds\n"))
        .collect::<Vec<_>>()
        .concat();
    let big_tests: String =
        (0..20).map(|i| format!("test t{i} ... ok\n")).collect::<Vec<_>>().concat();
    let k2_log = format!(
        "Running crates/slip_cli/tests/big_multi.rs (/bin/big_multi-1)\n\
         {big_over60}\
         {big_tests}\
         Running crates/slip_kiln/tests/single_heavy.rs (/bin/single_heavy-1)\n\
         test solo has been running for over 60 seconds\n\
         test solo ... ok\n"
    );
    let k2_times = format!(
        r#"{{"slip_cli::test::big_multi": 800.0, "slip_kiln::test::single_heavy": {single_sec}}}"#
    );
    let k2_cpu = 1200.0 + big_cpu + single_sec;
    write_job(
        "kiln-2",
        &format!(
            r#"{{"job": "kiln-2", "exit_status": 0, "steps": {{"kiln": 950.0}}, "cpu_seconds": {k2_cpu}, "host": {{"nproc": 4}}}}"#
        ),
        &k2_times,
        &k2_log,
        Some(("kiln.2-of-2.json", &kiln_acc)),
    );
    let rt_dir = dir.join("runner-timing");
    std::fs::create_dir_all(&rt_dir).unwrap();
    std::fs::write(
        rt_dir.join("runner-timing.json"),
        r#"{"run_id": 999999, "created_at": "2026-12-20T16:35:00Z"}"#,
    )
    .unwrap();
}

/// `.github/scripts/rebalance-shards.py` produces a valid `CostTable`, handles
/// CPU-excess calibration, clippy fixed cost, load-bound vs tail-bound
/// concurrency, and fails closed on missing or failed artifacts.
#[test]
fn rebalance_shards_script_generates_valid_table_and_fails_closed() {
    let f = Fixture::empty("rebalance-load-bound");
    write_rebalance_fixture(f.root(), false);
    let (ok, stdout, stderr) = run_rebalance(f.root(), &[]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("GitHub run 999999"), "{stdout}");
    assert!(stdout.contains("2026-12-20"), "{stdout}");
    let t = CostTable::parse(&stdout).unwrap();
    assert!((t.default - 30.0).abs() < f64::EPSILON);
    assert!((t.concurrency - 1.0).abs() < f64::EPSILON, "load-bound selects concurrency=1");
    // 80s clippy * 3.5 effective vCPUs = 280.0
    assert!((t.fixed["kiln"] - 280.0).abs() < 0.2, "fixed.kiln={}", t.fixed["kiln"]);
    assert!(t.split.contains("slip_cli::test::big_multi"));
    assert!(t.split.contains("slip_cli::test::small_concurrent"));
    assert!(t.split.contains("slip_kiln::test::single_heavy"));
    assert!(!t.split.contains("slip_digest::test::fast"));
    // Excess CPU on kiln-2 attributed to big_multi (capped at 4 * 800 = 3200).
    assert!(t.binaries["slip_cli::test::big_multi"] > 2000.0);
    // Small concurrent part gives the last-finishing >60s test the full part wall.
    assert!((t.tests["slip_cli::test::small_concurrent::slow"] - 220.0).abs() < 0.1);
    assert!(t.tests["slip_cli::test::small_concurrent::med"] >= 60.0);
    assert!((t.tests["slip_kiln::test::single_heavy::solo"] - 250.0).abs() < 0.1);
    // Zero-second test binaries clamp to 0.1s.
    assert!((t.binaries["slip_model::test::keys"] - 0.1).abs() < 0.01);

    // Tail-bound run selects effective concurrency (3.5 on 4 vCPUs).
    let f_tail = Fixture::empty("rebalance-tail-bound");
    write_rebalance_fixture(f_tail.root(), true);
    let (ok, stdout, stderr) = run_rebalance(f_tail.root(), &[]);
    assert!(ok, "{stderr}");
    let t_tail = CostTable::parse(&stdout).unwrap();
    assert!(
        (t_tail.concurrency - 3.5).abs() < 0.01,
        "tail-bound concurrency={}",
        t_tail.concurrency
    );

    // Fail-closed: non-zero exit status is rejected.
    let f_bad = Fixture::empty("rebalance-failed-job");
    write_rebalance_fixture(f_bad.root(), false);
    std::fs::write(
        f_bad.path("gate-kiln-1/record.json"),
        r#"{"job": "kiln-1", "exit_status": 1, "steps": {}, "host": {"nproc": 4}}"#,
    )
    .unwrap();
    let (ok, _, stderr) = run_rebalance(f_bad.root(), &[]);
    assert!(!ok && stderr.contains("did not exit 0"), "{stderr}");

    // Fail-closed: missing binary in slip-ci-times.json is rejected.
    let f_miss = Fixture::empty("rebalance-missing-time");
    write_rebalance_fixture(f_miss.root(), false);
    std::fs::write(
        f_miss.path("gate-test/slip-ci-times.json"),
        r#"{"xtask::test::ci_github": 1.2}"#,
    )
    .unwrap();
    let (ok, _, stderr) = run_rebalance(f_miss.root(), &[]);
    assert!(!ok && stderr.contains("missing from slip-ci-times.json"), "{stderr}");
}

/// WP-485: when a split binary's named over-60-second tests exceed the
/// binary's own wall time, the generated binary weight respects the floor
/// `named_sum + MIN_BINARY_SECONDS * unnamed_cnt` (kills `w = w`).
#[test]
fn rebalance_shards_split_binary_floor() {
    let f = Fixture::empty("rebalance-split-floor");
    write_rebalance_fixture(f.root(), false);
    // `slip_cli::test::small_concurrent#1/2` has wall = 220.0s, 2 over-60s
    // tests (`slow` = 220.0s, `med` = 60.0 + 0.15 * 160.0 = 84.0s) and 1
    // unnamed test (`early` = 0.1s). Named + unnamed floor = 304.1s > 220.0s.
    let (ok, stdout, stderr) = run_rebalance(f.root(), &[]);
    assert!(ok, "{stderr}");
    let t = CostTable::parse(&stdout).unwrap();
    let named_sum = t.tests["slip_cli::test::small_concurrent::slow"]
        + t.tests["slip_cli::test::small_concurrent::med"];
    let want_floor = named_sum + 0.1;
    assert!(want_floor > 220.0, "fixture must trigger floor: named_sum={named_sum}");
    let got = t.binaries["slip_cli::test::small_concurrent"];
    assert!(
        (got - want_floor).abs() < 0.05,
        "split binary weight {got} must equal named+unnamed floor {want_floor} (not raw wall 220.0)"
    );
}

/// WP-485: boolean `exit_status: false` (which equals `0` in Python) and
/// negative durations in `slip-ci-times.json` are both rejected fail-closed.
#[test]
fn rebalance_shards_rejects_boolean_exit_status_and_negative_duration() {
    let f_bool = Fixture::empty("rebalance-bool-exit");
    write_rebalance_fixture(f_bool.root(), false);
    std::fs::write(
        f_bool.path("gate-kiln-1/record.json"),
        r#"{"job": "kiln-1", "exit_status": false, "steps": {"kiln": 400.0}, "cpu_seconds": 1750.0, "host": {"nproc": 4}}"#,
    )
    .unwrap();
    let (ok, _, stderr) = run_rebalance(f_bool.root(), &[]);
    assert!(!ok && stderr.contains("did not exit 0"), "boolean exit_status must fail: {stderr}");

    let f_neg = Fixture::empty("rebalance-neg-duration");
    write_rebalance_fixture(f_neg.root(), false);
    std::fs::write(
        f_neg.path("gate-test/slip-ci-times.json"),
        r#"{"xtask::test::ci_github": -0.5, "slip_model::test::keys": 0.0}"#,
    )
    .unwrap();
    let (ok, _, stderr) = run_rebalance(f_neg.root(), &[]);
    assert!(!ok && stderr.contains("invalid duration"), "negative duration must fail: {stderr}");
}

/// WP-485: when `runner-timing` is absent, both `--run-id` and `--date` are
/// required (fail closed instead of writing `unknown` in the header); passing
/// both yields a fully named header with no `unknown`.
#[test]
fn rebalance_shards_requires_run_identity() {
    let f = Fixture::empty("rebalance-missing-run-id");
    write_rebalance_fixture(f.root(), false);
    std::fs::remove_dir_all(f.path("runner-timing")).unwrap();

    let (ok, stdout, stderr) = run_rebalance(f.root(), &[]);
    assert!(
        !ok && stderr.contains("missing run identity"),
        "missing runner-timing without --run-id must fail closed: ok={ok} out={stdout} err={stderr}"
    );

    let (ok, stdout, stderr) = run_rebalance(f.root(), &["--run-id", "50651096629"]);
    assert!(
        !ok && stderr.contains("missing run date"),
        "missing runner-timing without --date must fail closed: ok={ok} out={stdout} err={stderr}"
    );

    let (ok, stdout, stderr) =
        run_rebalance(f.root(), &["--run-id", "50651096629", "--date", "2026-12-20"]);
    assert!(ok, "{stderr}");
    assert!(stdout.contains("Measured: GitHub run 50651096629"), "{stdout}");
    assert!(stdout.contains("2026-12-20"), "{stdout}");
    assert!(!stdout.contains("unknown"), "header must not contain `unknown`:\n{stdout}");
}

// --- the job `slice` and `corpus-slice.sh` (spec/landed/harness/WP-813.md) ---

/// The job `slice` runs exactly the reviewed steps: it is the text of
/// `fixtures/ci_slice_job.yml`, has no condition, waives no failure, is not
/// privileged, and caches the directory the script prepares.
#[test]
fn wp813_the_slice_job_is_the_reviewed_one() {
    let (_, reviewed) = SLICE_JOB.split_once("\n  slice:\n").unwrap();
    let (yml, jobs) = workflows().pop().unwrap();
    let slice = job(&jobs, "slice");
    // Comments after a job belong to the next one.
    assert!(slice.starts_with(reviewed), "the job `slice` is not the reviewed one:\n{slice}");
    assert!(slice[reviewed.len()..].lines().all(|l| l.trim_start().starts_with('#')), "{slice}");
    let steps = workflow_steps(slice);
    let starts = [
        "      - uses: actions/checkout@",
        "      - uses: ./.github/actions/slip-ci\n",
        "      - uses: actions/cache@",
        "      - run: .github/scripts/corpus-slice.sh .build/corpus\n",
        "      - if: ${{ always() }}\n        uses: actions/upload-artifact@",
    ];
    assert_eq!(steps.len(), starts.len(), "{slice}");
    for (step, start) in steps.iter().zip(starts) {
        assert!(step.starts_with(start), "{step}");
    }
    assert_eq!(steps[3].lines().count(), 1, "the slice step has another key:\n{}", steps[3]);
    assert!(steps[2].contains("\n          path: .build/corpus\n"), "{}", steps[2]);
    // `check` downloads the artifacts `gate-*`; this is none of them.
    assert!(steps[4].contains("name: slice, path: .build/slice-out/"), "{}", steps[4]);
    for bad in ["continue-on-error", "needs:", "privileged", "env:"] {
        assert!(!slice.contains(bad), "the job `slice` has `{bad}`");
    }
    assert!(yml.contains("    container: &container\n"), "the container the job refers to");
    // The key reads files that exist, so a renamed one does not leave it silently.
    let files = slice.split("hashFiles(").nth(1).unwrap().split(')').next().unwrap();
    let files: Vec<&str> = files.split(',').map(|f| f.trim().trim_matches('\'')).collect();
    for file in &files {
        assert!(repo().join(file).is_file(), "the cache key names no file `{file}`");
    }
    // What defines the corpus: its row and pin, the code that prepares it, the
    // packages and the image. The corpus's stamps see only the first two.
    for file in [
        "bench/corpora.toml",
        "kiln/scripts/oss/projects.toml",
        "xtask/src/corpus.rs",
        "xtask/src/corpus/build_env.rs",
        "xtask/src/corpus/build_tree.rs",
        "xtask/src/corpus/rows.rs",
        ".github/actions/slip-ci/action.yml",
        ".github/workflows/ci.yml",
    ] {
        assert!(files.contains(&file), "the cache key leaves out `{file}`");
    }
}

/// What the stand-in for `cargo` does in a run of `corpus-slice.sh`.
struct SliceRun {
    /// The end of what `corpus status llvm` prints.
    generated: &'static str,
    /// The line of LLVM's `config.h` on the valgrind header.
    config: &'static str,
    /// The directories with a `final.patch` that the run says it kept.
    kept: &'static [&'static str],
    /// The end of the result line; no such line is printed if empty.
    result: &'static str,
    /// The exit status of `corpus target run`.
    status: i32,
    /// The reference file.
    reference: String,
}

const SLICE_RESULT: &str = "units=3 verified=2 wrong=0 met=true closed_world=true";
const SLICE_PATCH: &str = "--- a\n+++ b\n";
const SLICE_PATCH_SHA256: &str = "6e53bf2ad8f234c60294a05a013874a211fe3c03653f48df43ac4ec085ab9a24";

/// A reference for this architecture, with `sha256`.
fn slice_reference(result: &str, bytes: usize, sha256: &str) -> String {
    format!(
        "[{}.valgrind-absent]\nresult = \"{result}\"\npatch_bytes = {bytes}\npatch_sha256 = \"{sha256}\"\n",
        std::env::consts::ARCH
    )
}

impl SliceRun {
    /// A run that passes and equals its reference.
    fn passing() -> SliceRun {
        SliceRun {
            generated: "done (53 targets)",
            config: "/* #undef HAVE_VALGRIND_VALGRIND_H */",
            kept: &["kept"],
            result: SLICE_RESULT,
            status: 0,
            reference: slice_reference(
                "units=3 wrong=0 met=true",
                SLICE_PATCH.len(),
                SLICE_PATCH_SHA256,
            ),
        }
    }

    /// Runs the script in `f`, with `env` added to an empty environment.
    /// Returns its status and all it printed.
    fn run(&self, f: &Fixture, env: &[(&str, &str)]) -> (i32, String) {
        f.write("bench/baselines/lib-support-slice.toml", &self.reference);
        f.write("work/other", "");
        std::fs::create_dir_all(f.path("tmp")).unwrap();
        let root = f.root().display();
        let mut printed = vec![format!("kept {root}/work\n")];
        for kept in self.kept {
            f.write(&format!("{kept}/final.patch"), SLICE_PATCH);
            f.write(&format!("{kept}/summary.json"), "{\"assumptions\": {\"enabled\": true}}\n");
            printed.push(format!("kept {root}/{kept}\n"));
        }
        // xtask names the migration's directory twice: when the migration
        // ends and again when the target's run does.
        for kept in self.kept {
            printed.push(format!("kept {root}/{kept}\n"));
        }
        if !self.result.is_empty() {
            printed
                .push(format!("target=lib-support-slice commit=0123 {} wall=1.0s\n", self.result));
        }
        f.write("printed", &printed.concat());
        executable(
            f,
            "bin/cargo",
            &format!(
                r#"#!/bin/sh
echo "$*" >>'{root}/calls'
case "$*" in
  "xtask corpus list") ;;
  "xtask corpus configure llvm")
    echo "$MAKEFLAGS" >'{root}/makeflags'
    for word in $MAKEFLAGS; do
      case "$word" in
        --jobserver-auth=fifo:*) [ ! -p "${{word#*fifo:}}" ] || : >'{root}/fifo-found' ;;
      esac
    done
    config="$SLIP_CORPUS_DIR/llvm/build/include/llvm/Config"
    mkdir -p "$config"
    echo '{}' >"$config/config.h"
    ;;
  "xtask corpus status llvm") echo 'generated {}' ;;
  "xtask corpus target run lib-support-slice --judged-control --judge-rounds 40 --keep --verify-timeout 3600 --history-dir "*)
    cat '{root}/printed'
    exit {}
    ;;
  *) echo "unexpected: $*" >&2; exit 99 ;;
esac
"#,
                self.config, self.generated, self.status
            ),
        );
        let mut command =
            workflow_script(Command::new("bash"), f.root(), path_with(&f.path("bin")));
        command.arg(repo().join(".github/scripts/corpus-slice.sh")).arg("corpus");
        command.env("RUNNER_TEMP", f.path("tmp")).envs(env.iter().copied());
        let out = command.output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&text).into_owned())
    }
}

/// A run that equals its reference passes, prints what a reader needs, and
/// leaves its patch for the upload, nothing in the temporary directory, and a
/// corpus in which a run cannot make its work directory.
#[test]
fn wp813_a_slice_equal_to_its_reference_passes() {
    let f = Fixture::empty("ci-github-corpus-slice-ok");
    let (code, text) = SliceRun::passing().run(&f, &[]);
    assert_eq!(code, 0, "{text}");
    for line in [
        "corpus-slice: ok: equal to the reference for ".to_owned(),
        format!("result line: target=lib-support-slice commit=0123 {SLICE_RESULT} wall=1.0s\n"),
        format!("architecture: {}\n", std::env::consts::ARCH),
        "valgrind header: absent\n".to_owned(),
        format!("patch bytes: {}\n", SLICE_PATCH.len()),
        format!("patch sha256: {SLICE_PATCH_SHA256}\n"),
        "closed world (summary.json): on, disabled by [], 0 files excluded\n".to_owned(),
        "cost of the corpus: elapsed ".to_owned(),
        "cost of the slice: elapsed ".to_owned(),
        "peak disk use: ".to_owned(),
        "largest resident memory of one process: ".to_owned(),
    ] {
        assert!(text.contains(&line), "no `{line}`:\n{text}");
    }
    let read = |p: &str| std::fs::read_to_string(f.path(p)).unwrap();
    assert_eq!(read(".build/slice-out/final.patch"), SLICE_PATCH);
    assert!(read(".build/slice-out/report.txt").contains("corpus-slice: ok"));
    assert_eq!(read("corpus/llvm/migrate"), "", "a file, not a directory a run could use");
    assert_eq!(std::fs::read_dir(f.path("tmp")).unwrap().count(), 0, "a temporary file is left");
    assert_eq!(read("calls").lines().count(), 4, "{}", read("calls"));
}

/// Every way a run can be wrong fails the job and names what differs.
#[test]
fn wp813_a_slice_that_differs_or_is_wrong_fails_with_the_reason() {
    let ok = SliceRun::passing;
    let other = "0".repeat(64);
    let differs = format!("patch sha256 differs: expected {other}, found {SLICE_PATCH_SHA256}\n");
    let missing = format!(
        "no reference for {}, valgrind header absent: measured {SLICE_PATCH_SHA256} ({} bytes)\n",
        std::env::consts::ARCH,
        SLICE_PATCH.len()
    );
    let present = ok().reference.replace("valgrind-absent", "valgrind-present");
    let n = SLICE_PATCH.len();
    let cases: Vec<(&str, SliceRun, Vec<&str>)> = vec![
        (
            "sha256",
            SliceRun { reference: slice_reference("wrong=0", n, &other), ..ok() },
            vec![&differs],
        ),
        (
            "bytes",
            SliceRun { reference: slice_reference("wrong=0", 7, SLICE_PATCH_SHA256), ..ok() },
            vec!["patch bytes differ: expected 7, found 12\n"],
        ),
        (
            "result",
            SliceRun {
                reference: slice_reference("units=4 link=ok", n, SLICE_PATCH_SHA256),
                ..ok()
            },
            vec![
                "result line differs: expected units=4, found units=3\n",
                "result line differs: expected link=ok, found no link\n",
            ],
        ),
        ("missing", SliceRun { reference: String::new(), ..ok() }, vec![&missing]),
        ("other-header", SliceRun { reference: present, ..ok() }, vec![&missing]),
        // Not even where the reference says so.
        (
            "wrong",
            SliceRun {
                result: "units=3 wrong=1 met=true",
                reference: slice_reference("units=3 wrong=1", n, SLICE_PATCH_SHA256),
                ..ok()
            },
            vec!["wrong=1, expected wrong=0\n"],
        ),
        (
            "unmet",
            SliceRun {
                result: "units=3 wrong=0 met=false",
                reference: slice_reference("units=3", n, SLICE_PATCH_SHA256),
                ..ok()
            },
            vec!["met=false, expected met=true\n"],
        ),
        (
            "status",
            SliceRun { status: 1, ..ok() },
            vec!["the run failed: `corpus target run` exited with status 1\n"],
        ),
    ];
    for (tag, run, reasons) in cases {
        let f = Fixture::empty(&format!("ci-github-corpus-slice-{tag}"));
        let (code, text) = run.run(&f, &[]);
        assert_eq!(code, 1, "{tag}: {text}");
        let failed: Vec<&str> = text.lines().filter(|l| l.contains("FAILED")).collect();
        assert_eq!(failed.len(), reasons.len(), "{tag}: {failed:?}");
        for reason in reasons {
            assert!(text.contains(&format!("corpus-slice: FAILED: {reason}")), "{tag}: {text}");
        }
        assert!(!text.contains("corpus-slice: ok"), "{tag}: {text}");
    }
}

/// A header that LLVM's configuration found selects the table
/// `valgrind-present`.
#[test]
fn wp813_a_present_header_reads_the_present_table() {
    let f = Fixture::empty("ci-github-corpus-slice-present");
    let ok = SliceRun::passing();
    let reference = ok.reference.replace("valgrind-absent", "valgrind-present");
    let config = "#define HAVE_VALGRIND_VALGRIND_H 1";
    let (code, text) = SliceRun { config, reference, ..ok }.run(&f, &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("valgrind header: present\n"), "{text}");
}

/// A table of another architecture is no reference, even where its values
/// are those of the run.
#[test]
fn wp813_another_architectures_table_is_not_used() {
    let f = Fixture::empty("ci-github-corpus-slice-arch");
    let ok = SliceRun::passing();
    let arch = std::env::consts::ARCH;
    let other = if arch == "riscv64" { "x86_64" } else { "riscv64" };
    let reference = ok.reference.replace(arch, other);
    let (code, text) = SliceRun { reference, ..ok }.run(&f, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains(&format!("no reference for {arch}, valgrind header absent")), "{text}");
}

/// A field of the result is compared as a whole: `units=3` is not `units=30`.
#[test]
fn wp813_a_result_field_is_compared_whole() {
    let f = Fixture::empty("ci-github-corpus-slice-whole");
    let run = SliceRun { result: "units=30 wrong=0 met=true", ..SliceRun::passing() };
    let (code, text) = run.run(&f, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("result line differs: expected units=3, found units=30\n"), "{text}");
}

/// A run whose result line lacks `wrong` or `met`, or has another spelling of
/// 0, fails although the reference does not name the field.
#[test]
fn wp813_a_missing_wrong_or_met_field_fails() {
    for (tag, result, reason) in [
        ("no-wrong", "units=3 met=true", "wrong=None, expected wrong=0\n"),
        ("no-met", "units=3 wrong=0", "met=None, expected met=true\n"),
        ("wrong-01", "units=3 wrong=01 met=true", "wrong=01, expected wrong=0\n"),
    ] {
        let f = Fixture::empty(&format!("ci-github-corpus-slice-{tag}"));
        let reference = slice_reference("units=3", SLICE_PATCH.len(), SLICE_PATCH_SHA256);
        let (code, text) = SliceRun { result, reference, ..SliceRun::passing() }.run(&f, &[]);
        assert_eq!(code, 1, "{tag}: {text}");
        assert!(text.contains(&format!("corpus-slice: FAILED: {reason}")), "{tag}: {text}");
    }
}

/// Two kept directories with a patch fail: which one is the run's is unknown.
#[test]
fn wp813_two_kept_patches_fail() {
    let f = Fixture::empty("ci-github-corpus-slice-two");
    let (code, text) = SliceRun { kept: &["kept", "kept2"], ..SliceRun::passing() }.run(&f, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("2 kept directories hold a final.patch, expected 1\n"), "{text}");
}

/// A second run in the same checkout is judged by its own log: one that
/// prints nothing does not pass on the first one's result.
#[test]
fn wp813_a_second_run_reads_only_its_own_log() {
    let f = Fixture::empty("ci-github-corpus-slice-stale");
    let (code, text) = SliceRun::passing().run(&f, &[]);
    assert_eq!(code, 0, "{text}");
    let (code, text) = SliceRun { kept: &[], result: "", ..SliceRun::passing() }.run(&f, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("the run printed no result line\n"), "{text}");
    assert!(text.contains("0 kept directories hold a final.patch, expected 1\n"), "{text}");
}

/// The path of the jobserver's fifo is one word of `MAKEFLAGS`: where the
/// temporary directory's path cannot be, the script makes its own in `/tmp`,
/// and removes that too.
#[test]
fn wp813_a_temp_directory_with_a_space_keeps_the_jobs() {
    for (tag, name) in [
        ("space", "runner temp"),
        ("dollar", "t$mp"),
        ("backslash", "t\\mp"),
        ("quote", "t'mp"),
        ("dquote", "t\"mp"),
        ("hash", "t#mp"),
    ] {
        let f = Fixture::empty(&format!("ci-github-corpus-slice-temp-{tag}"));
        let temp = f.path(name);
        std::fs::create_dir_all(&temp).unwrap();
        let env = [("RUNNER_TEMP", temp.to_str().unwrap()), ("CARGO_BUILD_JOBS", "2")];
        let (code, text) = SliceRun::passing().run(&f, &env);
        assert_eq!(code, 0, "{tag}: {text}");
        assert!(f.path("fifo-found").is_file(), "{tag}: MAKEFLAGS names no fifo:\n{text}");
        let flags = std::fs::read_to_string(f.path("makeflags")).unwrap();
        let own = flags.trim_end().strip_prefix("-j2 --jobserver-auth=fifo:").expect(&flags);
        assert!(own.starts_with("/tmp/corpus-slice."), "{tag}: {flags}");
        assert!(!Path::new(own).parent().unwrap().exists(), "{tag}: {own} is left");
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0, "{tag}: a file is left");
    }
}

/// A corpus that is not ready stops the job before the run.
#[test]
fn wp813_a_corpus_that_is_not_ready_stops_the_job() {
    let f = Fixture::empty("ci-github-corpus-slice-not-ready");
    let (code, text) = SliceRun { generated: "not done", ..SliceRun::passing() }.run(&f, &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("the corpus is not ready"), "{text}");
    assert!(!std::fs::read_to_string(f.path("calls")).unwrap().contains("target run"));
}

/// The jobs are `CARGO_BUILD_JOBS`, else the CPUs, from a pool of the
/// script's own, and a caller's jobserver is used as it is.
#[test]
fn wp813_the_slice_takes_its_jobs_from_the_caller() {
    let flags = |tag: &str, env: &[(&str, &str)]| {
        let f = Fixture::empty(&format!("ci-github-corpus-slice-jobs-{tag}"));
        let (code, text) = SliceRun::passing().run(&f, env);
        let flags = std::fs::read_to_string(f.path("makeflags")).unwrap_or_default();
        (code, text, flags)
    };
    let (code, text, own) = flags("set", &[("CARGO_BUILD_JOBS", "3")]);
    assert_eq!(code, 0, "{text}");
    assert!(own.starts_with("-j3 --jobserver-auth=fifo:/"), "{own}");
    let (code, text, own) = flags("cpus", &[]);
    assert_eq!(code, 0, "{text}");
    let cpus = Command::new("nproc").output().unwrap().stdout;
    let cpus = String::from_utf8(cpus).unwrap();
    assert!(own.starts_with(&format!("-j{} --jobserver-auth=fifo:/", cpus.trim())), "{own}");
    let caller = "-j9 --jobserver-auth=fifo:/nowhere/jobs";
    let (code, text, own) = flags("caller", &[("MAKEFLAGS", caller), ("CARGO_BUILD_JOBS", "3")]);
    assert_eq!((code, own.trim_end()), (0, caller), "{text}");
    let (code, text, _) = flags("bad", &[("CARGO_BUILD_JOBS", "0")]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("`0` is not a positive integer"), "{text}");
}

/// The committed reference has the hosted runner's row, and every row the
/// form the script reads, with a full checksum and a run without a wrong image.
#[test]
fn wp813_the_committed_slice_reference_is_well_formed() {
    let path = repo().join("bench/baselines/lib-support-slice.toml");
    let text = std::fs::read_to_string(path).unwrap();
    let rows: Vec<&str> = text.split("\n[").skip(1).collect();
    // The architecture that was measured at this pin of the front end.
    assert!(rows.iter().any(|r| r.starts_with("x86_64.valgrind-absent]\n")), "{text}");
    for row in rows {
        let value = |key: &str| {
            row.lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix(" = "))
                .unwrap_or_else(|| panic!("no `{key}`:\n{row}"))
        };
        for field in ["wrong=0", "met=true", "closed_world=true"] {
            assert!(value("result").trim_matches('"').split(' ').any(|w| w == field), "{row}");
        }
        assert!(value("patch_bytes").parse::<u64>().is_ok(), "{row}");
        let sha256 = value("patch_sha256").trim_matches('"');
        assert!(sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{row}");
    }
}
