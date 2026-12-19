//! `cargo xtask corpus script`: a constexpr transform (`spec/api.md`) run
//! over a registry target through the stages of `spec/edits.md` §10.1, the
//! experiment of `docs/wp/WP-092.md` and `docs/wp/WP-093.md`.
//!
//! Modeled on `corpus rename` (§6.5): the target's selection (the link
//! closures of its tests, as `corpus target run` selects them) is planned,
//! `slip map --transform` runs the transform once per observer, `slip
//! reduce` joins the claims, `slip check` applies them to the overlay and
//! verifies, and `slip apply --patch` writes the patch. With `--build` the
//! patch of a set the check verified is applied to a copy of the corpus,
//! the target's test binaries and closure targets are built with clang and
//! run, and each test is compared with the baseline of `corpus target run`
//! (its cache, or built here). A set in any other state is built only with
//! `--build-unverified`, which also asks `apply` for the patch of a set
//! that is not verified (`--allow-unverified`), and every build line names
//! the check's state.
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

use crate::corpus::build_env::Jobserver;
use crate::corpus::migrate::{self, Env, Failure};
use crate::corpus::support_tests::{
    self, Lines, Reaper, Run, Side, TestOutcome, Tools, baseline_clean, compare, obj, secs, u64_val,
};
use crate::corpus::target_tests::{
    self, BaselineBin, BaselineExtra, cache_lookup_with_extras, closures, extra_closures,
};
use crate::corpus::targets::{self, RunOptions, Target};
use crate::corpus::{self, Layout, rename, rows};
use crate::slip_run;

pub const USAGE: &str = "\
usage: cargo xtask corpus script <target> --transform <file.cpp> [--transform-arg <option>]...
               [--build [--build-unverified]] [--keep] [-j <n>] [--worker-jobs <n>] [--slip <path>]
               [--test-timeout <seconds>] [--fresh-baseline] [--work <dir>]";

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
    pub build: bool,
    /// `--build-unverified`: with `--build`, build a patch whose set the
    /// check did not verify too.
    pub build_unverified: bool,
    pub keep: bool,
    pub jobs: Option<usize>,
    pub worker_jobs: Option<usize>,
    pub slip: Option<PathBuf>,
    pub test_timeout: Option<Duration>,
    pub fresh_baseline: bool,
    pub work: Option<PathBuf>,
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
            "--build" if !o.build => o.build = true,
            "--build-unverified" if !o.build_unverified => o.build_unverified = true,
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
            "--transform" | "--build" | "--build-unverified" | "--keep" | "--fresh-baseline"
            | "-j" | "--worker-jobs" | "--slip" | "--work" | "--test-timeout" => {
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
    if o.build_unverified && !o.build {
        return Err("--build-unverified needs --build".to_owned());
    }
    o.transform = transform.ok_or("`--transform <file.cpp>` is required")?;
    Ok(o)
}

/// Entry point: 0 when the run verified (and, with `--build`, built), 1
/// when it did not, 2 on an error.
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
    let env = Env {
        corpus_dir: std::env::var_os("SLIP_CORPUS_DIR"),
        target_dir: std::env::var_os("CARGO_TARGET_DIR"),
        path: std::env::var_os("PATH"),
        probe_cache: None,
    };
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

/// One stage's `slip` run: its exit status and output, its wall time.
struct Stage {
    status: Option<i32>,
    stdout: String,
    wall_ns: u64,
}

impl Stage {
    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    /// The id of the line `<key> <id>` or `<key> <id>: …`.
    fn id(&self, key: &str) -> Result<String, String> {
        let v = self.value(key).ok_or_else(|| format!("slip printed no `{key}` line"))?;
        Ok(v.split(':').next().unwrap_or(v).to_owned())
    }
}

/// Runs `slip <args>` with its output in `<work>/<name>.log` (standard
/// output, then standard error), echoing standard output to `out`.
fn slip_stage(
    slip: &Path,
    name: &str,
    args: &[OsString],
    env: &[(&str, &Path)],
    work: &Path,
    ok: &[i32],
    out: &mut dyn Write,
) -> Result<Stage, String> {
    let started = Instant::now();
    let mut cmd = Command::new(slip);
    cmd.args(args).stdin(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let output = cmd.output().map_err(|e| format!("cannot run {}: {e}", slip.display()))?;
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
    Ok(Stage { status, stdout, wall_ns })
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
/// reduce, check (the overlay and verify) and apply to a patch. Returns
/// the patch when there is one, the result line of `check`, and the
/// result document's fields.
struct Staged {
    patch: Option<PathBuf>,
    /// The `state` line of `check`.
    state: String,
    verified: bool,
    fields: Vec<(&'static str, Value)>,
}

#[allow(clippy::too_many_lines, reason = "the stages, one after another")]
fn stages(
    repo: &Path,
    o: &Options,
    t: &Target,
    crun: &Run<'_>,
    database: &[u8],
    out: &mut dyn Write,
) -> Result<Staged, String> {
    let work = &crun.work;
    let shared = &crun.shared;
    let slip = slip_run::find_slip(repo, o.slip.as_deref(), None)?;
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
    let os = |s: &str| OsString::from(s);
    let arg = |p: &Path| p.as_os_str().to_owned();

    let plan = slip_stage(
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
    let map = slip_stage(&slip, "map", &args, &[(TIMES_ENV, &times)], work, &[0, 1], out)?;
    let round = map.value("round").ok_or("slip map printed no `round` line")?.to_owned();

    let reduce = slip_stage(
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

    let check = slip_stage(
        &slip,
        "check",
        &[
            os("check"),
            os("--plan"),
            os(&plan_id),
            os("--round"),
            os(&round),
            os("--edits"),
            os(&edits),
            os("--store"),
            arg(&store),
        ],
        &[],
        work,
        &[0, 1],
        out,
    )?;
    let state = check.value("state").unwrap_or("?").to_owned();
    let verify = check.value("verify:").unwrap_or("").to_owned();

    let t_sum = Times::read(&times)?;
    for line in t_sum.lines() {
        say(out, &line);
    }

    let mut patch_file = None;
    if set.has_edits() {
        let file = work.join("transform.patch");
        let _ = fs::remove_file(&file);
        let args = apply_args(o, &check.id("result")?, &file, &shared.src, &store);
        let apply = slip_stage(&slip, "apply", &args, &[], work, &[0, 1], out)?;
        if apply.status == Some(0) && file.is_file() {
            say(out, &format!("patch {} ({state})", file.display()));
            patch_file = Some(file);
        }
    }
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
    let fields = vec![
        ("plan", Value::Str(plan_id)),
        ("edits", Value::Str(edits)),
        ("edit_count", u64_val(set.edits.len() as u64)),
        ("reports", u64_val(set.reports.len() as u64)),
        ("refused", obj(causes.iter().map(|(k, v)| (*k, u64_val(*v))).collect())),
        ("counters", api),
        ("state", Value::Str(state.clone())),
        ("verify", Value::Str(verify)),
        ("times", t_sum.json()),
        (
            "stage_wall_s",
            obj(vec![
                ("plan", Value::Float(secs(plan.wall_ns))),
                ("map", Value::Float(secs(map.wall_ns))),
                ("reduce", Value::Float(secs(reduce.wall_ns))),
                ("check", Value::Float(secs(check.wall_ns))),
            ]),
        ),
    ];
    Ok(Staged { patch: patch_file, verified: state == "verified", state, fields })
}

/// The arguments of `slip apply --patch` for the check's result: every
/// `--allow-*` that a `verified_with_residue` set needs, and with
/// `--build-unverified` `--allow-unverified` too (`spec/edits.md` §8.5),
/// so that a `not_verified` or `incomplete` set has a patch to build.
fn apply_args(o: &Options, result: &str, file: &Path, src: &Path, store: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> =
        ["apply", "--result", result, "--patch"].map(OsString::from).into();
    args.push(file.into());
    args.extend([OsString::from("--relative-to"), src.into()]);
    args.extend(["--allow-residue", "--allow-partial", "--allow-errors"].map(OsString::from));
    if o.build_unverified {
        args.push("--allow-unverified".into());
    }
    args.extend([OsString::from("--store"), store.into()]);
    args
}

/// The line of one binary or closure target built from a patch of a set
/// in the check's `state`.
pub fn build_line(state: &str, name: &str, ok: bool, wall_ns: u64) -> String {
    format!(
        "transformed ({state} patch): {name} build {} in {:.0}s",
        if ok { "ok" } else { "FAILED" },
        secs(wall_ns)
    )
}

/// The `--build` step: `build` (the patch applied, built, run and
/// compared) is called only when there is a clean baseline and a patch,
/// and the check's `state` is `verified` or `--build-unverified` was
/// given; else a line says why nothing was built. `None` when nothing was
/// built.
fn build_step(
    o: &Options,
    state: &str,
    baseline: Option<&Baseline>,
    patch: Option<&Path>,
    out: &mut dyn Write,
    build: impl FnOnce(&Baseline, &Path, &str, &mut dyn Write) -> Result<(bool, Value), String>,
) -> Result<Option<(bool, Value)>, String> {
    match (baseline, patch) {
        (Some(_), Some(_)) if state != "verified" && !o.build_unverified => {
            say(
                out,
                &format!(
                    "build: the check's state is {state}, not verified: not built \
                     (--build-unverified builds it)"
                ),
            );
            Ok(None)
        }
        (Some(b), Some(patch)) if b.clean => {
            say(out, &format!("build of a {state} patch"));
            build(b, patch, state, out).map(Some)
        }
        (Some(b), Some(_)) => {
            say(out, &format!("build: the baseline ({}) is not clean: not compared", b.source));
            Ok(None)
        }
        (Some(_), None) => {
            say(out, "build: no patch: nothing to build");
            Ok(None)
        }
        (None, _) => {
            say(out, "build: the target has no tests: nothing to build");
            Ok(None)
        }
    }
}

/// With `--build`: the patch applied to a copy of the corpus, the test
/// binaries and closure targets built and run, each test compared with
/// the baseline's two runs. Returns whether every binary built and no
/// test differs, and the result document's `build` field.
fn build_and_compare(
    crun: &Run<'_>,
    after: &Side,
    baseline: &Baseline,
    patch: &Path,
    state: &str,
    out: &mut dyn Write,
) -> Result<(bool, Value), String> {
    say(out, &format!("transformed: copying and applying {}", patch.display()));
    crun.copy(after)?;
    crun.apply(after, patch, 1, "the transform's patch")?;
    crun.seal(after)?;
    crun.configure(after)?;
    let layout = after.layout();
    let mut ok = true;
    let mut rows = Vec::new();
    for b in &baseline.bins {
        let cl = &b.closure;
        say(out, &format!("transformed: building {}", cl.name));
        let built = crun.build(after, &cl.name, &cl.units)?;
        let mut row = vec![
            ("name", Value::Str(cl.name.clone())),
            ("state", Value::Str(state.to_owned())),
            ("built", Value::Bool(built.ok)),
            ("build_wall_s", Value::Float(secs(built.measured.wall_ns))),
            ("failed_recipes", u64_val(built.failures.len() as u64)),
        ];
        let mut line = build_line(state, &cl.name, built.ok, built.measured.wall_ns);
        if built.ok {
            let r = crun.run_tests(after, &cl.name, &layout.build.join(&cl.binary), 1)?;
            let tests = r.tests.clone().unwrap_or_default();
            let failed = tests.values().filter(|o| **o == TestOutcome::Failed).count();
            let c = compare(&b.first, &b.second, &tests);
            line = format!(
                "{line}; run exit {:?}: {} tests, {} failed; vs baseline: identical {}, differ \
                 {}, flaky {}",
                r.exit,
                tests.len(),
                failed,
                c.identical.len(),
                c.differ.len(),
                c.flakes.len()
            );
            ok &= c.differ.is_empty() && r.tests.is_some();
            for d in c.differ.iter().take(40) {
                say(
                    out,
                    &format!(
                        "  differs {}:{}: baseline {:?}, transformed {:?}",
                        cl.name, d.test, d.baseline, d.migrated
                    ),
                );
            }
            row.extend([
                ("tests", u64_val(tests.len() as u64)),
                ("failed", u64_val(failed as u64)),
                ("identical", u64_val(c.identical.len() as u64)),
                (
                    "differ",
                    Value::Array(c.differ.iter().map(|d| Value::Str(d.test.clone())).collect()),
                ),
                ("flaky", u64_val(c.flakes.len() as u64)),
            ]);
        } else {
            ok = false;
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
        ok &= built.ok;
        rows.push(obj(vec![
            ("name", Value::Str(cl.name.clone())),
            ("state", Value::Str(state.to_owned())),
            ("built", Value::Bool(built.ok)),
            ("build_wall_s", Value::Float(secs(built.measured.wall_ns))),
        ]));
    }
    Ok((ok, Value::Array(rows)))
}

/// Runs `corpus script`; returns whether the run verified and, with
/// `--build`, built and ran with no test that differs from the baseline.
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
    let mut reaper = Reaper {
        chmod: crun.tools.chmod.clone(),
        sides: vec![base.clone(), after.clone()],
        kept: None,
        keep: o.keep,
        done: false,
    };
    let out = Mutex::new(out);
    let mut lines = Lines { out: &out, buf: Vec::new() };
    let out: &mut dyn Write = &mut lines;

    let sel = select(repo, o, t, &crun, &base, env, out).map_err(Failure::Error)?;
    let staged = stages(repo, o, t, &crun, &sel.database, out).map_err(Failure::Error)?;
    let mut fields = vec![
        ("target", Value::Str(t.name.clone())),
        ("transform", Value::Str(o.transform.display().to_string())),
        (
            "transform_args",
            Value::Array(o.transform_args.iter().cloned().map(Value::Str).collect()),
        ),
    ];
    fields.extend(staged.fields.iter().cloned());
    let mut passed = staged.verified;
    if o.build {
        let built = build_step(
            o,
            &staged.state,
            sel.baseline.as_ref(),
            staged.patch.as_deref(),
            out,
            |b, patch, state, out| build_and_compare(&crun, &after, b, patch, state, out),
        )
        .map_err(Failure::Error)?;
        if let Some((ok, rows)) = built {
            passed &= ok;
            fields.push(("build", rows));
        } else {
            passed = false;
        }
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
    Ok(passed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments() {
        let a = |v: &[&str]| parse_args(&v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        let o =
            a(&["support", "--transform", "t.cpp", "--transform-arg", "-DX=1", "--build"]).unwrap();
        assert_eq!(o.target, "support");
        assert_eq!(o.transform, PathBuf::from("t.cpp"));
        assert_eq!(o.transform_args, ["-DX=1"]);
        assert!(o.build && !o.keep);
        assert!(a(&["support"]).unwrap_err().contains("--transform"));
        assert!(a(&["--transform", "t.cpp"]).unwrap_err().contains("missing target"));
        assert!(a(&["s", "--transform", "a", "--transform", "b"]).unwrap_err().contains("twice"));
        assert!(a(&["s", "--transform", "a", "-j", "0"]).unwrap_err().contains("positive"));
        let o = a(&["s", "--transform", "a", "--build", "--build-unverified"]).unwrap();
        assert!(o.build && o.build_unverified);
        assert!(!a(&["s", "--transform", "a", "--build"]).unwrap().build_unverified);
        let e = a(&["s", "--transform", "a", "--build-unverified"]).unwrap_err();
        assert!(e.contains("needs --build"), "{e}");
    }

    /// `--build` with the check's `state`, a clean baseline and a patch:
    /// the lines printed and whether the build ran.
    fn build_with(state: &str, build_unverified: bool) -> (String, bool) {
        let o = Options { build: true, build_unverified, ..Options::default() };
        let baseline =
            Baseline { bins: Vec::new(), extras: Vec::new(), clean: true, source: "cached" };
        let mut out = Vec::new();
        let mut called = false;
        let built = build_step(
            &o,
            state,
            Some(&baseline),
            Some(Path::new("transform.patch")),
            &mut out,
            |_, _, state, out| {
                called = true;
                say(out, &build_line(state, "SupportTests", true, 2_000_000_000));
                Ok((true, Value::Array(Vec::new())))
            },
        )
        .unwrap();
        assert_eq!(built.is_some(), called);
        (String::from_utf8(out).unwrap(), called)
    }

    /// A transform that fails in one observer while another claims edits
    /// gives a set the check reports `verified_with_residue` (`slip_cli`'s
    /// `transform_map.rs`, `wp092_a_failed_run_beside_edits_is_residue`),
    /// and `apply --patch` with this command's `--allow-*` flags writes its
    /// patch. `--build` does not build it, and says why; with
    /// `--build-unverified` it does, and every build line names the state.
    #[test]
    fn only_a_verified_set_is_built_unless_asked() {
        let (lines, called) = build_with("verified_with_residue", false);
        assert!(!called, "{lines}");
        assert!(!lines.contains("build ok"), "{lines}");
        assert_eq!(
            lines,
            "build: the check's state is verified_with_residue, not verified: not built \
             (--build-unverified builds it)\n"
        );
        let (lines, called) = build_with("verified_with_residue", true);
        assert!(called, "{lines}");
        assert_eq!(
            lines,
            "build of a verified_with_residue patch\ntransformed (verified_with_residue patch): \
             SupportTests build ok in 2s\n"
        );
        let (lines, called) = build_with("verified", false);
        assert!(called, "{lines}");
        assert!(lines.contains("transformed (verified patch): SupportTests build ok"), "{lines}");
        let (lines, called) = build_with("not_verified", false);
        assert!(!called && lines.contains("state is not_verified"), "{lines}");
    }

    /// `--build-unverified` asks `apply` for the patch of a set the check did
    /// not verify (`--allow-unverified`, `spec/edits.md` §8.5), so that
    /// `build_step` has one to build; without it `apply` is asked exactly
    /// as before, and a `not_verified` set has no patch.
    #[test]
    fn build_unverified_asks_apply_for_the_unverified_patch() {
        let with = |build_unverified| {
            let o = Options { build: true, build_unverified, ..Options::default() };
            apply_args(&o, "abcd", Path::new("t.patch"), Path::new("src"), Path::new("store"))
                .into_iter()
                .map(|a| a.into_string().unwrap())
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(
            with(false),
            "apply --result abcd --patch t.patch --relative-to src --allow-residue \
             --allow-partial --allow-errors --store store"
        );
        assert_eq!(
            with(true),
            "apply --result abcd --patch t.patch --relative-to src --allow-residue \
             --allow-partial --allow-errors --allow-unverified --store store"
        );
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
