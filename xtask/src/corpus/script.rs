//! `cargo xtask corpus script`: a constexpr transform (`spec/api.md`) run
//! over a registry target through the stages of `spec/edits.md` §10.1, the
//! experiment of `docs/wp/WP-092.md` and `docs/wp/WP-093.md`.
//!
//! Modeled on `corpus rename` (§6.5): the target's selection (the link
//! closures of its tests, as `corpus target run` selects them) is planned,
//! `slip map --transform` runs the transform once per observer, `slip
//! reduce` joins the claims, and `slip check` applies them to the overlay,
//! verifies, and writes the candidate patch (`--candidate-patch`,
//! `spec/edits.md` §8.6) whatever the result's state. With `--build` the
//! candidate is applied to a copy of the corpus, the target's test binaries
//! and closure targets are built with clang and run, and each test is
//! compared with the baseline of `corpus target run` (its cache, or built
//! here). Every build line names the check's state, and the run is counted
//! ([`candidate`]): `wrong` when the result is accepted and the build or the
//! tests fail, a false refusal when it is not and they pass. A transform
//! that declares a change of behaviour names the tests that change with it
//! (`--expected-diff <binary>:<Suite.Name>`): their differences are
//! `declared` and fail nothing; any other difference fails the tests.
//!
//! The transform's times are not counters (`docs/wp/WP-093.md` rule 2): the
//! workers write them, one line per job, under `SLIP_TRANSFORM_TIMES`, and
//! this command sums them beside the parse and digest time of the same jobs.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use slip_model::editset::{Cause, EditSet};
use slip_model::json::{self, Value};
use slip_model::result::Category;

use crate::corpus::build_env::Jobserver;
use crate::corpus::candidate::{self, Judged, Ran};
use crate::corpus::migrate::{self, Env, Failure};
use crate::corpus::support_tests::{
    self, Lines, Reaper, Run, Side, TestOutcome, Tools, Usage, baseline_clean, compare, obj, secs,
    u64_val,
};
use crate::corpus::target_tests::{
    self, BaselineBin, BaselineExtra, cache_lookup_with_extras, closures, extra_closures,
};
use crate::corpus::targets::{self, RunOptions, Target};
use crate::corpus::{self, Layout, rename, rows};
use crate::slip_run;

pub const USAGE: &str = "\
usage: cargo xtask corpus script <target> --transform <file.cpp> [--transform-arg <option>]...
               [--build] [--keep] [-j <n>] [--worker-jobs <n>] [--slip <path>]
               [--test-timeout <seconds>] [--fresh-baseline] [--work <dir>]
               [--expected-diff <binary>:<Suite.Name>]...
               [--round-trip <option of the inverse run>]...";

/// The environment variable the workers write their times under
/// (`slip_cli`'s `worker::transform::TIMES_ENV`).
pub const TIMES_ENV: &str = "SLIP_TRANSFORM_TIMES";

/// The worker jobs a script map asks for unless told (`docs/wp/WP-092.md`
/// rule 3: the transform is compiled once per worker process).
pub const DEFAULT_WORKER_JOBS: usize = 16;

/// The options of `corpus script`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools, reason = "one flag per command-line switch")]
pub struct Options {
    pub target: String,
    pub transform: PathBuf,
    pub transform_args: Vec<String>,
    /// `--build`: build and test the candidate, whatever the state.
    pub build: bool,
    pub keep: bool,
    pub jobs: Option<usize>,
    pub worker_jobs: Option<usize>,
    pub slip: Option<PathBuf>,
    pub test_timeout: Option<Duration>,
    pub fresh_baseline: bool,
    pub work: Option<PathBuf>,
    /// `--expected-diff <binary>:<Suite.Name>`: a test whose outcome the
    /// transform's declared change of behaviour changes. Its difference
    /// from the baseline is `declared`, never a failure of the tests.
    pub expected_diff: BTreeSet<String>,
    /// `--round-trip <option>`: the author's options of the inverse run.
    /// Not empty: the candidate is applied to a copy of the sources, the
    /// same transform runs over the copy with these options, its candidate
    /// is applied too, and the copy is compared with the sources.
    pub round_trip: Vec<String>,
}

/// Parses the arguments after `corpus script`.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut transform = None;
    let mut it = args.iter();
    let positive = |arg: &str, v: &str| {
        v.parse::<u64>()
            .ok()
            .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| format!("{arg}: `{v}` is not a positive integer"))
    };
    let size =
        |arg: &str, v: &str| usize::try_from(positive(arg, v)?).map_err(|e| format!("{arg}: {e}"));
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--transform" if transform.is_none() => transform = Some(PathBuf::from(value()?)),
            "--transform-arg" => o.transform_args.push(value()?),
            "--round-trip" => o.round_trip.push(value()?),
            "--build" if !o.build => o.build = true,
            "--keep" if !o.keep => o.keep = true,
            "--fresh-baseline" if !o.fresh_baseline => o.fresh_baseline = true,
            "-j" if o.jobs.is_none() => o.jobs = Some(size(arg, &value()?)?),
            "--worker-jobs" if o.worker_jobs.is_none() => {
                o.worker_jobs = Some(size(arg, &value()?)?);
            }
            "--slip" if o.slip.is_none() => o.slip = Some(PathBuf::from(value()?)),
            "--work" if o.work.is_none() => o.work = Some(PathBuf::from(value()?)),
            "--test-timeout" if o.test_timeout.is_none() => {
                o.test_timeout = Some(Duration::from_secs(positive(arg, &value()?)?));
            }
            "--expected-diff" => {
                let v = value()?;
                if !v.split_once(':').is_some_and(|(b, t)| !b.is_empty() && !t.is_empty()) {
                    return Err(format!("--expected-diff: `{v}` is not `<binary>:<Suite.Name>`"));
                }
                if !o.expected_diff.insert(v.clone()) {
                    return Err(format!("--expected-diff `{v}` given twice"));
                }
            }
            "--transform" | "--build" | "--keep" | "--fresh-baseline" | "-j" | "--worker-jobs"
            | "--slip" | "--work" | "--test-timeout" => {
                return Err(format!("{arg} given twice"));
            }
            a if a.starts_with('-') => return Err(format!("unknown option {a}")),
            a if o.target.is_empty() => a.clone_into(&mut o.target),
            a => return Err(format!("unexpected argument `{a}`")),
        }
    }
    if o.target.is_empty() {
        return Err("missing target".to_owned());
    }
    o.transform = transform.ok_or("`--transform <file.cpp>` is required")?;
    Ok(o)
}

/// Entry point: 0 when the result is accepted (and, with `--build`, its
/// candidate built and its tests passed), 1 when not, 2 on an error.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let o = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask corpus script: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let env = Env::from_process();
    let mut stdout = std::io::stdout();
    match run(repo, &o, &env, &mut stdout) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(Failure::Usage(e)) => {
            eprintln!("xtask corpus script: {e}\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(e)) => {
            eprintln!("xtask corpus script: {e}");
            ExitCode::from(2)
        }
    }
}

fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn elapsed_ns(t: Instant) -> u64 {
    u64::try_from(t.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// One stage's `slip` run: its output and its wall time (its exit
/// status is one `ok` allows).
struct Stage {
    stdout: String,
    wall_ns: u64,
    /// The process's and its workers' CPU time, and the largest resident
    /// size of one of them.
    usage: Usage,
}

impl Stage {
    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().rev().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    /// The id of the line `<key> <id>` or `<key> <id>: …`.
    fn id(&self, key: &str) -> Result<String, String> {
        let v = self.value(key).ok_or_else(|| format!("slip printed no `{key}` line"))?;
        Ok(v.split(':').next().unwrap_or(v).to_owned())
    }
}

/// Runs `slip <args>` under `time -v` with its output in
/// `<work>/<name>.log` (standard output, then standard error), echoing
/// standard output to `out`.
#[allow(clippy::too_many_arguments, reason = "one stage's command and where it goes")]
fn slip_stage(
    time: &Path,
    slip: &Path,
    name: &str,
    args: &[OsString],
    env: &[(&str, &Path)],
    work: &Path,
    ok: &[i32],
    out: &mut dyn Write,
) -> Result<Stage, String> {
    let started = Instant::now();
    let usage_file = work.join(format!("{name}.time"));
    let mut cmd = Command::new(time);
    cmd.args(["-v", "-o"]).arg(&usage_file).arg(slip).args(args).stdin(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let output = slip_run::output_child(&mut cmd)
        .map_err(|e| format!("cannot run {}: {e}", slip.display()))?;
    let wall_ns = elapsed_ns(started);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let log = work.join(format!("{name}.log"));
    let mut text = output.stdout.clone();
    text.extend_from_slice(&output.stderr);
    fs::write(&log, &text).map_err(|e| format!("cannot write {}: {e}", log.display()))?;
    for line in stdout.lines() {
        say(out, &format!("  {name}: {line}"));
    }
    let status = output.status.code();
    say(out, &format!("step {name}: exit {status:?} in {:.1}s", secs(wall_ns)));
    if !status.is_some_and(|c| ok.contains(&c)) {
        return Err(format!(
            "slip {name} failed ({}); the log is {}",
            output.status,
            log.display()
        ));
    }
    // A `time` that wrote no report leaves the figures out (null).
    let report = fs::read_to_string(&usage_file).unwrap_or_default();
    let usage = support_tests::parse_time_v(&report);
    Ok(Stage { stdout, wall_ns, usage })
}

/// The sums of the workers' time lines (`docs/wp/WP-093.md` rule 2), in
/// nanoseconds: per field, over every job.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Times {
    pub jobs: u64,
    pub compiles: u64,
    pub compile_wall: u64,
    pub compile_cpu: u64,
    pub job_wall: u64,
    pub job_cpu: u64,
    pub run_wall: u64,
    pub run_cpu: u64,
    pub steps: u64,
    pub host_calls: u64,
}

impl Times {
    /// Adds one line: observer, compile wall, compile CPU, job wall, job
    /// CPU, run wall, run CPU, steps, host calls, tab-separated.
    pub fn add_line(&mut self, line: &str) -> Result<(), String> {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 9 {
            return Err(format!("a time line of {} fields, not 9: `{line}`", fields.len()));
        }
        let n = |i: usize| -> Result<u64, String> {
            fields[i].parse().map_err(|_| format!("field {i} of `{line}` is not a number"))
        };
        self.jobs += 1;
        self.compiles += u64::from(n(1)? > 0);
        self.compile_wall += n(1)?;
        self.compile_cpu += n(2)?;
        self.job_wall += n(3)?;
        self.job_cpu += n(4)?;
        self.run_wall += n(5)?;
        self.run_cpu += n(6)?;
        self.steps += n(7)?;
        self.host_calls += n(8)?;
        Ok(())
    }

    /// The lines of every file in `dir`.
    pub fn read(dir: &Path) -> Result<Times, String> {
        let mut t = Times::default();
        let entries =
            fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        for e in entries {
            let path = e.map_err(|e| format!("{}: {e}", dir.display()))?.path();
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            for line in text.lines().filter(|l| !l.is_empty()) {
                t.add_line(line)?;
            }
        }
        Ok(t)
    }

    /// The summary lines: the compile once per worker, the run and the
    /// rest of the job (parse, digest, encode) per unit.
    #[allow(clippy::cast_precision_loss, reason = "a count of jobs, far below 2^52")]
    pub fn lines(&self) -> Vec<String> {
        let per = |ns: u64| if self.jobs == 0 { 0.0 } else { secs(ns) / self.jobs as f64 };
        let rest_wall = self.job_wall.saturating_sub(self.run_wall);
        let rest_cpu = self.job_cpu.saturating_sub(self.run_cpu);
        vec![
            format!(
                "transform compile: {} time(s), wall {:.2}s, cpu {:.2}s ({:.3}s per compile)",
                self.compiles,
                secs(self.compile_wall),
                secs(self.compile_cpu),
                if self.compiles == 0 {
                    0.0
                } else {
                    secs(self.compile_wall) / self.compiles as f64
                }
            ),
            format!(
                "transform run: {} unit(s), wall {:.2}s, cpu {:.2}s; per unit wall {:.4}s, cpu \
                 {:.4}s; steps {}, host calls {}",
                self.jobs,
                secs(self.run_wall),
                secs(self.run_cpu),
                per(self.run_wall),
                per(self.run_cpu),
                self.steps,
                self.host_calls
            ),
            format!(
                "parse and digest (the job less compile and run): wall {:.2}s, cpu {:.2}s; per \
                 unit wall {:.4}s, cpu {:.4}s",
                secs(rest_wall.saturating_sub(self.compile_wall)),
                secs(rest_cpu.saturating_sub(self.compile_cpu)),
                per(rest_wall.saturating_sub(self.compile_wall)),
                per(rest_cpu.saturating_sub(self.compile_cpu))
            ),
        ]
    }

    fn json(&self) -> Value {
        obj(vec![
            ("jobs", u64_val(self.jobs)),
            ("compiles", u64_val(self.compiles)),
            ("compile_wall_s", Value::Float(secs(self.compile_wall))),
            ("compile_cpu_s", Value::Float(secs(self.compile_cpu))),
            ("job_wall_s", Value::Float(secs(self.job_wall))),
            ("job_cpu_s", Value::Float(secs(self.job_cpu))),
            ("run_wall_s", Value::Float(secs(self.run_wall))),
            ("run_cpu_s", Value::Float(secs(self.run_cpu))),
            ("steps", u64_val(self.steps)),
            ("host_calls", u64_val(self.host_calls)),
        ])
    }
}

/// What the edit set says: claims joined, edits, refusals by cause,
/// reports by severity, and the counters of `api.*`.
fn set_lines(set: &EditSet) -> Vec<String> {
    let mut lines = vec![format!(
        "edit set: {} edit(s) in {} file(s), {} group(s); kept {}, unresolved {}",
        set.edits.len(),
        set.edits.iter().map(|e| e.file).collect::<BTreeSet<_>>().len(),
        set.groups.len(),
        set.kept.len(),
        set.unresolved.len()
    )];
    let mut causes: BTreeMap<&str, u64> = BTreeMap::new();
    for r in &set.refusals {
        *causes.entry(r.cause.name()).or_default() += 1;
    }
    for (cause, n) in &causes {
        lines.push(format!("refused {cause} {n}"));
    }
    for r in set.refusals.iter().filter(|r| r.cause != Cause::WithGroup).take(20) {
        let path = r
            .file
            .and_then(|f| set.files.get(usize::try_from(f).ok()?))
            .map_or_else(String::new, |f| String::from_utf8_lossy(&f.path).into_owned());
        lines.push(format!(
            "  refused {} {}:{}-{} {} ({} observer(s))",
            r.cause.name(),
            path,
            r.lo,
            r.hi,
            r.display.as_deref().unwrap_or(""),
            r.observers
        ));
    }
    let mut reports: BTreeMap<String, u64> = BTreeMap::new();
    for r in &set.reports {
        *reports.entry(format!("{:?}", r.report.severity).to_lowercase()).or_default() += 1;
    }
    for (severity, n) in &reports {
        lines.push(format!("reports {severity} {n}"));
    }
    for r in set.reports.iter().take(20) {
        lines.push(format!("  report: {}", String::from_utf8_lossy(&r.report.message)));
    }
    for c in set.counters.iter().filter(|c| c.name.starts_with("api.")) {
        lines.push(format!("counter {} {}", c.name, c.value));
    }
    lines
}

/// The baseline: its binaries and extra closure targets, from the cache of
/// `corpus target run` or built here; and whether it is clean.
struct Baseline {
    bins: Vec<BaselineBin>,
    extras: Vec<BaselineExtra>,
    clean: bool,
    source: &'static str,
}

/// The run's selection: the database of its units and, when one was
/// found or built, the baseline.
struct Selection {
    database: Vec<u8>,
    baseline: Option<Baseline>,
}

/// The selection of `t`: the whole database (or its `only` slice) for a
/// target with no tests; else the closures of its tests and closure
/// targets, from the baseline cache when it has them (or built, with
/// `--build`; or from a scratch configure), less the excluded units.
fn select(
    repo: &Path,
    o: &Options,
    t: &Target,
    crun: &Run<'_>,
    base: &Side,
    env: &Env,
    out: &mut dyn Write,
) -> Result<Selection, String> {
    let shared = &crun.shared;
    let row = crun.corpus;
    let db = fs::read(shared.database())
        .map_err(|e| format!("cannot read {}: {e}", shared.database().display()))?;
    if t.tests.is_empty() {
        let database =
            if t.only.is_empty() { db } else { targets::filter_database_paths(&db, &t.only)? };
        return Ok(Selection { database, baseline: None });
    }
    let key = target_tests::baseline_key(repo, row, &crun.tools, shared, base, t, &crun.path)?;
    let ro = RunOptions {
        target: t.name.clone(),
        baseline_root: std::env::var_os("SLIP_BUILD_ROOT")
            .filter(|v| !v.is_empty())
            .map(|r| PathBuf::from(r).join("baseline")),
        ..RunOptions::default()
    };
    let croot = target_tests::cache_root(repo, &ro, env).join(&row.name);
    let cached = match &key {
        Some(k) if !o.fresh_baseline => {
            cache_lookup_with_extras(&croot, k, &t.tests, &t.closure_targets).ok().flatten()
        }
        _ => None,
    };
    let baseline = match cached {
        Some((bins, extras)) => {
            say(out, &format!("baseline: reused from the cache under {}", croot.display()));
            Baseline { bins, extras, clean: true, source: "cached" }
        }
        None if o.build => {
            say(out, &format!("baseline: copying {} (read-only)", shared.src.display()));
            crun.copy(base)?;
            crun.seal(base)?;
            let model = crun.configure(base)?;
            let bl = base.layout();
            let src_dir = bl.source_dir(row);
            let cls = closures(&model, &bl.build, &src_dir, &bl.src, &t.tests)?;
            let exs = extra_closures(&model, &src_dir, &bl.src, &t.closure_targets)?;
            let links = t
                .closure_targets
                .iter()
                .map(|name| corpus::closure::static_link_spec(&model, name, &t.tests))
                .collect::<Result<Vec<_>, _>>()?;
            let built = target_tests::build_baseline(crun, base, &cls, &exs, &links, out)?;
            let clean = built.bins.iter().all(|(b, r)| baseline_clean(b, r))
                && built.extras.iter().all(|b| b.ok);
            let bins = target_tests::baseline_bins(&cls, &built.bins);
            let extras = target_tests::baseline_extras(&exs, &built.extras);
            if let Some(Ok(dir)) =
                target_tests::store_clean_with_extras(&croot, key.as_ref(), clean, &bins, &extras)
            {
                say(out, &format!("baseline: cached as {}", dir.display()));
            }
            Baseline { bins, extras, clean, source: "built" }
        }
        None => {
            // No baseline is wanted: the closures of a scratch configure.
            let scratch = crun.work.join("closure");
            let sel = targets::closure_selection(t, row, shared, &scratch, env, out)?;
            if !o.keep {
                slip_run::remove_tree(&crun.work, &scratch)?;
            }
            say(
                out,
                &format!(
                    "closure: {} unit(s), {} excluded, {} without a database entry",
                    sel.units.len(),
                    t.excluded.len(),
                    sel.missing.len()
                ),
            );
            return Ok(Selection { database: sel.database, baseline: None });
        }
    };
    let mut selected: BTreeSet<String> = BTreeSet::new();
    for b in &baseline.bins {
        selected.extend(b.closure.units.iter().cloned());
    }
    for x in &baseline.extras {
        selected.extend(x.closure.units.iter().cloned());
    }
    for x in &t.excluded {
        selected.remove(&x.subject);
    }
    let (database, missing) = targets::filter_database(&db, &shared.src, &selected)?;
    say(
        out,
        &format!(
            "closure: {} unit(s), {} excluded, {} without a database entry",
            selected.len(),
            t.excluded.len(),
            missing.len()
        ),
    );
    Ok(Selection { database, baseline: Some(baseline) })
}

/// The stages of §10.1 over the selection: plan, map with the transform,
/// reduce, check (the overlay, verify and the candidate patch). Returns
/// the candidate when there is one, the result line of `check`, and the
/// result document's fields.
struct Staged {
    /// The candidate patch (`--candidate-patch`), whatever the state.
    patch: Option<PathBuf>,
    /// The `state` line of `check`.
    state: String,
    /// Whether the result is accepted (`spec/verify.md` §7.4), as the
    /// candidate line says.
    accepted: bool,
    fields: Vec<(&'static str, Value)>,
}

/// Runs them over the sources in `src`: the corpus's own, or a copy of them
/// (then `database` names the copy, and every directory of the ownership
/// under the corpus's sources is the copy's), with their files in `work`.
#[allow(clippy::too_many_arguments, reason = "the target, the run and where it reads and writes")]
#[allow(clippy::too_many_lines, reason = "the stages, one after another")]
fn stages(
    repo: &Path,
    o: &Options,
    t: &Target,
    crun: &Run<'_>,
    (src, database): (&Path, &[u8]),
    work: &Path,
    env: &Env,
    out: &mut dyn Write,
) -> Result<Staged, String> {
    let shared = &crun.shared;
    let time = &crun.tools.time;
    let slip = env.find_slip(repo, o.slip.as_deref())?;
    let transform =
        fs::canonicalize(&o.transform).map_err(|e| format!("{}: {e}", o.transform.display()))?;
    let db_path = work.join("compile_commands.json");
    fs::write(&db_path, database)
        .map_err(|e| format!("cannot write {}: {e}", db_path.display()))?;
    rename::check_database(&db_path)?;
    let store = work.join("store");
    let times = work.join("times");
    for d in [&store, &times] {
        if d.exists() {
            slip_run::remove_tree(work, d)?;
        }
    }
    fs::create_dir_all(&times).map_err(|e| format!("cannot create {}: {e}", times.display()))?;
    let mopts = targets::migrate_options(repo, t, &RunOptions::default());
    let (owned, readonly, rebuilt) = migrate::resolve_ownership(&t.corpus, shared, &mopts)?;
    let moved = |paths: Vec<PathBuf>| -> Vec<PathBuf> {
        let one = |p: PathBuf| p.strip_prefix(&shared.src).map(|rest| src.join(rest)).unwrap_or(p);
        paths.into_iter().map(one).collect()
    };
    let (owned, readonly, rebuilt) = (moved(owned), moved(readonly), moved(rebuilt));
    let os = |s: &str| OsString::from(s);
    let arg = |p: &Path| p.as_os_str().to_owned();

    let plan = slip_stage(
        time,
        &slip,
        "plan",
        &[os("plan"), os("--db"), arg(&db_path), os("--store"), arg(&store)],
        &[],
        work,
        &[0],
        out,
    )?;
    let plan_id = plan.id("plan")?;

    let mut args = vec![
        os("map"),
        os("--plan"),
        os(&plan_id),
        os("--transform"),
        arg(&transform),
        os("--store"),
        arg(&store),
        os("--worker-jobs"),
        os(&o.worker_jobs.unwrap_or(DEFAULT_WORKER_JOBS).to_string()),
    ];
    for a in &o.transform_args {
        args.extend([os("--transform-arg"), os(a)]);
    }
    for (flag, paths) in [("--owned", &owned), ("--readonly", &readonly), ("--rebuilt", &rebuilt)] {
        for p in paths {
            args.extend([os(flag), arg(p)]);
        }
    }
    if let Some(j) = o.jobs {
        args.extend([os("-j"), os(&j.to_string())]);
    }
    let map = slip_stage(time, &slip, "map", &args, &[(TIMES_ENV, &times)], work, &[0, 1], out)?;
    let round = map.value("round").ok_or("slip map printed no `round` line")?.to_owned();

    let reduce = slip_stage(
        time,
        &slip,
        "reduce",
        &[
            os("reduce"),
            os("--plan"),
            os(&plan_id),
            os("--round"),
            os(&round),
            os("--store"),
            arg(&store),
        ],
        &[],
        work,
        &[0, 1],
        out,
    )?;
    let edits = reduce.id("edits")?;
    let set_file = store.join("edits").join(format!("{edits}.edts"));
    let set = EditSet::from_bytes(
        &fs::read(&set_file).map_err(|e| format!("cannot read {}: {e}", set_file.display()))?,
    )
    .map_err(|e| format!("{}: {e}", set_file.display()))?;
    for line in set_lines(&set) {
        say(out, &line);
    }

    let candidate_file = work.join("candidate.patch");
    let _ = fs::remove_file(&candidate_file);
    let mut args = vec![
        os("check"),
        os("--plan"),
        os(&plan_id),
        os("--round"),
        os(&round),
        os("--edits"),
        os(&edits),
        os("--store"),
        arg(&store),
    ];
    if set.has_edits() {
        args.extend([os("--candidate-patch"), arg(&candidate_file), os("--relative-to"), arg(src)]);
    }
    let check = slip_stage(time, &slip, "check", &args, &[], work, &[0, 1], out)?;
    let state = check.value("state").unwrap_or("?").to_owned();
    let verify = check.value("verify:").unwrap_or("").to_owned();
    let written = candidate::accepted_in(&check.stdout);
    let accepted = written.unwrap_or_else(|| rename::accepted_name(&state));
    let result_id = check.value("result").ok_or("slip check printed no `result` line")?;
    let (_, result) = crate::transform::run::read_result(&store, result_id)?;
    let residue = residue_counts(
        result.residue.iter().map(|r| r.category),
        set.refusals.len() as u64,
        result.tally.failed_runs,
        result.tally.error_reports,
    );
    say(out, &residue_line(&residue));

    let t_sum = Times::read(&times)?;
    for line in t_sum.lines() {
        say(out, &line);
    }

    let patch_file = (written.is_some() && candidate_file.is_file()).then(|| {
        say(out, &format!("patch {}", candidate_file.display()));
        candidate_file
    });
    let api = obj(set
        .counters
        .iter()
        .filter(|c| c.name.starts_with("api."))
        .map(|c| (c.name.as_str(), u64_val(c.value)))
        .collect());
    let mut causes: BTreeMap<&str, u64> = BTreeMap::new();
    for r in &set.refusals {
        *causes.entry(r.cause.name()).or_default() += 1;
    }
    let of_stages = |f: &dyn Fn(&Stage) -> Value| {
        obj([("plan", &plan), ("map", &map), ("reduce", &reduce), ("check", &check)]
            .map(|(k, s)| (k, f(s)))
            .to_vec())
    };
    let fields = vec![
        ("plan", Value::Str(plan_id)),
        ("round", Value::Str(round)),
        ("edits", Value::Str(edits)),
        ("result", Value::Str(result_id.to_owned())),
        ("edit_count", u64_val(set.edits.len() as u64)),
        ("reports", u64_val(set.reports.len() as u64)),
        ("refused", obj(causes.iter().map(|(k, v)| (*k, u64_val(*v))).collect())),
        ("counters", api),
        ("state", Value::Str(state.clone())),
        ("accepted", Value::Bool(accepted)),
        ("residue", obj(residue.iter().map(|(k, v)| (*k, u64_val(*v))).collect())),
        ("verify", Value::Str(verify)),
        ("times", t_sum.json()),
        ("stage_wall_s", of_stages(&|s| Value::Float(secs(s.wall_ns)))),
        ("stage_cpu_s", of_stages(&|s| s.usage.cpu_s.map_or(Value::Null, Value::Float))),
        ("stage_peak_rss_kb", of_stages(&|s| s.usage.max_rss_kb.map_or(Value::Null, u64_val))),
    ];
    Ok(Staged { patch: patch_file, state, accepted, fields })
}

/// What an accepted result may still leave undone, by category
/// (`spec/landed/edits/WP-092.md` §5): the residue entries of each category of
/// `spec/edits.md` §8.4 (`mention` too), the edit set's refusals, and the
/// failed runs and `error` reports. `corpus script` exits 0 for an
/// accepted run whatever these are, so it prints and writes them.
pub fn residue_counts(
    categories: impl IntoIterator<Item = Category>,
    refusals: u64,
    failed_runs: u64,
    error_reports: u64,
) -> Vec<(&'static str, u64)> {
    let mut by: Vec<(&'static str, u64)> = Category::ALL.iter().map(|c| (c.name(), 0)).collect();
    for c in categories {
        if let Some(n) = by.iter_mut().find(|(k, _)| *k == c.name()) {
            n.1 += 1;
        }
    }
    by.extend([
        ("refusals", refusals),
        ("failed_runs", failed_runs),
        ("error_reports", error_reports),
    ]);
    by
}

/// `residue: <category> <n>, ...` of [`residue_counts`], every category
/// named, 0 or not.
pub fn residue_line(counts: &[(&str, u64)]) -> String {
    let parts: Vec<String> = counts.iter().map(|(k, n)| format!("{k} {n}")).collect();
    format!("residue: {}", parts.join(", "))
}

/// The line of one binary or closure target built from the candidate of a
/// result in the check's `state`.
pub fn build_line(state: &str, name: &str, ok: bool, wall_ns: u64) -> String {
    format!(
        "transformed ({state} candidate): {name} build {} in {:.0}s",
        if ok { "ok" } else { "FAILED" },
        secs(wall_ns)
    )
}

/// The `--build` step: `build` (the candidate applied, built, run and
/// compared) is called when there is a clean baseline and a candidate,
/// whatever the check's `state` (`spec/edits.md` §8.6: the build and the
/// tests judge it); else a line says why nothing was built. `None` when
/// nothing was built.
fn build_step(
    state: &str,
    accepted: bool,
    baseline: Option<&Baseline>,
    patch: Option<&Path>,
    out: &mut dyn Write,
    build: impl FnOnce(&Baseline, &Path, &str, &mut dyn Write) -> Result<Built, String>,
) -> Result<Option<Built>, String> {
    match (baseline, patch) {
        (Some(b), Some(patch)) if b.clean => {
            let a = if accepted { "an accepted" } else { "a NOT accepted" };
            say(out, &format!("build of {a} {state} candidate"));
            build(b, patch, state, out).map(Some)
        }
        (Some(b), Some(_)) => {
            say(out, &format!("build: the baseline ({}) is not clean: not compared", b.source));
            Ok(None)
        }
        (Some(_), None) => {
            say(out, "build: no candidate patch: nothing to build");
            Ok(None)
        }
        (None, _) => {
            say(out, "build: the target has no tests: nothing to build");
            Ok(None)
        }
    }
}

/// What the `--build` step did: whether every binary and closure target
/// built; whether the tests passed (no test differs from the baseline and
/// every binary wrote its report), `not_run` when the build failed or the
/// target has no test binary; the result document's `build` field.
#[derive(Debug)]
pub struct Built {
    pub build: Ran,
    pub tests: Ran,
    pub rows: Value,
    /// The `--expected-diff` tests that differed (`<binary>:<Suite.Name>`).
    pub declared: BTreeSet<String>,
}

/// One binary's differences from the baseline, split by `expected`
/// (`--expected-diff`): `(declared, unlisted)`. A difference is declared
/// when `<binary>:<test>` is in `expected`; only an unlisted one fails the
/// tests (and so is `wrong` on an accepted result).
pub fn split_differences(
    binary: &str,
    differ: Vec<support_tests::Difference>,
    expected: &BTreeSet<String>,
) -> (Vec<support_tests::Difference>, Vec<support_tests::Difference>) {
    differ.into_iter().partition(|d| expected.contains(&format!("{binary}:{}", d.test)))
}

/// The `--expected-diff` tests that did not differ: printed, and written
/// as `expected_unused`; they fail nothing.
pub fn expected_unused(expected: &BTreeSet<String>, declared: &BTreeSet<String>) -> Vec<String> {
    expected.difference(declared).cloned().collect()
}

/// With `--build`: the patch applied to a copy of the corpus, the test
/// binaries and closure targets built and run, each test compared with
/// the baseline's two runs.
fn build_and_compare(
    crun: &Run<'_>,
    after: &Side,
    baseline: &Baseline,
    patch: &Path,
    state: &str,
    expected: &BTreeSet<String>,
    out: &mut dyn Write,
) -> Result<Built, String> {
    say(out, &format!("transformed: copying and applying {}", patch.display()));
    crun.copy(after)?;
    crun.apply(after, patch, 1, "the transform's patch")?;
    crun.seal(after)?;
    crun.configure(after)?;
    let layout = after.layout();
    let (mut built_ok, mut tests_ok) = (true, true);
    let mut rows = Vec::new();
    let mut declared_ids = BTreeSet::new();
    for b in &baseline.bins {
        let cl = &b.closure;
        say(out, &format!("transformed: building {}", cl.name));
        let built = crun.build(after, &cl.name, &cl.units)?;
        let mut row = vec![
            ("name", Value::Str(cl.name.clone())),
            ("state", Value::Str(state.to_owned())),
            ("built", Value::Bool(built.ok)),
            ("build_wall_s", Value::Float(secs(built.measured.wall_ns))),
            ("build_cpu_s", built.measured.usage.cpu_s.map_or(Value::Null, Value::Float)),
            ("failed_recipes", u64_val(built.failures.len() as u64)),
        ];
        let mut line = build_line(state, &cl.name, built.ok, built.measured.wall_ns);
        if built.ok {
            let r = crun.run_tests(after, &cl.name, &layout.build.join(&cl.binary), 1)?;
            let tests = r.tests.clone().unwrap_or_default();
            let failed = tests.values().filter(|o| **o == TestOutcome::Failed).count();
            let c = compare(&b.first, &b.second, &tests);
            let (declared, differ) = split_differences(&cl.name, c.differ, expected);
            line = format!(
                "{line}; run exit {:?}: {} tests, {} failed; vs baseline: identical {}, differ \
                 {}, declared {}, flaky {}",
                r.exit,
                tests.len(),
                failed,
                c.identical.len(),
                differ.len(),
                declared.len(),
                c.flakes.len()
            );
            tests_ok &= differ.is_empty() && r.tests.is_some();
            for (word, list) in [("differs", &differ), ("declared", &declared)] {
                for d in list.iter().take(40) {
                    say(
                        out,
                        &format!(
                            "  {word} {}:{}: baseline {:?}, transformed {:?}",
                            cl.name, d.test, d.baseline, d.migrated
                        ),
                    );
                }
            }
            declared_ids.extend(declared.iter().map(|d| format!("{}:{}", cl.name, d.test)));
            let names = |l: &[support_tests::Difference]| {
                Value::Array(l.iter().map(|d| Value::Str(d.test.clone())).collect())
            };
            row.extend([
                ("tests", u64_val(tests.len() as u64)),
                ("failed", u64_val(failed as u64)),
                ("identical", u64_val(c.identical.len() as u64)),
                ("differ", names(&differ)),
                ("declared", names(&declared)),
                ("flaky", u64_val(c.flakes.len() as u64)),
            ]);
        } else {
            built_ok = false;
            for (f, unit) in built.failures.iter().take(20) {
                say(
                    out,
                    &format!(
                        "  failed: {} {}",
                        unit.as_deref().unwrap_or(&f.target),
                        f.first_error.as_deref().unwrap_or("")
                    ),
                );
            }
        }
        say(out, &line);
        rows.push(obj(row));
    }
    for x in &baseline.extras {
        let cl = &x.closure;
        say(out, &format!("transformed: building {}", cl.name));
        let built = crun.build(after, &cl.name, &cl.units)?;
        say(out, &build_line(state, &cl.name, built.ok, built.measured.wall_ns));
        built_ok &= built.ok;
        rows.push(obj(vec![
            ("name", Value::Str(cl.name.clone())),
            ("state", Value::Str(state.to_owned())),
            ("built", Value::Bool(built.ok)),
            ("build_wall_s", Value::Float(secs(built.measured.wall_ns))),
            ("build_cpu_s", built.measured.usage.cpu_s.map_or(Value::Null, Value::Float)),
        ]));
    }
    let tests = if !built_ok || baseline.bins.is_empty() { Ran::NotRun } else { Ran::of(tests_ok) };
    Ok(Built { build: Ran::of(built_ok), tests, rows: Value::Array(rows), declared: declared_ids })
}

/// How a round trip ended (`spec/harness.md` §6.7.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundTrip {
    /// The run changed the sources, and the inverse run gave every byte
    /// back.
    Identical,
    /// The run changed nothing: there is nothing to give back, and an
    /// unchanged tree shows nothing.
    NothingApplied,
    /// The inverse run's result is not accepted.
    InverseNotAccepted,
    /// The sources that came back differ.
    Differs,
}

impl RoundTrip {
    /// The outcome of a run that changed `applied` paths of the copy, whose
    /// inverse is `accepted` or not and leaves `differ` paths that are not
    /// the source's.
    pub fn of(applied: u64, accepted: bool, differ: u64) -> RoundTrip {
        match (applied, accepted, differ) {
            (0, _, _) => RoundTrip::NothingApplied,
            (_, false, _) => RoundTrip::InverseNotAccepted,
            (_, true, 0) => RoundTrip::Identical,
            (_, true, _) => RoundTrip::Differs,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            RoundTrip::Identical => "identical",
            RoundTrip::NothingApplied => "nothing_applied",
            RoundTrip::InverseNotAccepted => "inverse_not_accepted",
            RoundTrip::Differs => "differs",
        }
    }
}

/// `database` with every path under `from` moved under `to`. A longer name
/// that only starts like `from` is another path and stays.
pub fn moved_database(database: &[u8], from: &Path, to: &Path) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(database).map_err(|e| format!("the database: {e}"))?;
    let (from, to) = (from.display().to_string(), to.display().to_string());
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(&from) {
        let (before, after) = (&rest[..at], &rest[at + from.len()..]);
        out.push_str(before);
        let whole = !after.starts_with(|c: char| c.is_alphanumeric() || "_-.+".contains(c));
        out.push_str(if whole { &to } else { &from });
        rest = after;
    }
    out.push_str(rest);
    Ok(out.into_bytes())
}

/// Runs the round trip of a run whose candidate is `patch`: the outcome and
/// the result document's `round_trip`.
#[allow(clippy::too_many_arguments, reason = "the target, the run and the copy")]
fn round_trip(
    repo: &Path,
    o: &Options,
    t: &Target,
    crun: &Run<'_>,
    image: &Side,
    database: &[u8],
    patch: Option<&Path>,
    env: &Env,
    out: &mut dyn Write,
) -> Result<(RoundTrip, Value), String> {
    let (src, copy) = (&crun.shared.src, image.layout().src);
    let compare = || rename::tree_differences(src, &copy, Some(".git"), 20);
    let mut inverse = None;
    let (mut applied, mut differ) = (0, 0);
    if let Some(patch) = patch {
        say(out, &format!("round trip: copying and applying {}", patch.display()));
        crun.copy(image)?;
        crun.apply(image, patch, 1, "the transform's patch")?;
        applied = compare()?.0;
        let work = crun.work.join("inverse");
        slip_run::remove_tree(&crun.work, &work)?;
        fs::create_dir_all(&work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
        let o = Options { transform_args: o.round_trip.clone(), ..o.clone() };
        let database = moved_database(database, src, &copy)?;
        let staged = stages(repo, &o, t, crun, (&copy, &database), &work, env, out)?;
        if let Some(back) = &staged.patch {
            crun.apply(image, back, 2, "the inverse's patch")?;
        }
        let (n, lines) = compare()?;
        for l in &lines {
            say(out, &format!("  {l}"));
        }
        differ = n;
        inverse = Some(staged);
    }
    let accepted = inverse.as_ref().is_some_and(|s| s.accepted);
    let outcome = RoundTrip::of(applied, accepted, differ);
    say(
        out,
        &format!(
            "round trip: {} path(s) changed, the inverse is {}, {differ} differ: {}",
            applied,
            if accepted { "accepted" } else { "NOT accepted" },
            outcome.name()
        ),
    );
    let doc = obj(vec![
        ("outcome", Value::Str(outcome.name().to_owned())),
        ("args", Value::Array(o.round_trip.iter().cloned().map(Value::Str).collect())),
        ("applied", u64_val(applied)),
        ("inverse_state", inverse.map_or(Value::Null, |s| Value::Str(s.state))),
        ("differ", u64_val(differ)),
    ]);
    Ok((outcome, doc))
}

/// Runs `corpus script`; returns whether the result is accepted and, with
/// `--build`, its candidate built and ran with no test that differs from
/// the baseline. With `--build` the run is counted ([`candidate::Judged`]).
/// With `--round-trip` the inverse run must also give the sources back.
#[allow(clippy::too_many_lines, reason = "the selection, the stages and the build in order")]
pub fn run(
    repo: &Path,
    o: &Options,
    env: &Env,
    out: &mut (dyn Write + Send),
) -> Result<bool, Failure> {
    let targets = targets::load(repo).map_err(Failure::Error)?;
    let t: &Target = targets::find(&targets, &o.target).map_err(Failure::Usage)?;
    let corpora = rows::load(repo).map_err(Failure::Error)?;
    let row = rows::find(&corpora, &t.corpus).map_err(Failure::Error)?;
    let root = corpus::corpus_root(repo, env.corpus_dir.as_deref()).map_err(Failure::Error)?;
    let shared = Layout::new(&root, &row.name);
    if !shared.src.is_dir() || !shared.database().is_file() {
        return Err(Failure::Error(format!(
            "{} is not fetched and configured: run `cargo xtask corpus configure {}`",
            shared.dir.display(),
            row.name
        )));
    }
    if !o.transform.is_file() {
        return Err(Failure::Usage(format!("{}: not a file", o.transform.display())));
    }
    for d in &o.expected_diff {
        let binary = d.split_once(':').map(|(b, _)| b);
        if !binary.is_some_and(|b| t.tests.iter().any(|x| x == b)) {
            return Err(Failure::Usage(format!(
                "--expected-diff `{d}`: `{}` is not a test binary of `{}`",
                binary.unwrap_or(d),
                t.name
            )));
        }
    }
    let search_path = env.path.clone().unwrap_or_default();
    let work = match &o.work {
        Some(w) => w.clone(),
        None => env
            .target_dir
            .as_deref()
            .filter(|v| !v.is_empty())
            .map_or_else(|| repo.join("target"), PathBuf::from)
            .join("corpus-script")
            .join(&t.name),
    };
    fs::create_dir_all(&work)
        .map_err(|e| Failure::Error(format!("cannot create {}: {e}", work.display())))?;
    let total = Instant::now();
    let tools = Tools::find(row, Some(&search_path)).map_err(Failure::Error)?;
    let jobs =
        Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref()).map_err(Failure::Error)?;
    let crun = Run {
        corpus: row,
        shared,
        tools,
        jobs,
        path: search_path,
        work: work.clone(),
        test_timeout: o.test_timeout.unwrap_or(support_tests::DEFAULT_TEST_TIMEOUT),
    };
    let base = Side { dir: work.join("baseline") };
    let after = Side { dir: work.join("transformed") };
    let image = Side { dir: work.join("image") };
    let mut reaper = Reaper {
        chmod: crun.tools.chmod.clone(),
        sides: vec![base.clone(), after.clone(), image.clone()],
        kept: None,
        keep: o.keep,
        done: false,
    };
    let out = Mutex::new(out);
    let mut lines = Lines { out: &out, buf: Vec::new() };
    let out: &mut dyn Write = &mut lines;

    let sel = select(repo, o, t, &crun, &base, env, out).map_err(Failure::Error)?;
    let staged = stages(repo, o, t, &crun, (&crun.shared.src, &sel.database), &work, env, out)
        .map_err(Failure::Error)?;
    let mut fields = vec![
        ("target", Value::Str(t.name.clone())),
        ("transform", Value::Str(o.transform.display().to_string())),
        (
            "transform_args",
            Value::Array(o.transform_args.iter().cloned().map(Value::Str).collect()),
        ),
    ];
    fields.extend(staged.fields.iter().cloned());
    let mut ran = None;
    if o.build {
        let built = build_step(
            &staged.state,
            staged.accepted,
            sel.baseline.as_ref(),
            staged.patch.as_deref(),
            out,
            |b, patch, state, out| {
                build_and_compare(&crun, &after, b, patch, state, &o.expected_diff, out)
            },
        )
        .map_err(Failure::Error)?;
        let (b, t) = built.as_ref().map_or((Ran::NotRun, Ran::NotRun), |b| (b.build, b.tests));
        say(out, &candidate::line(staged.accepted, &staged.state, b, t));
        fields.push(("candidate", candidate::json(staged.accepted, b, t)));
        ran = Some((b, t));
        let strings = |l: Vec<String>| Value::Array(l.into_iter().map(Value::Str).collect());
        fields.push(("expected_diff", strings(o.expected_diff.iter().cloned().collect())));
        if let Some(built) = built {
            let unused = expected_unused(&o.expected_diff, &built.declared);
            for u in &unused {
                say(out, &format!("expected difference that did not differ: {u}"));
            }
            fields.push(("expected_unused", strings(unused)));
            fields.push(("build", built.rows));
        }
    }
    let mut back = None;
    if !o.round_trip.is_empty() {
        let patch = staged.patch.as_deref();
        let (outcome, doc) = round_trip(repo, o, t, &crun, &image, &sel.database, patch, env, out)
            .map_err(Failure::Error)?;
        fields.push(("round_trip", doc));
        back = Some(outcome);
    }
    fields.push(("wall_s", Value::Float(secs(elapsed_ns(total)))));
    let doc = obj(fields);
    let result = work.join("script.json");
    let text = json::write_pretty(&doc)
        .map_err(|e| Failure::Error(format!("cannot serialize the result: {e}")))?;
    fs::write(&result, text)
        .map_err(|e| Failure::Error(format!("cannot write {}: {e}", result.display())))?;
    say(out, &format!("result {}", result.display()));
    reaper.reap().map_err(Failure::Error)?;
    Ok(passes(staged.accepted, ran) && back.is_none_or(|b| b == RoundTrip::Identical))
}

/// The exit status of `corpus script` (`spec/landed/edits/WP-092.md` §5):
/// 0 when the result is accepted (strictly or by outcome) and, with
/// `--build` (`ran` is the build and the tests), its candidate is
/// [`Judged::Right`]. An accepted candidate not built, or built with no
/// test run, is not right: it exits 1.
fn passes(accepted: bool, ran: Option<(Ran, Ran)>) -> bool {
    accepted && ran.is_none_or(|(b, t)| Judged::of(accepted, b, t) == Some(Judged::Right))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `spec/harness.md` §6.7.4: a trip that applied nothing is not a
    /// round trip, whatever came back; a difference beats nothing.
    #[test]
    fn wp592_the_round_trip_outcomes() {
        assert_eq!(RoundTrip::of(3, true, 0), RoundTrip::Identical);
        assert_eq!(RoundTrip::of(0, true, 0), RoundTrip::NothingApplied);
        assert_eq!(RoundTrip::of(0, false, 0), RoundTrip::NothingApplied);
        assert_eq!(RoundTrip::of(3, false, 0), RoundTrip::InverseNotAccepted);
        assert_eq!(RoundTrip::of(3, false, 3), RoundTrip::InverseNotAccepted);
        assert_eq!(RoundTrip::of(3, true, 1), RoundTrip::Differs);
    }

    /// `spec/harness.md` §6.7.4: the inverse reads the copy; a directory
    /// beside the sources whose name starts like theirs is not moved.
    #[test]
    fn wp592_the_database_of_the_copy() {
        let db = r#"[{"directory":"/c/build","file":"/c/src/a.cpp","command":"cc -I/c/src -I/c/src-gen -I/c/src/include -DX=\"/c/src\" /c/srcs/b"}]"#;
        let moved =
            moved_database(db.as_bytes(), Path::new("/c/src"), Path::new("/w/image/src")).unwrap();
        assert_eq!(
            String::from_utf8(moved).unwrap(),
            r#"[{"directory":"/c/build","file":"/w/image/src/a.cpp","command":"cc -I/w/image/src -I/c/src-gen -I/w/image/src/include -DX=\"/w/image/src\" /c/srcs/b"}]"#
        );
    }

    #[test]
    fn the_arguments() {
        let a = |v: &[&str]| parse_args(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        let o =
            a(&["support", "--transform", "t.cpp", "--transform-arg", "-DX=1", "--build"]).unwrap();
        assert_eq!(o.target, "support");
        assert_eq!(o.transform, PathBuf::from("t.cpp"));
        assert_eq!(o.transform_args, ["-DX=1"]);
        assert!(o.build && !o.keep && o.round_trip.is_empty());
        let o = a(&["s", "--transform", "t", "--round-trip", "-DA=1", "--round-trip", "-DB=2"]);
        assert_eq!(o.unwrap().round_trip, ["-DA=1", "-DB=2"]);
        assert!(a(&["support"]).unwrap_err().contains("--transform"));
        assert!(a(&["--transform", "t.cpp"]).unwrap_err().contains("missing target"));
        assert!(a(&["s", "--transform", "a", "--transform", "b"]).unwrap_err().contains("twice"));
        assert!(a(&["s", "--transform", "a", "-j", "0"]).unwrap_err().contains("positive"));
        let e = a(&["s", "--transform", "a", "--build", "--build-unverified"]).unwrap_err();
        assert!(e.contains("unknown option --build-unverified"), "{e}");
        let o =
            a(&["s", "--transform", "a", "--expected-diff", "T:S.A", "--expected-diff", "T:S.B"])
                .unwrap();
        assert_eq!(o.expected_diff.iter().collect::<Vec<_>>(), ["T:S.A", "T:S.B"]);
        for bad in ["S.A", ":S.A", "T:"] {
            let e = a(&["s", "--transform", "a", "--expected-diff", bad]).unwrap_err();
            assert!(e.contains("is not `<binary>:<Suite.Name>`"), "{e}");
        }
        let e =
            a(&["s", "--transform", "a", "--expected-diff", "T:S.A", "--expected-diff", "T:S.A"])
                .unwrap_err();
        assert!(e.contains("given twice"), "{e}");
    }

    fn difference(test: &str) -> support_tests::Difference {
        support_tests::Difference {
            test: test.to_owned(),
            baseline: Some(TestOutcome::Passed),
            migrated: Some(TestOutcome::Failed),
        }
    }

    /// WP-291 (`spec/landed/edits/WP-092.md` §5): an argument swap the
    /// transform declares changes four tests by design. Accepted (Rule S),
    /// with those four named by `--expected-diff`, the candidate is right;
    /// one more difference, or a declared name of another binary, is
    /// `wrong`. Unlisted, the four are `wrong` too: the list is the only
    /// way a difference is declared.
    #[test]
    fn a_declared_difference_is_not_wrong_and_any_other_is() {
        let by_design = [
            "Error.CheckJoinErrors",
            "Error.ErrorMessage",
            "Error.FileErrorTest",
            "Error.SubtypeStringErrorTest",
        ];
        let expected: BTreeSet<String> =
            by_design.iter().map(|t| format!("SupportTests:{t}")).collect();
        let judge = |binary: &str, tests: &[&str], expected: &BTreeSet<String>| {
            let (declared, unlisted) =
                split_differences(binary, tests.iter().map(|t| difference(t)).collect(), expected);
            let judged = Judged::of(true, Ran::Passed, Ran::of(unlisted.is_empty()));
            (declared.len(), unlisted.len(), judged)
        };
        assert_eq!(judge("SupportTests", &by_design, &expected), (4, 0, Some(Judged::Right)));
        let mut more = by_design.to_vec();
        more.push("Error.Other");
        assert_eq!(judge("SupportTests", &more, &expected), (4, 1, Some(Judged::Wrong)));
        assert_eq!(judge("IRTests", &by_design, &expected), (0, 4, Some(Judged::Wrong)));
        assert_eq!(
            judge("SupportTests", &by_design, &BTreeSet::new()),
            (0, 4, Some(Judged::Wrong))
        );
        // Not accepted, only declared differences: a false refusal.
        assert_eq!(Judged::of(false, Ran::Passed, Ran::of(true)), Some(Judged::FalseRefusal));
        // A listed test that did not differ fails nothing; it is named.
        let declared: BTreeSet<String> = expected.iter().take(3).cloned().collect();
        assert_eq!(
            expected_unused(&expected, &declared),
            ["SupportTests:Error.SubtypeStringErrorTest"]
        );
    }

    /// `--build` with the check's `state`, a clean baseline and a patch:
    /// the lines printed and whether the build ran.
    fn build_with(state: &str, accepted: bool) -> (String, bool) {
        let baseline =
            Baseline { bins: Vec::new(), extras: Vec::new(), clean: true, source: "cached" };
        let mut out = Vec::new();
        let mut called = false;
        let built = build_step(
            state,
            accepted,
            Some(&baseline),
            Some(Path::new("candidate.patch")),
            &mut out,
            |_, _, state, out| {
                called = true;
                say(out, &build_line(state, "SupportTests", true, 2_000_000_000));
                Ok(Built {
                    build: Ran::Passed,
                    tests: Ran::Passed,
                    rows: Value::Array(Vec::new()),
                    declared: BTreeSet::new(),
                })
            },
        )
        .unwrap();
        assert_eq!(built.is_some(), called);
        (String::from_utf8(out).unwrap(), called)
    }

    /// `spec/landed/edits/WP-092.md` §5: an accepted run exits 0 whatever it left
    /// undone, so the line and `script.json` name every category of it,
    /// each counted apart, 0 or not.
    #[test]
    fn the_residue_is_counted_by_category() {
        let c = residue_counts(
            [Category::NotPlanned, Category::Mention, Category::NotPlanned, Category::Dependent],
            3,
            1,
            2,
        );
        assert_eq!(
            residue_line(&c),
            "residue: dependent 1, not_compiled 0, not_planned 2, mention 1, refusals 3, \
             failed_runs 1, error_reports 2"
        );
        assert_eq!(
            residue_line(&residue_counts([], 0, 0, 0)),
            "residue: dependent 0, not_compiled 0, not_planned 0, mention 0, refusals 0, \
             failed_runs 0, error_reports 0"
        );
    }

    /// The exit guard: with `--build` an accepted result exits 0 only when
    /// its candidate built and its tests ran and passed; one not built or
    /// built untested exits 1, as does any result not accepted.
    #[test]
    fn an_accepted_candidate_not_built_or_untested_exits_1() {
        use Ran::{Failed, NotRun, Passed};
        assert!(passes(true, None));
        assert!(passes(true, Some((Passed, Passed))));
        assert!(!passes(true, Some((NotRun, NotRun))), "not built");
        assert!(!passes(true, Some((Passed, NotRun))), "built untested");
        assert!(!passes(true, Some((Passed, Failed))));
        assert!(!passes(true, Some((Failed, NotRun))));
        assert!(!passes(false, None));
        assert!(!passes(false, Some((Passed, Passed))), "a false refusal still exits 1");
    }

    /// `spec/edits.md` §8.6: with `--build` the candidate is built whatever
    /// the check's state, accepted or not, and every line names the state
    /// and whether it is accepted.
    #[test]
    fn every_candidate_is_built_and_names_its_state() {
        let (lines, called) = build_with("not_verified", false);
        assert!(called, "{lines}");
        assert_eq!(
            lines,
            "build of a NOT accepted not_verified candidate\ntransformed (not_verified \
             candidate): SupportTests build ok in 2s\n"
        );
        let (lines, called) = build_with("verified_with_residue", true);
        assert!(called, "{lines}");
        assert!(lines.starts_with("build of an accepted verified_with_residue candidate\n"));
        let (lines, called) = build_with("verified", true);
        assert!(called, "{lines}");
        assert!(lines.contains("transformed (verified candidate): SupportTests build ok"));
    }

    #[test]
    fn the_time_lines() {
        let mut t = Times::default();
        t.add_line(&format!("{}\t100\t90\t1000\t900\t300\t250\t5\t2", "a".repeat(64))).unwrap();
        t.add_line(&format!("{}\t0\t0\t800\t700\t200\t150\t7\t3", "b".repeat(64))).unwrap();
        assert_eq!((t.jobs, t.compiles, t.steps, t.host_calls), (2, 1, 12, 5));
        assert_eq!((t.job_wall, t.run_wall, t.compile_wall), (1800, 500, 100));
        assert!(t.add_line("x\t1").unwrap_err().contains("not 9"));
        assert!(t.lines()[0].starts_with("transform compile: 1 time(s)"));
    }
}
