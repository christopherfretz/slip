//! `spec/exec.md` §3 through the built executable: whole `slip parse` runs
//! under a job server of the test's own, on a fifo and on a pseudo-terminal
//! (`tests/common/slot_server.rs`). The jobs at once are what the run record
//! says (`workers_max`); the slots held are what the server counts.
//!
//! Every wait is bounded, and no test reads the `MAKEFLAGS` of its caller.
#![cfg(target_os = "linux")]

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/slot_server.rs"]
mod slot_server;

use slip_model::{End, RunRecord};
use slot_server::{FORMS, Form, SlotServer};
use std::cell::RefCell;
use std::ffi::OsString;
use std::io::Read as _;
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

/// How long any one wait may take (a loaded machine).
const PATIENCE: Duration = Duration::from_mins(2);

fn wait_until(what: &str, condition: impl FnMut() -> bool) {
    wait_within(PATIENCE, what, condition);
}

fn wait_within(patience: Duration, what: &str, mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < patience, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A project of its own directory and store.
struct Project {
    dir: PathBuf,
    units: usize,
    /// The units whose job is held at its named pipe.
    held: RefCell<Vec<usize>>,
}

impl Project {
    /// `units` small translation units. With `wait`, unit `i` looks for the
    /// header `gate<i>`, a named pipe: its job opens it once and stays there
    /// until [`Project::release`].
    fn new(dir: &Path, name: &str, units: usize, wait: bool) -> Self {
        let dir = dir.join(name);
        std::fs::create_dir(&dir).unwrap();
        let mut entries = Vec::new();
        for i in 0..units {
            let mut text = format!("int f{i}() {{ return {i}; }}\n");
            if wait {
                let made = proc::tool("mkfifo").arg(dir.join(format!("gate{i}"))).status();
                assert!(made.unwrap().success());
                text.insert_str(0, &format!("#if __has_include(\"gate{i}\")\n#endif\n"));
            }
            std::fs::write(dir.join(format!("u{i}.cpp")), text).unwrap();
            entries.push(format!(
                "{{\"directory\": \"{}\", \"file\": \"u{i}.cpp\", \
                 \"command\": \"clang++ -std=c++17 -c u{i}.cpp\"}}",
                dir.display()
            ));
        }
        std::fs::write(dir.join("cdb.json"), format!("[{}]", entries.join(",\n"))).unwrap();
        let held = RefCell::new(if wait { (0..units).collect() } else { Vec::new() });
        Self { dir, units, held }
    }

    /// `slip parse -j <jobs>` with `makeflags`.
    fn parse(&self, jobs: usize, makeflags: &str) -> Command {
        let mut slip = proc::program(SLIP);
        slip.args(["parse", "--db", "cdb.json", "--store", "store", "-j", &jobs.to_string()]);
        slip.current_dir(&self.dir)
            .env("MAKEFLAGS", makeflags)
            .env_remove("CARGO_MAKEFLAGS")
            .env_remove("SLIP_JOBSERVER_STRICT")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        slip
    }

    /// Lets one job end, if one is at its pipe.
    fn try_release(&self) -> bool {
        const O_NONBLOCK: i32 = 0o4000;
        let mut held = self.held.borrow_mut();
        let at_pipe = held.iter().position(|i| {
            let mut open = std::fs::OpenOptions::new();
            open.write(true).custom_flags(O_NONBLOCK);
            // Fails while nobody opens it for reading, else both go on.
            open.open(self.dir.join(format!("gate{i}"))).is_ok()
        });
        at_pipe.map(|n| held.remove(n)).is_some()
    }

    fn release(&self) {
        wait_until("a job at its pipe", || self.try_release());
    }

    fn release_all(&self) {
        while !self.held.borrow().is_empty() {
            self.release();
        }
    }

    /// The records of the runs in the store.
    fn records(&self) -> Vec<RunRecord> {
        let plans = std::fs::read_dir(self.dir.join("store/runs")).unwrap().flatten();
        let runs = plans.flat_map(|plan| std::fs::read_dir(plan.path()).unwrap().flatten());
        let read = |run: std::fs::DirEntry| std::fs::read(run.path()).unwrap();
        runs.map(|run| RunRecord::from_bytes(&read(run)).unwrap()).collect()
    }

    /// The record of the one run in the store.
    fn record(&self) -> RunRecord {
        self.records().pop().expect("a run")
    }

    /// The most jobs at once, and how many completed.
    fn jobs(&self) -> (u64, usize) {
        let record = self.record();
        let completed = record.jobs.iter().filter(|j| j.end == End::Completed).count();
        (record.run.workers_max, completed)
    }

    /// Asserts that every unit was parsed, at most `most` at once.
    fn assert_parsed(&self, most: u64, what: &str) {
        let (at_once, completed) = self.jobs();
        assert_eq!(completed, self.units, "{what}");
        assert!(at_once <= most, "{what}: {at_once} jobs at once, not {most}");
    }
}

/// A `slip` that is ended with its test.
struct Slip(Child);

impl Slip {
    fn start(mut command: Command) -> Self {
        Self(command.spawn().unwrap())
    }

    fn end(&mut self) -> (ExitStatus, String) {
        self.end_within(PATIENCE)
    }

    fn end_within(&mut self, patience: Duration) -> (ExitStatus, String) {
        let mut stderr = self.0.stderr.take().unwrap();
        let reader = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });
        let mut status = None;
        wait_within(patience, "slip to end", || {
            status = self.0.try_wait().unwrap();
            status.is_some()
        });
        (status.unwrap(), reader.join().unwrap())
    }

    /// The pids of its workers: one for each job, and those that just ended
    /// theirs.
    fn workers(&self) -> Vec<String> {
        let mut pids = Vec::new();
        for task in std::fs::read_dir(format!("/proc/{}/task", self.0.id())).unwrap().flatten() {
            let children = std::fs::read_to_string(task.path().join("children"));
            pids.extend(children.unwrap_or_default().split_whitespace().map(str::to_owned));
        }
        pids.retain(|pid| !gone(pid));
        pids
    }

    /// Waits until no worker has an open descriptor of `path`. A worker that
    /// was only just made has every one of its parent's until it becomes the
    /// program it is to run.
    fn wait_no_worker_has(&self, path: &Path) {
        let has = |pid: &String| {
            let descriptors = std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten();
            descriptors.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|p| p == path))
        };
        let what = "the workers to be without a descriptor of the job server";
        wait_within(Duration::from_secs(20), what, || !self.workers().iter().any(has));
    }

    /// Field `n` of `/proc/<pid>/stat` (numbered from 1, as proc(5) does).
    fn stat(&self, n: usize) -> i64 {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", self.0.id())).unwrap();
        let after = stat.rsplit_once(')').unwrap().1;
        after.split_whitespace().nth(n - 3).unwrap().parse().unwrap()
    }
}

impl Drop for Slip {
    /// Of a test that failed: `SIGTERM` first, so that `slip` ends its
    /// workers. They have process groups of their own and may be waiting at
    /// a named pipe for ever. §7 gives it 15 s for that.
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = proc::tool("kill").args(["-TERM", &self.0.id().to_string()]).status();
            let start = Instant::now();
            while matches!(self.0.try_wait(), Ok(None)) && start.elapsed() < Duration::from_secs(20)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Whether process `pid` has ended (perhaps a zombie nobody has reaped yet).
fn gone(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .map_or(true, |s| s.rsplit_once(')').is_some_and(|(_, s)| s.trim_start().starts_with('Z')))
}

fn scratch(tag: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::in_temp(&format!("slip-jobserver-{tag}")).unwrap()
}

fn run(command: Command) -> (Option<i32>, String) {
    let (status, stderr) = Slip::start(command).end();
    (status.code(), stderr)
}

fn warnings(stderr: &str) -> Vec<&str> {
    stderr.lines().filter(|l| l.starts_with("slip: warning: ")).collect()
}

/// §3 "Exit", "The implicit token": three `slip parse` at a time share one
/// server of 2 slots, as in one build, 210 runs on each transport. No run
/// has more jobs than the slots and its own one, and every slot is back,
/// unchanged, whenever all have ended. In the last 30 of them a file stands
/// where the shards go, so each ends in an error at its first result, while
/// other jobs run or wait for a slot.
#[test]
fn every_slot_is_back_after_each_of_many_runs() {
    const ROUNDS: usize = 70;
    let dir = scratch("loop");
    std::thread::scope(|s| {
        for form in FORMS {
            let dir = &dir;
            s.spawn(move || {
                let mut server = SlotServer::start(form, 2, dir.path());
                for round in 0..ROUNDS {
                    let fails = round >= ROUNDS - 10;
                    let projects: Vec<Project> = (0..3)
                        .map(|i| {
                            Project::new(dir.path(), &format!("{form:?}-{round}-{i}"), 4, false)
                        })
                        .collect();
                    let mut slips: Vec<Slip> = projects
                        .iter()
                        .map(|p| {
                            if fails {
                                std::fs::create_dir(p.dir.join("store")).unwrap();
                                std::fs::write(p.dir.join("store/VERSION"), "2\n").unwrap();
                                std::fs::write(p.dir.join("store/shards"), "").unwrap();
                            }
                            Slip::start(p.parse(8, &server.makeflags()))
                        })
                        .collect();
                    for (slip, project) in slips.iter_mut().zip(&projects) {
                        let (status, stderr) = slip.end();
                        if fails {
                            assert_eq!(status.code(), Some(3), "{form:?}: {stderr}");
                            assert!(stderr.contains("/store/shards/"), "{stderr}");
                        } else {
                            assert!(status.success(), "{form:?} {round}: {status} {stderr}");
                            project.assert_parsed(3, "a run of the loop");
                        }
                        assert_eq!(warnings(&stderr), [""; 0]);
                    }
                    assert_eq!(server.wait_held(0).unknown, 0, "{form:?}, round {round}");
                    for project in &projects {
                        std::fs::remove_dir_all(&project.dir).unwrap();
                    }
                }
                assert!(server.wait_held(0).high > 0, "the slots were never used");
                assert_eq!(server.drain(0), server.all(), "{form:?}");
            });
        }
    });
}

/// §3 "The implicit token": eight jobs that wait, 3 slots, `-j 8`: exactly
/// four run, and the server counts 3 slots out. `-j 2` lowers that to two.
/// "The path": none of the jobs has been given the server's descriptor.
#[test]
fn jobs_at_once_are_the_slots_and_one() {
    let dir = scratch("bound");
    for form in FORMS {
        let mut server = SlotServer::start(form, 3, dir.path());
        for (jobs, at_once) in [(8, 4), (2, 2)] {
            let project = Project::new(dir.path(), &format!("{form:?}-{jobs}"), 6, true);
            let mut slip = Slip::start(project.parse(jobs, &server.makeflags()));
            wait_until("the jobs to start", || slip.workers().len() == at_once);
            server.wait_held(at_once - 1);
            assert_eq!(slip.workers().len(), at_once, "{form:?} -j {jobs}");
            slip.wait_no_worker_has(server.path());
            project.release_all();
            let (status, stderr) = slip.end();
            assert!(status.success(), "{stderr}");
            assert_eq!(project.jobs(), (at_once as u64, 6), "{form:?} -j {jobs}");
            server.wait_held(0);
        }
        assert_eq!(server.drain(0), server.all(), "{form:?}");
    }
}

/// §3 "Limits", §7: a `slip` that is killed takes exactly the slots it held
/// with it; one that gets `SIGTERM` or `SIGINT` gives them all back.
#[test]
fn slots_held_by_a_slip_that_is_ended() {
    let dir = scratch("killed");
    for form in FORMS {
        for (signal, missing) in [("TERM", 0), ("INT", 0), ("KILL", 2)] {
            let mut server = SlotServer::start(form, 5, dir.path());
            let project = Project::new(dir.path(), &format!("{form:?}-{signal}"), 3, true);
            let mut slip = Slip::start(project.parse(3, &server.makeflags()));
            wait_until("three jobs", || slip.workers().len() == 3);
            let workers = slip.workers();
            server.wait_held(2);
            let kill =
                proc::tool("kill").args([format!("-{signal}"), slip.0.id().to_string()]).status();
            assert!(kill.unwrap().success());
            let (status, stderr) = slip.end();
            assert!(!status.success(), "{stderr}");
            // Without `slip` they end once their jobs do.
            wait_until("the workers to end", || {
                project.try_release();
                workers.iter().all(|worker| gone(worker))
            });
            assert_eq!(server.drain(missing).len(), 5 - missing, "{form:?} SIG{signal}");
        }
    }
}

/// §3 "A jobserver that fails later": the server ends while three jobs run
/// and three wait. The run finishes with one warning; the three that wait
/// run one at a time; `slip` does not spin meanwhile.
#[test]
fn server_that_ends_during_a_run() {
    let dir = scratch("ends");
    let mut server = SlotServer::start(Form::Terminal, 2, dir.path());
    let project = Project::new(dir.path(), "p", 6, true);
    let mut slip = Slip::start(project.parse(8, &server.makeflags()));
    wait_until("three jobs", || slip.workers().len() == 3);
    server.wait_held(2);
    let ended = server.path().display().to_string();
    server.end();
    // Clock ticks of 10 ms, user and system: a loop would use about 100.
    let cpu = |slip: &Slip| slip.stat(14) + slip.stat(15);
    std::thread::sleep(Duration::from_millis(200));
    let before = cpu(&slip);
    std::thread::sleep(Duration::from_secs(1));
    let used = cpu(&slip) - before;
    assert!(used <= 20, "{used} ticks of CPU in a second of waiting");
    assert_eq!(slip.workers().len(), 3, "a fourth job after the server ended");
    project.release_all();
    let (status, stderr) = slip.end();
    assert!(status.success(), "{stderr}");
    assert_eq!(project.jobs(), (3, 6));
    // The three that waited, one after another.
    let mut jobs = project.record().jobs;
    jobs.sort_by_key(|j| j.queued_ns);
    for two in jobs[3..].windows(2) {
        assert!(two[0].queued_ns + two[0].wall_ns <= two[1].queued_ns, "{jobs:?}");
    }
    let warned = warnings(&stderr);
    assert_eq!(warned.len(), 1, "{stderr}");
    let want = format!("slip: warning: jobserver fifo:{ended}: the server has ended (");
    assert!(warned[0].starts_with(&want), "{stderr}");
    assert!(warned[0].ends_with("); running one job at a time"), "{stderr}");
}

/// §3 "A jobserver that fails later": the server ends while every job runs, so
/// `slip` learns it from the slots it gives back. A terminal that is hung up
/// refuses them. Nobody misses them, so there is one warning, about the server,
/// and none about slots. A fifo is still there for those who have it open.
#[test]
fn server_that_ends_before_its_slots_are_given_back() {
    let dir = scratch("refused");
    for form in FORMS {
        let mut server = SlotServer::start(form, 2, dir.path());
        let project = Project::new(dir.path(), &format!("p-{form:?}"), 3, true);
        let mut slip = Slip::start(project.parse(3, &server.makeflags()));
        wait_until("three jobs", || slip.workers().len() == 3);
        server.wait_held(2);
        let ended = server.path().display().to_string();
        server.end();
        project.release_all();
        let (status, stderr) = slip.end();
        assert!(status.success(), "{stderr}");
        assert_eq!(project.jobs(), (3, 3), "{form:?}");
        let said = format!("slip: warning: jobserver fifo:{ended}: the server has ended (");
        let warned = warnings(&stderr);
        assert_eq!(warned.len(), usize::from(form == Form::Terminal), "{form:?}: {stderr}");
        assert!(warned.iter().all(|w| w.starts_with(&said)), "{form:?}: {stderr}");
    }
}

/// §3 "An announced jobserver that cannot be used": one warning with the
/// word and the reason, and one job at a time although `-j 4` allows more.
/// With `SLIP_JOBSERVER_STRICT` the same is an error before any work.
/// Without the word, `-j` bounds the run and nothing is said. A `MAKEFLAGS`
/// that is not UTF-8 announces its jobserver all the same.
#[test]
fn unusable_jobserver_runs_one_job_or_is_an_error_when_strict() {
    let dir = scratch("unusable");
    let plain = dir.join("plain");
    std::fs::write(&plain, "++++").unwrap();
    let not_a_fifo = "it is a regular file, neither a fifo nor a character device";
    let cases = [
        ("--jobserver-auth=3,4".to_owned(), "the descriptor form is not supported"),
        ("--jobserver-fds=3,4".to_owned(), "the descriptor form is not supported"),
        (format!("--jobserver-auth=fifo:{}", plain.display()), not_a_fifo),
        (format!("--jobserver-auth=fifo:{}/none", dir.display()), "No such file or directory"),
        (format!("--jobserver-auth=fifo:{}/\u{fffd}", dir.display()), "No such file or directory"),
    ];
    for (i, (word, reason)) in cases.iter().enumerate() {
        // The byte 0xff, which a message shows as U+FFFD.
        let mut makeflags = format!(" -j4 {}", word.trim_end_matches('\u{fffd}')).into_bytes();
        makeflags.extend(word.ends_with('\u{fffd}').then_some(0xff));
        let makeflags = OsString::from_vec(makeflags);
        let parse = |project: &Project| {
            let mut parse = project.parse(4, "");
            parse.env("MAKEFLAGS", &makeflags);
            parse
        };
        let project = Project::new(dir.path(), &format!("p{i}"), 3, false);
        let mut strict = parse(&project);
        strict.env("SLIP_JOBSERVER_STRICT", "1");
        let (code, stderr) = run(strict);
        assert_eq!(code, Some(3), "{word}: {stderr}");
        let said = format!("slip: cannot use the jobserver `{word}` of MAKEFLAGS: {reason}");
        assert!(stderr.starts_with(&said), "{stderr}");
        assert!(stderr.ends_with(" (SLIP_JOBSERVER_STRICT is set)\n"), "{stderr}");
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(!project.dir.join("store").exists(), "{word}: work was done");

        let (code, stderr) = run(parse(&project));
        assert_eq!(code, Some(0), "{word}: {stderr}");
        assert_eq!(project.jobs(), (1, 3), "{word}");
        let warned = warnings(&stderr);
        assert_eq!(warned.len(), 1, "{stderr}");
        assert!(warned[0].contains(word.as_str()) && warned[0].contains(reason), "{stderr}");
        assert!(warned[0].ends_with("; running one job at a time"), "{stderr}");
    }
    assert_eq!(std::fs::read(&plain).unwrap(), b"++++");

    let project = Project::new(dir.path(), "free", 3, true);
    let mut command = project.parse(3, " -j4");
    command.env("SLIP_JOBSERVER_STRICT", "1");
    let mut slip = Slip::start(command);
    wait_until("all jobs at once", || slip.workers().len() == 3);
    project.release_all();
    let (status, stderr) = slip.end();
    assert!(status.success() && warnings(&stderr).is_empty(), "{stderr}");
    assert_eq!(project.jobs(), (3, 3));
}

/// §3 "Limits": `/dev/null` is a server that has ended (one job at a time),
/// `/dev/zero` one with slots without end (`-j` is the bound), `/dev/full`
/// one that takes no slot back, which is said and does not change the exit
/// status.
#[test]
fn character_devices_that_are_no_terminal() {
    let dir = scratch("devices");
    let parse = |device: &str, jobs: usize| {
        let project = Project::new(dir.path(), device, 6, false);
        let (code, stderr) =
            run(project.parse(jobs, &format!(" -j9 --jobserver-auth=fifo:/dev/{device}")));
        assert_eq!(code, Some(0), "{device}: {stderr}");
        project.assert_parsed(jobs as u64, device);
        (project.jobs().0, warnings(&stderr).into_iter().map(str::to_owned).collect::<Vec<_>>())
    };
    let one = "slip: warning: jobserver fifo:/dev/";
    assert_eq!(
        parse("null", 4),
        (
            1,
            vec![format!(
                "{one}null: the server has ended (end of file); running one job at a time"
            )]
        )
    );
    assert_eq!(parse("zero", 2), (2, vec![]));
    let (_, warned) = parse("full", 2);
    let first =
        format!("{one}full: cannot give a slot back (No space left on device (os error 28))");
    assert!(warned[0].starts_with(&first), "{warned:?}");
    assert!(warned.last().unwrap().ends_with(" slot(s) not given back"), "{warned:?}");
}

/// §3 "The path": a session leader without a controlling terminal that uses
/// a server on a terminal has none afterwards, and the terminal's settings
/// are not touched (its raw mode is what makes the slot values survive).
#[test]
fn terminal_does_not_become_the_controlling_one() {
    let dir = scratch("session");
    let mut server = SlotServer::start(Form::Terminal, 2, dir.path());
    let project = Project::new(dir.path(), "p", 3, true);
    let parse = project.parse(3, &server.makeflags());
    let mut command = proc::tool("setsid");
    command.arg(parse.get_program()).args(parse.get_args()).current_dir(&project.dir);
    command.env("MAKEFLAGS", server.makeflags()).stdin(Stdio::null()).stderr(Stdio::piped());
    command.stdout(Stdio::null());
    // The child of this process leads no group, so `setsid` becomes `slip`.
    let mut slip = Slip::start(command);
    wait_until("three jobs", || slip.workers().len() == 3);
    server.wait_held(2);
    let (pid, session, terminal) = (i64::from(slip.0.id()), slip.stat(6), slip.stat(7));
    assert_eq!((session, terminal), (pid, 0), "the session and its controlling terminal");
    project.release_all();
    let (status, stderr) = slip.end();
    assert!(status.success(), "{stderr}");
    assert_eq!(server.drain(0), server.all());
}

/// §3 "Limits": the server's terminal is the controlling terminal of the
/// session, and `slip` is in a background process group of it. The first
/// slot it takes stops it with `SIGTTIN`. Brought to the foreground and
/// continued, it finishes and gives every slot back.
#[test]
fn background_group_of_the_terminals_session_is_stopped() {
    const LEADER: &str = r#"
import os, signal, subprocess, sys
signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))   # to the `finally`
end = os.open(sys.argv[1], os.O_RDWR)   # a session leader without a terminal: this one becomes it
slip = subprocess.Popen(sys.argv[2:], process_group=0, stdout=subprocess.DEVNULL)
try:
    _, status = os.waitpid(slip.pid, os.WUNTRACED)
    print("stopped by SIGTTIN" if os.WIFSTOPPED(status) and os.WSTOPSIG(status) == signal.SIGTTIN else status)
    os.tcsetpgrp(end, slip.pid)
    os.killpg(slip.pid, signal.SIGCONT)
    _, status = os.waitpid(slip.pid, 0)
    print("exit", os.waitstatus_to_exitcode(status))
    slip.returncode = 0
finally:
    if slip.returncode is None:
        os.killpg(slip.pid, signal.SIGKILL)
"#;
    let dir = scratch("background");
    let mut server = SlotServer::start(Form::Terminal, 1, dir.path());
    let project = Project::new(dir.path(), "p", 3, false);
    let parse = project.parse(3, &server.makeflags());
    let mut command = proc::tool("setsid");
    command.args(["python3", "-I", "-c", LEADER]).arg(server.path()).arg(parse.get_program());
    command.args(parse.get_args()).current_dir(&project.dir);
    command.env("MAKEFLAGS", server.makeflags());
    command.stdin(Stdio::null()).stderr(Stdio::piped());
    let said = dir.join("said");
    command.stdout(std::fs::File::create(&said).unwrap());
    let (code, stderr) = run(command);
    let said = std::fs::read_to_string(&said).unwrap();
    assert_eq!(code, Some(0), "{said}{stderr}");
    assert_eq!(said, "stopped by SIGTTIN\nexit 0\n", "{stderr}");
    project.assert_parsed(2, "after it was continued");
    assert_eq!(server.drain(0), server.all());
}

/// `slip migrate run` of `project`, which records its reduces in `recorded`.
fn migration(project: &Project, recorded: &Path, server: &SlotServer) -> Command {
    std::fs::create_dir(recorded).unwrap();
    let mut slip = proc::program(SLIP);
    slip.args(["migrate", "run", "--from", "legacy", "--to", "acme"]);
    slip.args(["--db", "cdb.json", "--store", "store", "--owned", "."]);
    slip.args(["--summary", "summary.json"]);
    slip.current_dir(&project.dir)
        .env("SLIP_HARNESS", "1")
        .env("SLIP_REDUCE_THREADS", recorded)
        .env("MAKEFLAGS", server.makeflags())
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("SLIP_JOBSERVER_STRICT")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    slip
}

/// Runs a [`migration`]: how many threads each of its reduces was given.
fn threads_of_reduces(slip: Command, recorded: &Path, patience: Duration) -> Vec<String> {
    let (status, stderr) = Slip::start(slip).end_within(patience);
    assert!(status.success(), "{status} {stderr}");
    assert_eq!(warnings(&stderr), [""; 0]);
    std::fs::read_dir(recorded)
        .unwrap()
        .flat_map(|file| {
            let lines = std::fs::read_to_string(file.unwrap().path()).unwrap();
            lines.lines().map(str::to_owned).collect::<Vec<_>>()
        })
        .collect()
}

/// §3 "Threads of the process's own": `migrate run -j 8` beside a server of 2
/// slots. A reduce has work for one thread per 64 units, so for 3 here, and
/// gets 3: its own and one for each slot, though `-j` allows 8. That is the
/// run's own record (`SLIP_REDUCE_THREADS`). Every slot is back, and the patch
/// is the one of a run without `-j`, which reduces on one thread. That second
/// run has the store of the first, so it finds the shards of the old program
/// there and only reduces them again.
#[test]
fn reduce_threads_of_a_migration_hold_slots() {
    const UNITS: usize = 129;
    // Far more than the runs need, for a machine that is slow and loaded.
    const PATIENCE: Duration = Duration::from_mins(10);
    let dir = scratch("reduce");
    let mut server = SlotServer::start(Form::Fifo, 2, dir.path());
    let project = Project::new(dir.path(), "p", UNITS, false);
    let common = "namespace legacy {\ninline int f() { return 0; }\n}\n";
    std::fs::write(project.dir.join("common.h"), common).unwrap();
    for i in 0..UNITS {
        let text = format!(
            "#include \"common.h\"\nnamespace legacy {{\nint g{i}() {{ return f(); }}\n}}\n"
        );
        std::fs::write(project.dir.join(format!("u{i}.cpp")), text).unwrap();
    }
    let mut migrate = |name: &str, jobs: &[&str], threads: &str| {
        let recorded = dir.join(name);
        let patch = dir.join(format!("{name}.patch"));
        let mut slip = migration(&project, &recorded, &server);
        slip.args(["--relative-to", ".", "--patch"]).arg(&patch).args(jobs);
        let given = threads_of_reduces(slip, &recorded, PATIENCE);
        assert!(!given.is_empty(), "{name}: no reduce");
        assert!(given.iter().all(|n| n == threads), "{name}: {given:?}");
        server.wait_held(0);
        std::fs::read(patch).unwrap()
    };
    let patch = migrate("jobs", &["-j", "8"], "3");
    let plain = migrate("plain", &[], "1");
    assert_eq!(server.drain(0), server.all());
    assert!(patch.starts_with(b"--- "), "nothing moved");
    assert!(patch == plain, "the patch depends on `-j`");
    for record in project.records() {
        assert!(record.run.workers_max <= 3, "{:?}", record.run);
    }
}

/// §3 "Threads of the process's own": a migration reduces at four places, and
/// each takes slots for its threads. Three small programs reach the ones that
/// the run above does not: the judge's reduce of what it was offered, the
/// residue's after the last round, and the judged control's, which stands for
/// the ordinary one. Every reduce is on record, with the two slots and the
/// implicit token; a place that went by `-j` alone would leave none.
#[test]
fn every_reduce_of_a_migration_holds_slots() {
    // The call of an overload set in a template: only a parse of the post
    // image confirms it.
    let judged = "namespace legacy {\n\
                  template<class T> int pick(T t) { return int(t); }\n\
                  int pick(int t) { return t; }\n\
                  }\n\
                  template<class T> int call(T t) { return legacy::pick(t); }\n\
                  int instantiate() { return call(42); }\n";
    // The name in the macro cannot follow, and `s` must stay.
    let residue = "inline namespace legacy { inline int s() { return 0; } }\n\
                   #define CALL_S s()\n\
                   namespace legacy { inline int m() { return 1; } }\n\
                   inline int u() { return CALL_S; }\n";
    let cases: [(&str, &str, &str, &[&str], usize, &str); 3] = [
        ("judge", judged, "", &["--judge-rounds", "4"], 2, "\"m4.rq.judge.passes\":1"),
        ("control", judged, "", &["--judged-control"], 1, "\"m4.rq.judge.passes\":1"),
        (
            "residue",
            residue,
            "stay legacy::s()\n",
            &["--residue-budget", "1"],
            3,
            "\"stop_reason\":\"residue\"",
        ),
    ];
    let dir = scratch("reduces");
    let mut server = SlotServer::start(Form::Fifo, 2, dir.path());
    for (name, program, policy, options, reduces, reached) in cases {
        let project = Project::new(dir.path(), name, 1, false);
        std::fs::write(project.dir.join("u0.cpp"), program).unwrap();
        std::fs::write(project.dir.join("policy"), policy).unwrap();
        let recorded = dir.join(format!("{name}.threads"));
        let mut slip = migration(&project, &recorded, &server);
        slip.args(["--policy", "policy", "-j", "8"]).args(options);
        let given = threads_of_reduces(slip, &recorded, PATIENCE);
        assert_eq!(given, vec!["3"; reduces], "{name}");
        let summary = std::fs::read_to_string(project.dir.join("summary.json")).unwrap();
        let summary: String = summary.split_whitespace().collect();
        assert!(summary.contains(reached), "{name}: {summary}");
        server.wait_held(0);
    }
    assert_eq!(server.drain(0), server.all());
}
