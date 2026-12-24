//! Loses chosen starts of the workers of a real `slip migrate run`. The test
//! executable runs the real CLI in itself, and [`relay`] stands between the
//! coordinator and each real worker. The shipped binary has no hook.
//!
//! [`LOSE`] has `<stage>:<unit>:<end>` items, separated by commas. A stage is
//! `survey`, `pre` (the unruled pre-image map of an ordinary run), `plan` or
//! `verify`; `plan2` and `verify2` name one round, `verify2+` it and all
//! later ones. A unit is the name of a main file, or `*`. The ends:
//!
//! - `crash`: every start ends before its job. `hang`: every start hangs.
//!
//! All others lose the first start of each job they name:
//!
//! - `once`: it ends before its job.
//! - `mute`: it does the job, writes everything, and ends before it answers.
//! - `failed`: the same, but it says that it failed, and lives on.
//! - `late-hang`: the same, but it hangs.
//! - `memory`: the same, but it holds 250 MB until it is stopped, or until
//!   the other start that does the same is.
//! - `block<name>`: as `mute`, and the second start cannot write its evidence
//!   files whose name ends with `<name>`. A bare `block` means the files
//!   whose name has no extension.

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitCode, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};

use slip_exec::worker::{Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::Phase;

use super::proc;

pub const LOSE: &str = "SLIP_TEST_LOSE";
/// A directory for the marks of the first starts, and the list of the jobs.
pub const MARKS: &str = "SLIP_TEST_LOSE_MARKS";
const FIRST: u64 = 1 << 63;
const BALLAST: usize = 250_000_000;

/// The real CLI or worker, if this process is one of a run under test.
pub fn inner(args: &[OsString]) -> Option<ExitCode> {
    env::var_os(MARKS)?;
    if let Ok(lose) = env::var(LOSE)
        && args.first().is_some_and(|a| a == "__worker")
    {
        return Some(relay(args, &lose));
    }
    let code = slip_cli::run(args, &mut io::stdout().lock(), &mut io::stderr());
    Some(slip_exec::signals::finish(code))
}

/// Runs the real worker and passes on what it is told and what it says, up
/// to the job to lose.
fn relay(args: &[OsString], lose: &str) -> ExitCode {
    let mut worker = proc::program(env::current_exe().unwrap())
        .args(args)
        .env_remove(LOSE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut to, mut says) = (worker.stdin.take().unwrap(), worker.stdout.take().unwrap());
    let (mut from, mut out) = (io::stdin().lock(), io::stdout().lock());
    let Some(ready) = read_frame(&mut says, usize::MAX).unwrap() else {
        return ExitCode::FAILURE;
    };
    write_frame(&mut out, &ready).unwrap();
    while let Some(frame) = read_frame(&mut from, usize::MAX).unwrap() {
        let Ok(ToWorker::Job(job)) = ToWorker::decode(&frame) else {
            write_frame(&mut to, &frame).unwrap();
            continue;
        };
        let start = Start::of(&job, worker.id());
        let end = lose.split(',').filter(|i| !i.is_empty()).find_map(|item| start.chosen(item));
        match end {
            Some("crash" | "once") => {
                stop(&mut worker);
                return ExitCode::FAILURE;
            }
            Some("hang") => {
                stop(&mut worker);
                hang();
            }
            _ => {}
        }
        if let Some(name) = end.and_then(|e| e.strip_prefix("block"))
            && start.nth > 1
        {
            block(args, name, worker.id(), &start.marks.join("blocked"));
        }
        write_frame(&mut to, &frame).unwrap();
        let Some(answer) = read_frame(&mut says, usize::MAX).unwrap() else {
            return ExitCode::FAILURE;
        };
        match end {
            Some("memory") => start.hold(),
            Some("late-hang") => hang(),
            Some("failed") => {
                let message = "it lost its answer".to_owned();
                let failed = ToCoordinator::Failed { observer: job.observer.id, message };
                write_frame(&mut out, &failed.encode()).unwrap();
                thread::sleep(Duration::from_secs(2));
                stop(&mut worker);
                return ExitCode::SUCCESS;
            }
            Some(_) if start.nth == 1 => {
                stop(&mut worker);
                return ExitCode::FAILURE;
            }
            _ => {}
        }
        write_frame(&mut out, &answer).unwrap();
    }
    drop(to);
    match worker.wait().unwrap().code() {
        Some(0) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Our own child, which waits for a job or has done one.
fn stop(worker: &mut Child) {
    worker.kill().unwrap();
    worker.wait().unwrap();
}

fn hang() -> ! {
    loop {
        thread::sleep(Duration::from_secs(1));
    }
}

/// The worker `pid` cannot write the files that are there now and whose
/// names end so. They are listed in `blocked`.
fn block(args: &[OsString], ends: &str, pid: u32, blocked: &Path) {
    let at = args.iter().position(|a| a == "--verify-diagnostics-dir").unwrap();
    let dir = Path::new(&args[at + 1]);
    for entry in fs::read_dir(dir).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let named = if ends.is_empty() { !name.contains('.') } else { name.ends_with(ends) };
        if named && !name.starts_with('.') {
            // The worker writes to this name first, and then renames it.
            fs::create_dir(dir.join(format!(".{name}.{pid}.tmp"))).unwrap();
            append(blocked, &format!("{name}\n"));
        }
    }
}

/// One start of a job.
struct Start {
    stage: &'static str,
    round: u64,
    unit: String,
    nth: usize,
    marks: PathBuf,
}

impl Start {
    /// Notes the start, so that a case can say which jobs a run has. Of an
    /// earlier start of the same job, no process may be left.
    fn of(job: &Job, worker: u32) -> Start {
        let (stage, round) = match (job.phase, job.round) {
            (Phase::Map, 0) => ("survey", 0),
            (Phase::Map, FIRST..) => ("pre", 0),
            (Phase::Map, n) => ("plan", n),
            (_, n) => ("verify", n - FIRST),
        };
        let unit = String::from_utf8_lossy(&job.observer.main.path);
        let unit = unit.rsplit('/').next().unwrap().to_owned();
        let marks = PathBuf::from(env::var_os(MARKS).unwrap());
        let starts = marks.join(format!("{stage}{round}-{unit}"));
        let before = fs::read_to_string(&starts).unwrap_or_default();
        for pid in before.split_whitespace() {
            let alive = Path::new("/proc").join(pid).exists();
            append(&marks.join("before"), &format!("{stage}{round}:{unit} {pid} {alive}\n"));
        }
        append(&starts, &format!("{} {worker}\n", std::process::id()));
        append(&marks.join("jobs"), &format!("{stage}{round}:{unit}\n"));
        Start { stage, round, unit, nth: before.lines().count() + 1, marks }
    }

    fn chosen<'a>(&self, item: &'a str) -> Option<&'a str> {
        let mut parts = item.split(':');
        let (at, who, end) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
        let digits = at.find(|c: char| c.is_ascii_digit()).unwrap_or(at.len());
        let (name, n) = at.split_at(digits);
        let hit = match n.strip_suffix('+') {
            Some(n) => self.round >= n.parse().unwrap(),
            None => n.is_empty() || self.round == n.parse::<u64>().unwrap(),
        };
        let every = matches!(end, "crash" | "hang") || end.starts_with("block");
        (name == self.stage && hit && (who == "*" || who == self.unit) && (every || self.nth == 1))
            .then_some(end)
    }

    /// Two starts of one round hold more than the run may use, once both are
    /// there. The one that the pool does not stop goes on when the other is
    /// gone. Name one round in a run: the pool learns what a reader needs,
    /// and later runs the two one after the other.
    fn hold(&self) {
        let held = self.marks.join(format!("held{}", self.round));
        append(&held, &format!("{}\n", std::process::id()));
        let pids = || fs::read_to_string(&held).unwrap();
        self.wait(|| pids().lines().count() == 2);
        let ballast = vec![1u8; BALLAST];
        self.wait(|| pids().lines().any(|pid| !Path::new("/proc").join(pid).exists()));
        drop(ballast);
    }

    fn wait(&self, done: impl Fn() -> bool) {
        let begun = Instant::now();
        while !done() {
            if begun.elapsed() > Duration::from_mins(1) {
                // The pool would start it again and hide a panic.
                append(&self.marks.join("not-stopped"), &format!("{}\n", self.unit));
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn append(path: &Path, text: &str) {
    let mut file = fs::OpenOptions::new().append(true).create(true).open(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}
