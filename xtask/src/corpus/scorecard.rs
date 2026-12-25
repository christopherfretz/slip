//! `cargo xtask corpus scorecard` (`spec/harness.md` §6.7): the rows of
//! `bench/scorecard.toml`, each a transform over a breadth target, run by
//! [`script`], measured by [`measure`] and appended to the history file, one
//! JSON line per row and run.

pub mod measure;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use slip_model::json::{self, Value};

use crate::corpus::migrate::{self, Env, Failure};
use crate::corpus::script;
use crate::corpus::support_tests::{obj, secs, u64_val};
use crate::corpus::targets::{self, Problem};
use crate::lint::manifest::{self, Entry};
use measure::{Facts, Ids};

pub const USAGE: &str = "\
usage: cargo xtask corpus scorecard [--row <name>]... [--build] [--round-trip <inverse option>]...
               [-j <n>] [--worker-jobs <n>] [--slip <path>] [--work <dir>] [--list]";

/// The rows, relative to the repository.
pub const REGISTRY: &str = "bench/scorecard.toml";

/// The history, relative to the repository: raw results, not tracked.
pub const HISTORY: &str = "bench/results/llvm.script.history.jsonl";

/// One row of the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub why: String,
    /// Relative to the repository.
    pub transform: String,
    pub args: Vec<String>,
    pub target: String,
    pub expected_diff: BTreeSet<String>,
}

/// Parses the registry `text`. Every problem is returned, each at its line.
pub fn parse(text: &str) -> Result<Vec<Row>, Vec<Problem>> {
    let (headers, entries) = manifest::parse(text);
    let mut problems: Vec<Problem> = manifest::stray_lines(text)
        .into_iter()
        .map(|l| Problem::new(l, "neither a `[row]` header nor `key = value`"))
        .collect();
    let mut tables: BTreeMap<String, BTreeMap<String, Entry>> = BTreeMap::new();
    let mut names = Vec::new();
    for h in headers {
        if h.array || !targets::valid_name(&h.table) {
            problems.push(Problem::new(h.line, format!("`{}` is not a row name", h.table)));
        } else if tables.insert(h.table.clone(), BTreeMap::new()).is_some() {
            problems.push(Problem::new(h.line, format!("row `{}` appears twice", h.table)));
        } else {
            names.push((h.table, h.line));
        }
    }
    for e in entries {
        let (line, key) = (e.line, e.key.clone());
        let Some(t) = tables.get_mut(&e.table) else {
            problems.push(Problem::new(line, format!("`{key}` is in no row")));
            continue;
        };
        if !["why", "transform", "args", "target", "expected_diff"].contains(&key.as_str()) {
            problems.push(Problem::new(line, format!("unknown key `{key}`")));
        } else if t.insert(key.clone(), e).is_some() {
            problems.push(Problem::new(line, format!("key `{key}` appears twice")));
        }
    }
    let mut rows = Vec::new();
    for (name, line) in names {
        let t = &tables[&name];
        let mut text = |key: &str| match t.get(key).map(|e| (e.line, targets::string(e))) {
            Some((_, Ok(v))) if !v.is_empty() => v,
            Some((l, r)) => {
                let why = r.err().unwrap_or_else(|| format!("`{key}` is empty"));
                problems.push(Problem::new(l, why));
                String::new()
            }
            None => {
                problems.push(Problem::new(line, format!("row `{name}` has no `{key}`")));
                String::new()
            }
        };
        let (why, transform, target) = (text("why"), text("transform"), text("target"));
        let mut list = |key: &str| match t.get(key).map(|e| (e.line, targets::array(e))) {
            None => Vec::new(),
            Some((_, Ok(v))) => v,
            Some((l, Err(m))) => {
                problems.push(Problem::new(l, m));
                Vec::new()
            }
        };
        let args = list("args");
        let expected_diff = list("expected_diff").into_iter().collect();
        rows.push(Row { name, why, transform, args, target, expected_diff });
    }
    if problems.is_empty() { Ok(rows) } else { Err(problems) }
}

/// Reads the registry of `repo`.
pub fn load(repo: &Path) -> Result<Vec<Row>, String> {
    let path = repo.join(REGISTRY);
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse(&text).map_err(|problems| {
        problems.iter().fold(String::new(), |mut s, p| {
            let _ = write!(s, "\n{REGISTRY}:{}: {}", p.line, p.message);
            s
        })
    })
}

/// The options of `corpus scorecard`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    /// The rows to run; every row when empty.
    pub rows: Vec<String>,
    pub build: bool,
    /// The inverse run's options; needs exactly one `--row`.
    pub round_trip: Vec<String>,
    pub list: bool,
    pub jobs: Option<usize>,
    pub worker_jobs: Option<usize>,
    pub slip: Option<PathBuf>,
    /// The directory of the rows' work directories.
    pub work: Option<PathBuf>,
}

/// Parses the arguments after `corpus scorecard`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{arg} needs a value"));
        let size = |v: String| {
            v.parse::<usize>()
                .ok()
                .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(|| format!("{arg}: `{v}` is not a positive integer"))
        };
        match arg.as_str() {
            "--row" => {
                let v = value()?;
                if o.rows.contains(&v) {
                    return Err(format!("--row {v} given twice"));
                }
                o.rows.push(v);
            }
            "--round-trip" => o.round_trip.push(value()?),
            "--build" if !o.build => o.build = true,
            "--list" if !o.list => o.list = true,
            "-j" if o.jobs.is_none() => o.jobs = Some(size(value()?)?),
            "--worker-jobs" if o.worker_jobs.is_none() => o.worker_jobs = Some(size(value()?)?),
            "--slip" if o.slip.is_none() => o.slip = Some(PathBuf::from(value()?)),
            "--work" if o.work.is_none() => o.work = Some(PathBuf::from(value()?)),
            "--build" | "--list" | "-j" | "--worker-jobs" | "--slip" | "--work" => {
                return Err(format!("{arg} given twice"));
            }
            a => return Err(format!("unknown argument `{a}`")),
        }
    }
    if !o.round_trip.is_empty() && o.rows.len() != 1 {
        return Err("--round-trip gives one row's inverse: name that row with --row".to_owned());
    }
    Ok(o)
}

/// Entry point: 0 when every row passed ([`run`]), 1 when one did not, 2 on
/// an error.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let o = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask corpus scorecard: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(repo, &o, &Env::from_process(), &mut std::io::stdout()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(Failure::Usage(e)) => {
            eprintln!("xtask corpus scorecard: {e}\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(e)) => {
            eprintln!("xtask corpus scorecard: {e}");
            ExitCode::from(2)
        }
    }
}

/// Runs the rows one after another and appends each one's line to the
/// history. Returns whether every row passed as `corpus script` says: the
/// result accepted, with `--build` its candidate right, and with
/// `--round-trip` the sources given back. A row that cannot be run or
/// measured ends the command with its error; the lines before it stay.
pub fn run(
    repo: &Path,
    o: &Options,
    env: &Env,
    out: &mut (dyn Write + Send),
) -> Result<bool, Failure> {
    let rows = load(repo).map_err(Failure::Error)?;
    let mut chosen = Vec::new();
    for name in &o.rows {
        let row = rows.iter().find(|r| r.name == *name);
        chosen.push(row.ok_or_else(|| {
            Failure::Usage(format!("{REGISTRY} has no row `{name}` (`corpus scorecard --list`)"))
        })?);
    }
    if o.rows.is_empty() {
        chosen.extend(&rows);
    }
    if o.list {
        for r in chosen {
            let _ = writeln!(out, "{} (target {}): {}", r.name, r.target, r.why);
        }
        return Ok(true);
    }
    let root = o.work.clone().unwrap_or_else(|| {
        let target = env.target_dir.as_deref().filter(|v| !v.is_empty());
        target.map_or_else(|| repo.join("target"), PathBuf::from).join("corpus-scorecard")
    });
    let mut all = true;
    for row in chosen {
        let work = root.join(&row.name);
        let options = script::Options {
            target: row.target.clone(),
            transform: repo.join(&row.transform),
            transform_args: row.args.clone(),
            build: o.build,
            jobs: o.jobs,
            worker_jobs: o.worker_jobs,
            slip: o.slip.clone(),
            work: Some(work.clone()),
            expected_diff: row.expected_diff.clone(),
            round_trip: o.round_trip.clone(),
            ..script::Options::default()
        };
        let _ = writeln!(out, "row {}", row.name);
        let passed = script::run(repo, &options, env, out)?;
        let entry = read_run(repo, row, &work, passed).map_err(Failure::Error)?;
        let _ = writeln!(out, "{}", summary(&entry));
        migrate::append_history_line(&repo.join(HISTORY), &entry).map_err(Failure::Error)?;
        all &= passed;
    }
    Ok(all)
}

/// `part` of `whole` in percent, to two decimals; null when `whole` is 0:
/// nothing proposed is not everything accepted.
fn percent(part: u64, whole: u64) -> Value {
    if whole == 0 {
        return Value::Null;
    }
    let hundredths = (u128::from(part) * 10_000 + u128::from(whole) / 2) / u128::from(whole);
    #[allow(clippy::cast_precision_loss, reason = "at most 10000")]
    Value::Float(hundredths as f64 / 100.0)
}

/// The tree a run was made from.
struct Made {
    commit: String,
    kiln_pin: String,
}

/// Reads what the run of `row` left in `work` and makes its history line.
fn read_run(repo: &Path, row: &Row, work: &Path, passed: bool) -> Result<Value, String> {
    let path = work.join("script.json");
    let bytes = fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let doc = json::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = |key: &str| {
        let v = doc.get(key).and_then(Value::as_str);
        v.ok_or_else(|| format!("{}: no `{key}`", path.display()))
    };
    let round = text("round")?.parse().map_err(|e| format!("{}: `round`: {e}", path.display()))?;
    let ids = Ids { plan: text("plan")?, round, edits: text("edits")?, result: text("result")? };
    let facts = Facts::read(&work.join("store"), ids)?;
    let made = Made { commit: migrate::git_head(repo), kiln_pin: migrate::git_kiln_pin(repo) };
    Ok(entry(&made, row, &doc, &facts, passed))
}

/// The history line of `row` (`spec/harness.md` §6.7.3), from the result
/// document `doc` of its run and the `f` read from its store.
fn entry(made: &Made, row: &Row, doc: &Value, f: &Facts, passed: bool) -> Value {
    let copy = |key: &str| doc.get(key).cloned().unwrap_or(Value::Null);
    let candidate =
        |key: &str| doc.get("candidate").and_then(|c| c.get(key)).cloned().unwrap_or(Value::Null);
    let strings = |v: &mut dyn Iterator<Item = &String>| {
        Value::Array(v.map(|s| Value::Str(s.clone())).collect())
    };
    let stage = |key: &str, name: &str| {
        doc.get(key).and_then(|s| s.get(name)).cloned().unwrap_or(Value::Null)
    };
    let peak = ["plan", "reduce"]
        .iter()
        .filter_map(|s| stage("stage_peak_rss_kb", s).as_u64())
        .map(|kb| kb * 1024)
        .chain([f.coordinator_peak_rss])
        .max()
        .unwrap_or(0);
    let stages = ["plan", "map", "reduce", "check"]
        .map(|s| {
            let cost = [("cpu_s", stage("stage_cpu_s", s)), ("wall_s", stage("stage_wall_s", s))];
            (s, obj(cost.to_vec()))
        })
        .to_vec();
    let (proposed, accepted) = (f.proposed(), f.accepted_units());
    obj(vec![
        ("when", Value::Str(migrate::utc_iso8601_now())),
        ("commit", Value::Str(made.commit.clone())),
        ("kiln_pin", Value::Str(made.kiln_pin.clone())),
        ("arch", Value::Str(std::env::consts::ARCH.to_owned())),
        ("row", Value::Str(row.name.clone())),
        ("target", Value::Str(row.target.clone())),
        ("transform", Value::Str(row.transform.clone())),
        ("args", strings(&mut row.args.iter())),
        ("expected_diff", strings(&mut row.expected_diff.iter())),
        ("passed", Value::Bool(passed)),
        ("state", Value::Str(f.state.name().to_owned())),
        ("accepted", Value::Bool(measure::accepted(f.state))),
        (
            "units",
            obj(vec![
                ("proposed", u64_val(proposed)),
                ("accepted", u64_val(accepted)),
                ("accepted_percent", percent(accepted, proposed)),
                ("left", obj(f.left().into_iter().map(|(k, n)| (k, u64_val(n))).collect())),
            ]),
        ),
        ("edits", u64_val(f.edits)),
        ("reports", obj(f.reports.map(|(k, n)| (k, u64_val(n))).to_vec())),
        ("unwitnessed_sites", u64_val(f.unwitnessed)),
        ("declared_bytes", u64_val(f.declared_bytes)),
        ("owned_bytes", u64_val(f.owned_bytes)),
        ("build", candidate("build")),
        ("tests", candidate("tests")),
        ("wrong", candidate("wrong")),
        ("false_refusals", candidate("false_refusals")),
        ("expected_unused", copy("expected_unused")),
        ("builds", copy("build")),
        ("passes", u64_val(f.map.runs)),
        ("judgments", u64_val(f.verify.runs)),
        ("stages", obj(stages)),
        (
            "peak_rss",
            obj(vec![
                ("coordinator", u64_val(peak)),
                ("workers", { u64_val(f.map.peak_rss.max(f.verify.peak_rss)) }),
            ]),
        ),
        ("worker_cpu_s", {
            obj(vec![
                ("map", Value::Float(secs(f.map.cpu_ns))),
                ("verify", Value::Float(secs(f.verify.cpu_ns))),
            ])
        }),
        ("round_trip", copy("round_trip")),
        ("wall_s", copy("wall_s")),
    ])
}

/// The line a person reads, from the history line.
fn summary(entry: &Value) -> String {
    let show = |path: &[&str]| {
        let v = path.iter().try_fold(entry, |v, k| v.get(k));
        match v {
            None | Some(Value::Null) => "-".to_owned(),
            Some(Value::Str(s)) => s.clone(),
            Some(v) => json::write_compact(v).unwrap_or_else(|e| e.to_string()),
        }
    };
    format!(
        "scorecard {}: {}, units {} of {} accepted ({}%), left {}, unwitnessed {}, declared {} of \
         {} bytes, wrong {}, false refusals {}, round trip {}",
        show(&["row"]),
        show(&["state"]),
        show(&["units", "accepted"]),
        show(&["units", "proposed"]),
        show(&["units", "accepted_percent"]),
        show(&["units", "left"]),
        show(&["unwitnessed_sites"]),
        show(&["declared_bytes"]),
        show(&["owned_bytes"]),
        show(&["wrong"]),
        show(&["false_refusals"]),
        show(&["round_trip", "outcome"]),
    )
}

#[cfg(test)]
mod tests {
    use slip_model::result::State;

    use super::measure::{Site, Unit, Workers, cause};
    use super::*;

    fn lines(problems: Vec<Problem>) -> Vec<String> {
        problems.into_iter().map(|p| format!("{} {}", p.line, p.message)).collect()
    }

    /// `spec/harness.md` §6.7.2: a row, with C++ strings and braces in its
    /// options, and every fault named at its line.
    #[test]
    fn wp592_the_registry() {
        let rows = parse(
            "[a-b]\nwhy = \"w\"\ntransform = \"t.cpp\"\nargs = ['-DP={\"x::f\",\"x::g\"}', \
             '-DQ=1']\ntarget = \"support\"\nexpected_diff = [\n    \"T:S.B\",\n    \
             \"T:S.A\",\n]\n",
        )
        .unwrap();
        assert_eq!(
            rows,
            [Row {
                name: "a-b".to_owned(),
                why: "w".to_owned(),
                transform: "t.cpp".to_owned(),
                args: vec!["-DP={\"x::f\",\"x::g\"}".to_owned(), "-DQ=1".to_owned()],
                target: "support".to_owned(),
                expected_diff: ["T:S.A".to_owned(), "T:S.B".to_owned()].into(),
            }]
        );
        let all = "why = \"w\"\ntransform = \"t\"\ntarget = \"s\"\n";
        for (text, want) in [
            (format!("[a]\n{all}[a]\n{all}"), "5 row `a` appears twice"),
            ("[a]\ntransform = \"t\"\ntarget = \"s\"\n".to_owned(), "1 row `a` has no `why`"),
            (format!("[a]\n{all}extra = \"x\"\n"), "5 unknown key `extra`"),
            (format!("[a]\n{all}why = \"x\"\n"), "5 key `why` appears twice"),
            (all.to_owned(), "1 `why` is in no row"),
        ] {
            let got = lines(parse(&text).unwrap_err());
            assert!(got.iter().any(|l| l == want), "{want}: {got:?}");
        }
    }

    /// `spec/harness.md` §6.7.2: the rows of this repository name a
    /// transform that is there, a target of `bench/targets.toml` and tests of
    /// that target's binaries.
    #[test]
    fn wp592_the_rows_of_the_repository() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let rows = load(&repo).unwrap();
        assert!(rows.len() >= 2, "{rows:?}");
        let targets = targets::load(&repo).unwrap();
        for r in rows {
            assert!(repo.join(&r.transform).is_file(), "{r:?}");
            let t = targets::find(&targets, &r.target).unwrap();
            for id in &r.expected_diff {
                let binary = id.split(':').next().unwrap();
                assert!(t.tests.iter().any(|b| b == binary), "{id}: {r:?}");
            }
        }
    }

    #[test]
    fn wp592_the_arguments() {
        let a = |v: &[&str]| parse_args(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        let o = a(&["--row", "x", "--build", "--round-trip", "-DA=1", "-j", "4"]).unwrap();
        assert_eq!((o.rows, o.round_trip), (vec!["x".to_owned()], vec!["-DA=1".to_owned()]));
        assert!(o.build && o.jobs == Some(4));
        assert_eq!(a(&[]).unwrap(), Options::default());
        for (bad, want) in [
            (&["--round-trip", "-DA=1"][..], "name that row"),
            (&["--row", "x", "--row", "y", "--round-trip", "-DA=1"], "name that row"),
            (&["--row", "x", "--row", "x"], "given twice"),
            (&["--build", "--build"], "given twice"),
            (&["-j", "0"], "positive"),
            (&["--row"], "needs a value"),
            (&["x"], "unknown argument `x`"),
        ] {
            let e = a(bad).unwrap_err();
            assert!(e.contains(want), "{bad:?}: {e}");
        }
    }

    /// `spec/harness.md` §6.7.3: every counter of the line is the one its
    /// name says. All differ and none is 0, so a pair that is crossed or a
    /// field that is always 0 shows.
    #[test]
    fn wp592_every_counter_is_written_under_its_name() {
        let site = |lo| Site { path: b"/s/a.cpp".to_vec(), lo, hi: lo + 1 };
        let unit = |lo, left| Unit { sites: vec![site(lo)], left };
        let f = Facts {
            state: State::NotVerified,
            units: vec![
                unit(1, None),
                unit(2, None),
                unit(3, Some(cause::MISMATCH)),
                unit(4, Some("conflict")),
                unit(5, Some("conflict")),
                unit(6, Some("conflict")),
            ],
            reports: [("error", 11), ("review", 12), ("note", 13)],
            edits: 14,
            unwitnessed: 15,
            declared_bytes: 16,
            owned_bytes: 17,
            map: Workers { runs: 18, wall_ns: 1, cpu_ns: 19_000_000_000, peak_rss: 20 },
            verify: Workers { runs: 21, wall_ns: 2, cpu_ns: 22_000_000_000, peak_rss: 23 },
            coordinator_peak_rss: 24,
        };
        let doc = json::parse(
            br#"{"candidate":{"build":"passed","tests":"failed","wrong":31,"false_refusals":32},
"expected_unused":["T:S.C"],"build":[{"name":"T"}],"round_trip":{"outcome":"identical"},
"stage_cpu_s":{"plan":41.5,"map":42.5,"reduce":43.5,"check":44.5},
"stage_wall_s":{"plan":45.5,"map":46.5,"reduce":47.5,"check":48.5},
"stage_peak_rss_kb":{"plan":1,"map":900,"reduce":2,"check":901},"wall_s":49.5}"#,
        )
        .unwrap();
        let row = Row {
            name: "r".to_owned(),
            why: "w".to_owned(),
            transform: "t.cpp".to_owned(),
            args: vec!["-DA=1".to_owned()],
            target: "s".to_owned(),
            expected_diff: ["T:S.C".to_owned()].into(),
        };
        let made = Made { commit: "c0".to_owned(), kiln_pin: "k0".to_owned() };
        let got = entry(&made, &row, &doc, &f, false);
        let Value::Object(mut members) = got.clone() else { panic!("{got:?}") };
        members.retain(|(k, _)| k != "when" && k != "arch");
        let want = json::parse(
            br#"{"commit":"c0","kiln_pin":"k0","row":"r","target":"s","transform":"t.cpp",
"args":["-DA=1"],"expected_diff":["T:S.C"],"passed":false,"state":"not_verified","accepted":false,
"units":{"proposed":6,"accepted":2,"accepted_percent":33.33,"left":{"conflict":3,"mismatch":1}},
"edits":14,"reports":{"error":11,"review":12,"note":13},"unwitnessed_sites":15,
"declared_bytes":16,"owned_bytes":17,"build":"passed","tests":"failed","wrong":31,
"false_refusals":32,"expected_unused":["T:S.C"],"builds":[{"name":"T"}],"passes":18,
"judgments":21,"stages":{"plan":{"cpu_s":41.5,"wall_s":45.5},"map":{"cpu_s":42.5,"wall_s":46.5},
"reduce":{"cpu_s":43.5,"wall_s":47.5},"check":{"cpu_s":44.5,"wall_s":48.5}},
"peak_rss":{"coordinator":2048,"workers":23},"worker_cpu_s":{"map":19.0,"verify":22.0},
"round_trip":{"outcome":"identical"},"wall_s":49.5}"#,
        )
        .unwrap();
        let text = |v: &Value| json::write_compact(v).unwrap();
        assert_eq!(text(&Value::Object(members)), text(&want));
        let line = summary(&got);
        assert!(line.contains("units 2 of 6 accepted (33.33%)"), "{line}");
        assert!(line.contains("wrong 31, false refusals 32"), "{line}");
    }

    /// `spec/harness.md` §6.7.3: nothing proposed has no percentage.
    #[test]
    fn wp592_the_percentage() {
        assert_eq!(percent(0, 0), Value::Null);
        assert_eq!(percent(0, 3), Value::Float(0.0));
        assert_eq!(percent(1, 3), Value::Float(33.33));
        assert_eq!(percent(3, 3), Value::Float(100.0));
    }
}
