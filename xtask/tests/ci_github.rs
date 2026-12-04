//! The gate on GitHub Actions (`spec/harness.md` §2.1, `docs/wp/WP-275.md`):
//! the slices of `cargo xtask ci --shard K/N` (`xtask::ci_shard`) and the
//! shape of `.github/workflows/ci.yml`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use xtask::ci::{self, STEPS};
use xtask::ci_shard::{self, CostTable, Item, Shard};
use xtask::test_runner::BinarySpec;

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

#[test]
fn the_checked_in_cost_table_parses_and_names_real_binaries() {
    let t = CostTable::load(&repo()).unwrap();
    assert!(t.default > 0.0);
    let mut real = BTreeSet::new();
    for step in ["test", "kiln"] {
        real.extend(list_binaries(step));
    }
    for b in &t.split {
        assert!(real.contains(b), "[split] names `{b}`, which no step runs");
    }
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

fn list_binaries(step: &str) -> Vec<String> {
    let env = ci::StepEnv::from_process();
    ci::list_binaries(step, &repo(), &env.cargo(), &env).unwrap()
}

/// The union of all slices is the unsharded step, on the real workspace's
/// binaries (`ci --list-binaries`) and the checked-in table, for every N
/// up to 12 and the workflow's N; the tests of each split binary (which a
/// run lists from the built binary) are stood in for here.
#[test]
fn the_real_steps_slices_cover_them() {
    let t = CostTable::load(&repo()).unwrap();
    let wf_n = workflow_kiln_shards().len();
    for step in ["test", "kiln"] {
        let binaries = list_binaries(step);
        assert!(binaries.len() > 10, "{step}: {binaries:?}");
        let sorted = {
            let mut b = binaries.clone();
            b.sort();
            b.dedup();
            b
        };
        assert_eq!(binaries, sorted, "{step}: --list-binaries is sorted and unique");
        let tests: BTreeMap<String, Vec<String>> = binaries
            .iter()
            .filter(|b| t.split.contains(*b))
            .map(|b| (b.clone(), (0..40).map(|i| format!("m::t{i}")).collect()))
            .collect();
        let items = ci_shard::items(&binaries, &t, &tests);
        for n in (1..=12).chain([wf_n]) {
            assert_exact_cover(&items, &ci_shard::partition(&items, &t, step, n), step);
        }
    }
}

#[test]
fn list_binaries_names_the_steps() {
    let test = list_binaries("test");
    let kiln = list_binaries("kiln");
    assert!(test.iter().any(|b| b == "xtask::test::ci_github"), "{test:?}");
    assert!(kiln.iter().any(|b| b.starts_with("slip_kiln::")), "{kiln:?}");
    assert!(test.iter().all(|b| !kiln.contains(b)));
    for (p, t) in ci::NOT_IN_GATE {
        assert!(!kiln.iter().any(|b| b == &format!("{p}::test::{t}")), "{p}/{t} is listed");
    }
    let env = ci::StepEnv::from_process();
    assert!(ci::list_binaries("lint", &repo(), &env.cargo(), &env).is_err());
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
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .output()
        .unwrap();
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
                assert_eq!(args.last().map(String::as_str), Some("--show-output"), "{args:?}");
                if args[0] == "--exact" {
                    assert!(s.timing_key.starts_with("p::test::big#"), "{}", s.timing_key);
                    exact.extend(args[1..args.len() - 1].iter().cloned());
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
    let yml = std::fs::read_to_string(repo().join(".github/workflows/ci.yml")).unwrap();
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

/// Like Kiln's `ci_tests::workflows_default_to_a_read_only_token`: a
/// read-only token at top level, and no job raises its own.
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
        assert!(!b.contains("permissions:"), "job `{name}` raises its token");
    }
    assert!(!yml.contains("secrets."), "the workflow reads a secret");
    assert!(!yml.contains("pull_request_target"));
}

/// `check` is the fan-in: it needs every other job, runs `always()`, and
/// fails unless every needed job's result is `success`.
#[test]
fn check_needs_every_other_job_and_runs_always() {
    let (_, jobs) = workflow();
    let check = job(&jobs, "check");
    let needs: BTreeSet<&str> = check
        .lines()
        .find_map(|l| l.trim().strip_prefix("needs: [")?.strip_suffix(']'))
        .expect("check has `needs: [...]`")
        .split(',')
        .map(str::trim)
        .collect();
    let others: BTreeSet<&str> =
        jobs.iter().map(|(n, _)| n.as_str()).filter(|n| *n != "check").collect();
    assert_eq!(needs, others, "check must need every other job");
    assert!(check.lines().any(|l| l.trim() == "if: always()"), "check must run `if: always()`");
    assert!(check.contains("RESULTS: ${{ toJSON(needs) }}"), "{check}");
    assert!(check.contains(r#"if v["result"] != "success""#), "{check}");
    assert!(check.contains("if not needs or bad:"), "{check}");
}

#[test]
fn superseded_runs_are_cancelled() {
    let (yml, _) = workflow();
    assert!(
        yml.contains("\nconcurrency:\n  group: ci-${{ github.ref }}\n  cancel-in-progress: true\n"),
        "concurrency must cancel a superseded run of the same ref"
    );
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
/// `--shard K/N` with N the list's length and the list 1..N.
#[test]
fn the_jobs_run_every_gate_step() {
    let (_, jobs) = workflow();
    let mut steps = BTreeSet::new();
    for (name, b) in &jobs {
        let text = b.replace('\n', " ");
        for (i, _) in text.match_indices("--step ") {
            let s = text[i + 7..].split_whitespace().next().unwrap();
            steps.insert(s.to_owned());
        }
        if name != "check" {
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
    let kiln = job(&jobs, "kiln").replace('\n', " ");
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

/// A test or crate that reads `CARGO_TARGET_DIR` at compile time builds
/// only where the caller exported it (the development host's
/// scripts/env.sh), not on a runner (WP-275): it must be `option_env!`.
#[test]
fn nothing_reads_cargo_target_dir_at_compile_time() {
    let needle = concat!("env!(\"CARGO_TARGET_", "DIR\")");
    let mut bad = Vec::new();
    for dir in ["crates", "xtask"] {
        walk(&repo().join(dir), &mut |p, text| {
            for (i, _) in text.match_indices(needle) {
                if !text[..i].ends_with("option_") {
                    bad.push(p.display().to_string());
                }
            }
        });
    }
    assert!(bad.is_empty(), "{bad:?}");
}

fn walk(dir: &Path, f: &mut dyn FnMut(&Path, &str)) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, f);
        } else if p.extension().is_some_and(|x| x == "rs")
            && let Ok(text) = std::fs::read_to_string(&p)
        {
            f(&p, &text);
        }
    }
}
