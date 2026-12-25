//! Child processes: groups, caps, sampling, the table (`spec/exec.md` §4).
//!
//! Ported from Kiln's `xtask/src/util/process.rs` (`kiln/spec/harness.md`
//! "Resource limits" and "Jobserver"); both projects are MIT OR Apache-2.0
//! with the same owner. Kept: every child leads its own process group and
//! is killed by group with `SIGKILL` (through the `kill` executable, as
//! `forbid(unsafe_code)` allows no `kill(2)`); the address-space cap through
//! a `sh` wrapper that `exec`s the program (so the pid is the program's);
//! the process-wide table of live children with spawns in flight counted,
//! the shutdown that kills and waits for them, and later spawns failing
//! with `Interrupted`. Changed: a [`Child`] is a supervised handle (the
//! caller polls it, so a scheduler can supervise many), the table can reap
//! a child itself during a shutdown, a kill records its reason first, and
//! resident size is sampled from `/proc` through [`Sampler`]. Left out:
//! output capture, GNU time measurement, the cargo-step `SIGTERM` grace,
//! the allocation-failure signatures and the stack-reservation helpers,
//! which are specific to Kiln's test runner.

use std::io;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::jobserver::say;

/// The default sampling interval of §4.
pub const SAMPLE_INTERVAL: Duration = Duration::from_millis(50);

/// The exit status of the address-space wrapper when `ulimit -v` itself
/// fails (a hard limit lower than the requested cap).
pub const ULIMIT_FAILED: i32 = 125;

/// The `$0` of the address-space wrapper, which prefixes the shell's own
/// messages (`slip-mem-limit: exec: …: Cannot allocate memory`).
pub const WRAPPER_NAME: &str = "slip-mem-limit";

/// The limits a child is supervised under. `None` disables each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    /// Address-space cap (`RLIMIT_AS`) in bytes, applied by the `sh`
    /// wrapper; rounded down to whole KiB. `Some(0)` is rejected.
    pub address_space: Option<u64>,
    /// Wall-clock limit from spawn, enforced by [`Child::check`].
    pub timeout: Option<Duration>,
    /// Resident-size cap in bytes, enforced by [`Child::check`] on sampled
    /// values (never enforced when the sampler reports 0, "unknown").
    pub rss_cap: Option<u64>,
}

/// Why the supervisor killed a child, recorded before the signal is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Killed {
    /// Its sampled resident size exceeded a cap (§6).
    Memory,
    /// It exceeded its time limit.
    Time,
    /// The coordinator was interrupted by a signal (§7).
    Signal,
}

/// One resident-size measurement, in bytes. 0 is "unknown".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sample {
    /// Current resident size (`VmRSS`).
    pub rss: u64,
    /// Peak resident size (`VmHWM`).
    pub hwm: u64,
}

impl Sample {
    /// Parses the `VmRSS` and `VmHWM` lines of `/proc/<pid>/status` (in kB);
    /// a missing or malformed line is 0.
    pub fn from_proc_status(text: &str) -> Self {
        let field = |name: &str| -> u64 {
            text.lines()
                .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
                .and_then(|v| v.trim().strip_suffix("kB")?.trim().parse::<u64>().ok())
                .map_or(0, |kb| kb.saturating_mul(1024))
        };
        Self { rss: field("VmRSS"), hwm: field("VmHWM") }
    }

    /// The larger of each field.
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        Self { rss: self.rss.max(other.rss), hwm: self.hwm.max(other.hwm) }
    }
}

/// How a child's resident size is measured. The real one is
/// [`ProcSampler`]; tests drive supervision with a fake.
pub trait Sampler: Send + Sync {
    fn sample(&self, pid: u32) -> Sample;
}

/// Reads `/proc/<pid>/status`; every measurement is 0 where that cannot be
/// read (no `/proc`, the process is gone).
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcSampler;

impl Sampler for ProcSampler {
    fn sample(&self, pid: u32) -> Sample {
        std::fs::read_to_string(format!("/proc/{pid}/status"))
            .map_or_else(|_| Sample::default(), |t| Sample::from_proc_status(&t))
    }
}

/// The whole process group of a child, for one that starts others and waits
/// for them, as a compiler driver does. The processes are listed once for
/// all callers in each [`SAMPLE_INTERVAL`].
#[derive(Debug, Clone, Copy, Default)]
pub struct GroupSampler;

/// When the processes were listed, and those of each group.
type Groups = Option<(Instant, std::collections::HashMap<u32, Vec<u32>>)>;

static GROUPS: Mutex<Groups> = Mutex::new(None);

impl Sampler for GroupSampler {
    fn sample(&self, pid: u32) -> Sample {
        let mut groups = GROUPS.lock().unwrap_or_else(PoisonError::into_inner);
        if groups.as_ref().is_none_or(|(at, _)| at.elapsed() >= SAMPLE_INTERVAL) {
            *groups = Some((Instant::now(), process_groups()));
        }
        let members = groups.as_ref().and_then(|(_, g)| g.get(&pid).cloned());
        drop(groups);
        // The sum of the peaks is not the peak of the sum.
        let members = members.unwrap_or_else(|| vec![pid]);
        let rss = members.iter().map(|member| ProcSampler.sample(*member).rss).sum();
        Sample { rss, hwm: rss }
    }
}

/// The processes of `/proc` by their group.
fn process_groups() -> std::collections::HashMap<u32, Vec<u32>> {
    let mut groups = std::collections::HashMap::<u32, Vec<u32>>::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        // After the name, which may hold anything: state, parent, group.
        let group = stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(2));
        if let Some(group) = group.and_then(|g| g.parse().ok()) {
            groups.entry(group).or_default().push(pid);
        }
    }
    groups
}

/// The standard streams of a child.
#[derive(Debug)]
pub struct Io {
    pub stdin: Stdio,
    pub stdout: Stdio,
    pub stderr: Stdio,
}

impl Io {
    /// All three null.
    pub fn null() -> Self {
        Self { stdin: Stdio::null(), stdout: Stdio::null(), stderr: Stdio::null() }
    }

    /// All three piped.
    pub fn piped() -> Self {
        Self { stdin: Stdio::piped(), stdout: Stdio::piped(), stderr: Stdio::piped() }
    }
}

/// How a supervised child ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub status: ExitStatus,
    /// Why the supervisor killed it, if it did.
    pub killed: Option<Killed>,
    /// The largest values sampled while it ran.
    pub peak: Sample,
    /// From spawn to reap (as observed by the polling).
    pub elapsed: Duration,
}

/// A supervised child process: the leader of its own process group, in the
/// process-wide table from spawn to reap. Dropping an unreaped child kills
/// its group and reaps it.
#[derive(Debug)]
pub struct Child {
    entry: Arc<Entry>,
    table: &'static Table,
    limits: Limits,
    start: Instant,
    peak: Sample,
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
}

#[derive(Debug)]
struct Entry {
    pid: u32,
    state: Mutex<EntryState>,
}

#[derive(Debug)]
struct EntryState {
    child: std::process::Child,
    status: Option<ExitStatus>,
    killed: Option<Killed>,
}

impl Entry {
    fn lock(&self) -> MutexGuard<'_, EntryState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records `reason` (the first one wins) and kills the group, unless the
    /// child is already reaped (then its pid may be reused: no signal).
    /// Under the entry's lock, so it cannot be reaped in between. Returns
    /// whether it signalled.
    fn kill(&self, reason: Option<Killed>) -> bool {
        let mut st = self.lock();
        if st.status.is_some() {
            return false;
        }
        if st.killed.is_none() {
            st.killed = reason;
        }
        kill_group(self.pid);
        let _ = st.child.kill();
        true
    }

    /// Forwards `sig` to the child's process group, unless the child is
    /// already reaped (preventing pid-reuse signalling). Returns whether it
    /// signalled.
    fn signal(&self, sig: i32) -> bool {
        let st = self.lock();
        if st.status.is_some() {
            return false;
        }
        let _ = signal_group(self.pid, sig);
        true
    }

    /// Reaps the child if it has exited; `Ok(true)` if it was reaped by this
    /// call.
    fn reap(&self) -> io::Result<(Option<ExitStatus>, bool)> {
        let mut st = self.lock();
        if let Some(s) = st.status {
            return Ok((Some(s), false));
        }
        let s = st.child.try_wait()?;
        st.status = s;
        Ok((s, s.is_some()))
    }
}

/// Warned that `sh` is missing (§4: once).
static NO_SHELL_WARNED: AtomicBool = AtomicBool::new(false);

impl Child {
    /// Starts `cmd` (its program, arguments, working directory and explicit
    /// environment; stdio from `io`) as the leader of a new process group,
    /// under `limits.address_space` through the `sh` wrapper of §4 when
    /// given, and registers it in the table. Fails with `Interrupted` once
    /// [`kill_live_children`] has run.
    pub fn spawn(cmd: &Command, io: Io, limits: &Limits) -> io::Result<Self> {
        Self::spawn_in(&TABLE, cmd, io, limits)
    }

    /// Like [`Self::spawn`], but spawns `cmd` directly (without cloning it)
    /// when `limits.address_space` is `None`, preserving `Command::env_clear`
    /// and any other `std::process::Command` state that `get_envs()` cannot
    /// observe.
    pub fn spawn_command(cmd: &mut Command, io: Io, limits: &Limits) -> io::Result<Self> {
        if limits.address_space.is_some() {
            return Self::spawn_in(&TABLE, cmd, io, limits);
        }
        Self::spawn_direct_in(&TABLE, cmd, io, limits)
    }

    fn spawn_direct_in(
        table: &'static Table,
        cmd: &mut Command,
        io: Io,
        limits: &Limits,
    ) -> io::Result<Self> {
        let Io { stdin, stdout, stderr } = io;
        let spawning = table.begin_spawn()?;
        let start = Instant::now();
        let child = configure(cmd).stdin(stdin).stdout(stdout).stderr(stderr).spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                spawning.failed();
                return Err(e);
            }
        };
        let (stdin, stdout, stderr) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let entry = Arc::new(Entry {
            pid: child.id(),
            state: Mutex::new(EntryState { child, status: None, killed: None }),
        });
        spawning.spawned(&entry);
        Ok(Self {
            entry,
            table,
            limits: *limits,
            start,
            peak: Sample::default(),
            stdin,
            stdout,
            stderr,
        })
    }

    fn spawn_in(table: &'static Table, cmd: &Command, io: Io, limits: &Limits) -> io::Result<Self> {
        if limits.address_space == Some(0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "an address-space cap of 0 bytes",
            ));
        }
        let Io { stdin, stdout, stderr } = io;
        let spawning = table.begin_spawn()?;
        let start = Instant::now();
        let mut final_cmd = match limits.address_space {
            Some(bytes) if shell_available(cmd) => wrap(cmd, (bytes / 1024).max(1)),
            Some(_) => {
                if !NO_SHELL_WARNED.swap(true, Ordering::SeqCst) {
                    say(format_args!(
                        "slip: warning: `sh` not found; children run without an address-space cap"
                    ));
                }
                copy_command(cmd, Command::new(cmd.get_program()))
            }
            None => copy_command(cmd, Command::new(cmd.get_program())),
        };
        let child = configure(&mut final_cmd).stdin(stdin).stdout(stdout).stderr(stderr).spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                spawning.failed();
                return Err(e);
            }
        };
        let (stdin, stdout, stderr) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let entry = Arc::new(Entry {
            pid: child.id(),
            state: Mutex::new(EntryState { child, status: None, killed: None }),
        });
        spawning.spawned(&entry);
        Ok(Self {
            entry,
            table,
            limits: *limits,
            start,
            peak: Sample::default(),
            stdin,
            stdout,
            stderr,
        })
    }

    /// The child's pid, which is also its process group id.
    pub fn id(&self) -> u32 {
        self.entry.pid
    }

    /// The limits it runs under.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.stderr.take()
    }

    /// Time since spawn.
    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    /// Records `reason` (unless one is recorded already) and sends `SIGKILL`
    /// to the process group. Nothing happens to a child already reaped.
    pub fn kill(&self, reason: Killed) {
        let _ = self.entry.kill(Some(reason));
    }

    /// Why the supervisor killed it, if it did.
    pub fn killed(&self) -> Option<Killed> {
        self.entry.lock().killed
    }

    /// Reaps the child if it has exited, without blocking.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let (status, newly) = self.entry.reap()?;
        if newly {
            self.table.remove(self.entry.pid);
        }
        Ok(status)
    }

    /// Waits for the child to exit and reaps it (by polling, so a shutdown
    /// can still kill it meanwhile).
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        let mut delay = Duration::from_millis(1);
        loop {
            if let Some(s) = self.try_wait()? {
                return Ok(s);
            }
            thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_millis(25));
        }
    }

    /// Samples the child's resident size (0 once it is reaped) and records
    /// the peak.
    pub fn sample(&mut self, sampler: &dyn Sampler) -> Sample {
        if self.entry.lock().status.is_some() {
            return Sample::default();
        }
        let s = sampler.sample(self.entry.pid);
        self.peak = self.peak.max(s);
        s
    }

    /// The largest values sampled so far.
    pub fn peak(&self) -> Sample {
        self.peak
    }

    /// One supervision step: samples, and kills the child if its resident
    /// size exceeds `limits.rss_cap` ([`Killed::Memory`]) or it has run past
    /// `limits.timeout` ([`Killed::Time`]). Returns the reason if this call
    /// killed it.
    pub fn check(&mut self, sampler: &dyn Sampler) -> Option<Killed> {
        let s = self.sample(sampler);
        let reason = if self.limits.rss_cap.is_some_and(|cap| s.rss > cap) {
            Killed::Memory
        } else if self.limits.timeout.is_some_and(|t| self.elapsed() >= t) {
            Killed::Time
        } else {
            return None;
        };
        if self.killed().is_some() || self.entry.lock().status.is_some() {
            return None;
        }
        self.kill(reason);
        Some(reason)
    }

    /// Runs [`Child::check`] every `interval` until the child exits, then
    /// reaps it.
    pub fn wait_supervised(
        &mut self,
        sampler: &dyn Sampler,
        interval: Duration,
    ) -> io::Result<Exit> {
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(self.exit(status));
            }
            self.check(sampler);
            // Short sleeps, so an exit is noticed quickly.
            let until = Instant::now() + interval;
            while Instant::now() < until {
                if let Some(status) = self.try_wait()? {
                    return Ok(self.exit(status));
                }
                thread::sleep(interval.min(Duration::from_millis(5)));
            }
        }
    }

    fn exit(&self, status: ExitStatus) -> Exit {
        Exit { status, killed: self.killed(), peak: self.peak, elapsed: self.elapsed() }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        if self.entry.lock().status.is_some() {
            return;
        }
        let _ = self.entry.kill(None);
        let _ = self.wait();
    }
}

/// `cmd`'s arguments, working directory and explicit environment copied
/// onto `to`.
fn copy_command(from: &Command, mut to: Command) -> Command {
    to.args(from.get_args());
    if let Some(d) = from.get_current_dir() {
        to.current_dir(d);
    }
    for (k, v) in from.get_envs() {
        match v {
            Some(v) => to.env(k, v),
            None => to.env_remove(k),
        };
    }
    to
}

/// `cmd` under an address-space cap of `kib` KiB, with core dumps off:
/// `sh -c 'ulimit -v <KiB> || exit 125; ulimit -c 0 2>/dev/null; exec "$@"'
/// slip-mem-limit <program> <args…>`. `exec` keeps the pid, so the process
/// group, the kill and the sampling all reach the program itself.
fn wrap(cmd: &Command, kib: u64) -> Command {
    let mut c = Command::new("sh");
    c.arg("-c")
        .arg(format!(
            "ulimit -v {kib} || exit {ULIMIT_FAILED}; ulimit -c 0 2>/dev/null; exec \"$@\""
        ))
        .arg(WRAPPER_NAME)
        .arg(cmd.get_program());
    copy_command(cmd, c)
}

/// Whether `sh` would be found for `cmd`: on its own `PATH` if it sets one
/// (which is what the spawn searches), else on this process's.
fn shell_available(cmd: &Command) -> bool {
    let explicit =
        cmd.get_envs().find(|(k, _)| *k == "PATH").map(|(_, v)| v.map(ToOwned::to_owned));
    let path = match explicit {
        Some(v) => v,
        None => std::env::var_os("PATH"),
    };
    path.is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("sh").is_file()))
}

/// Its own process group (pgid = pid).
fn configure(cmd: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    cmd
}

/// Sends signal `sig` to the process group led by `pid`. The caller
/// guarantees the leader is not reaped yet, so the id cannot have been
/// reused. Uses the `kill` executable (safe Rust, `forbid(unsafe_code)`),
/// falling back to `sh`'s builtin.
#[cfg(unix)]
pub fn signal_group(pid: u32, sig: i32) -> bool {
    let flag = match sig {
        1 => "-HUP".to_owned(),
        2 => "-INT".to_owned(),
        3 => "-QUIT".to_owned(),
        9 => "-KILL".to_owned(),
        15 => "-TERM".to_owned(),
        n => format!("-{n}"),
    };
    let pg = format!("-{pid}");
    let quiet = |c: &mut Command| {
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()
    };
    let kill_bin = ["/bin/kill", "/usr/bin/kill"]
        .into_iter()
        .find(|p| std::path::Path::new(p).is_file())
        .unwrap_or("kill");
    match quiet(Command::new(kill_bin).args([flag.as_str(), "--", pg.as_str()])) {
        Ok(s) => s.success(),
        Err(_) => quiet(Command::new("sh").args(["-c", &format!("kill {flag} -{pid}")]))
            .is_ok_and(|s| s.success()),
    }
}

#[cfg(not(unix))]
pub fn signal_group(_pid: u32, _sig: i32) -> bool {
    false
}

/// `SIGKILL` to the process group led by `pid`. The caller guarantees the
/// leader is not reaped yet, so the id cannot have been reused.
#[cfg(unix)]
fn kill_group(pid: u32) {
    let _ = signal_group(pid, 9);
}

#[cfg(not(unix))]
fn kill_group(_pid: u32) {}

/// What [`forward_signal_and_wait`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForwardReport {
    /// Live child groups that received the forwarded signal (including spawns
    /// in flight that registered during the wait).
    pub forwarded: usize,
    /// Child pids still running after `grace` that were escalated to `SIGKILL`.
    pub escalated_pids: Vec<u32>,
}

// ----- the table ------------------------------------------------------------

/// The live children of this process: entries between spawn and reap, the
/// spawns in flight, and whether a shutdown has run.
#[derive(Debug)]
struct Table {
    state: Mutex<TableState>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct TableState {
    live: Vec<Arc<Entry>>,
    spawning: usize,
    shutdown: bool,
    /// When `Some(sig)`, a graceful forwarding shutdown is active so late
    /// spawns receive `sig` instead of immediate `SIGKILL`.
    forward_signal: Option<i32>,
    /// Children signalled/killed as they registered after the shutdown began
    /// (spawns that were in flight when it began).
    killed_late: usize,
}

static TABLE: Table = Table::new();

/// A spawn in flight, counted so that a shutdown waits for (and kills) a
/// child whose pid is not known yet. Ended by `spawned` or `failed`.
#[must_use]
#[derive(Debug)]
struct Spawning<'a>(&'a Table);

impl Table {
    const fn new() -> Self {
        Self {
            state: Mutex::new(TableState {
                live: Vec::new(),
                spawning: 0,
                shutdown: false,
                forward_signal: None,
                killed_late: 0,
            }),
            changed: Condvar::new(),
        }
    }

    /// A list and two counters updated under the lock: a poisoned lock
    /// still holds a consistent value.
    fn lock(&self) -> MutexGuard<'_, TableState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin_spawn(&self) -> io::Result<Spawning<'_>> {
        let mut st = self.lock();
        if st.shutdown {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "slip is shutting down"));
        }
        st.spawning += 1;
        Ok(Spawning(self))
    }

    fn remove(&self, pid: u32) {
        let mut st = self.lock();
        st.live.retain(|e| e.pid != pid);
        drop(st);
        self.changed.notify_all();
    }

    fn pids(&self) -> Vec<u32> {
        self.lock().live.iter().map(|e| e.pid).collect()
    }

    /// Sets the shutdown flag, kills the group of every live child
    /// (recording [`Killed::Signal`]), and reaps them, waiting at most
    /// `grace` until none is live and no spawn is in flight; a child spawned
    /// meanwhile is killed as it registers. Returns how many were killed,
    /// the spawns in flight killed as they registered within `grace`
    /// included (§4.1 "A spawn in flight is counted and killed as it
    /// registers").
    fn shutdown(&self, grace: Duration) -> usize {
        let deadline = Instant::now() + grace;
        let entries: Vec<Arc<Entry>> = {
            let mut st = self.lock();
            st.shutdown = true;
            st.forward_signal = None;
            self.changed.notify_all();
            st.live.clone()
        };
        let killed = entries.iter().filter(|e| e.kill(Some(Killed::Signal))).count();
        loop {
            // Reap here, so nothing depends on the owners still polling.
            let live: Vec<Arc<Entry>> = self.lock().live.clone();
            for e in &live {
                if let Ok((_, true)) = e.reap() {
                    self.remove(e.pid);
                }
            }
            let st = self.lock();
            if st.live.is_empty() && st.spawning == 0 {
                return killed + st.killed_late;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return killed + st.killed_late;
            }
            let _ = self
                .changed
                .wait_timeout(st, left.min(Duration::from_millis(10)))
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Sets the shutdown flag, forwards `sig` to the process group of every
    /// live child (and any spawn in flight that registers during `grace`),
    /// and waits up to `grace` for all of them to exit and be reaped. Any
    /// child still alive after `grace` has its group sent `SIGKILL` and is
    /// reaped (bounded by 2 s).
    fn forward_and_wait(&self, sig: i32, grace: Duration) -> ForwardReport {
        let deadline = Instant::now() + grace;
        let entries: Vec<Arc<Entry>> = {
            let mut st = self.lock();
            st.shutdown = true;
            st.forward_signal = Some(sig);
            self.changed.notify_all();
            st.live.clone()
        };
        let forwarded = entries.iter().filter(|e| e.signal(sig)).count();
        loop {
            let live: Vec<Arc<Entry>> = self.lock().live.clone();
            for e in &live {
                if let Ok((_, true)) = e.reap() {
                    self.remove(e.pid);
                }
            }
            let st = self.lock();
            if st.live.is_empty() && st.spawning == 0 {
                return ForwardReport {
                    forwarded: forwarded + st.killed_late,
                    escalated_pids: Vec::new(),
                };
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let _ = self
                .changed
                .wait_timeout(st, left.min(Duration::from_millis(10)))
                .unwrap_or_else(PoisonError::into_inner);
        }
        // Grace expired: switch to immediate SIGKILL for all remaining children.
        let survivors: Vec<Arc<Entry>> = {
            let mut st = self.lock();
            st.forward_signal = None;
            st.live.clone()
        };
        let mut escalated_pids = Vec::new();
        for e in &survivors {
            if e.kill(Some(Killed::Signal)) {
                escalated_pids.push(e.pid);
            }
        }
        let kill_deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let live: Vec<Arc<Entry>> = self.lock().live.clone();
            for e in &live {
                if let Ok((_, true)) = e.reap() {
                    self.remove(e.pid);
                }
            }
            let st = self.lock();
            if st.live.is_empty() && st.spawning == 0 {
                return ForwardReport { forwarded: forwarded + st.killed_late, escalated_pids };
            }
            let left = kill_deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return ForwardReport { forwarded: forwarded + st.killed_late, escalated_pids };
            }
            let _ = self
                .changed
                .wait_timeout(st, left.min(Duration::from_millis(10)))
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// `SIGKILL` to every live group without waiting, and every later spawn
    /// fails. Skipped if the table is locked (by a cleanup stuck holding
    /// it); a child whose entry is locked is skipped likewise.
    fn kill_now(&self) {
        let entries = match self.state.try_lock() {
            Ok(mut st) => {
                st.shutdown = true;
                st.live.clone()
            }
            Err(std::sync::TryLockError::Poisoned(p)) => {
                let mut st = p.into_inner();
                st.shutdown = true;
                st.live.clone()
            }
            Err(std::sync::TryLockError::WouldBlock) => return,
        };
        for e in &entries {
            let mut st = match e.state.try_lock() {
                Ok(st) => st,
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => continue,
            };
            if st.status.is_none() {
                st.killed.get_or_insert(Killed::Signal);
                kill_group(e.pid);
                let _ = st.child.kill();
            }
        }
    }
}

impl Spawning<'_> {
    /// Registers the spawned child, killing it at once if a shutdown started
    /// meanwhile. A late child stays in flight until its kill is counted, so
    /// a shutdown waiting for the spawns in flight counts it.
    fn spawned(self, entry: &Arc<Entry>) {
        let table = self.0;
        let mut st = table.lock();
        st.live.push(Arc::clone(entry));
        let late = st.shutdown;
        let forward = st.forward_signal;
        if !late {
            st.spawning -= 1;
        }
        drop(st);
        if late {
            let acted = match forward {
                Some(sig) => entry.signal(sig),
                None => entry.kill(Some(Killed::Signal)),
            };
            let mut st = table.lock();
            st.spawning -= 1;
            st.killed_late += usize::from(acted);
        }
        table.changed.notify_all();
    }

    fn failed(self) {
        let table = self.0;
        table.lock().spawning -= 1;
        table.changed.notify_all();
    }
}

/// The pids of the live children (spawned and not yet reaped).
pub fn live_children() -> Vec<u32> {
    TABLE.pids()
}

/// Whether [`kill_live_children`] or [`kill_live_children_now`] has run (new
/// spawns fail).
pub fn shutting_down() -> bool {
    TABLE.lock().shutdown
}

/// Kills (`SIGKILL`, by process group, reason [`Killed::Signal`]) every live
/// child, reaps them, waiting at most `grace`, and makes every later spawn
/// fail with `Interrupted`. Called by the signal path (§7) before the tokens
/// are returned. Returns how many children were killed.
pub fn kill_live_children(grace: Duration) -> usize {
    TABLE.shutdown(grace)
}

/// Forwards `sig` to the process group of every live child, waits up to
/// `grace` for all of them to exit and be reaped, and escalates any survivor
/// to `SIGKILL` (WP-524). Every later spawn fails with `Interrupted`.
pub fn forward_signal_and_wait(sig: i32, grace: Duration) -> ForwardReport {
    TABLE.forward_and_wait(sig, grace)
}

/// `SIGKILL` to every live child's group without waiting for anything, and
/// every later spawn fails: a second signal, or the time bound of §7.
pub fn kill_live_children_now() {
    TABLE.kill_now();
}

// ----- ETXTBSY spawn retry --------------------------------------------------

/// Maximum time [`retry_etxtbsy`] retries a transient `ETXTBSY` ("Text file
/// busy", Unix errno 26) before returning the error.
pub const ETXTBSY_RETRY_BUDGET: Duration = Duration::from_secs(2);

/// Whether `err` is Unix `ETXTBSY` ("Text file busy", os error 26).
pub fn is_etxtbsy(err: &io::Error) -> bool {
    const ETXTBSY: i32 = 26;
    err.kind() == io::ErrorKind::ExecutableFileBusy
        || (cfg!(unix) && err.raw_os_error() == Some(ETXTBSY))
}

/// Retries `op` with a short exponential backoff (5 ms -> 10 ms -> 20 ms ->
/// 40 ms -> 50 ms, up to [`ETXTBSY_RETRY_BUDGET`]) whenever it fails with
/// `ETXTBSY` ("Text file busy", os error 26).
///
/// In a multi-threaded process (such as a Rust test binary), one thread may
/// write and close an executable script while another thread forks; the child
/// transiently inherits the write descriptor until `exec`, causing an
/// immediate `exec` of that script to fail with `ETXTBSY`. Any other error
/// (including `ENOENT` or `EACCES`) is returned immediately without sleeping.
pub fn retry_etxtbsy<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let deadline = Instant::now() + ETXTBSY_RETRY_BUDGET;
    let mut delay = Duration::from_millis(5);
    loop {
        match op() {
            Err(e) if is_etxtbsy(&e) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(e);
                }
                thread::sleep(delay.min(left));
                delay = (delay * 2).min(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

/// A command that runs `program`, for [`Child::spawn_command`]. A library that
/// starts a program of the user's takes it from here, so that this crate stays
/// the only one that makes processes.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    Command::new(program)
}

/// [`Command::spawn`] wrapped in [`retry_etxtbsy`].
pub fn spawn_retry_etxtbsy(cmd: &mut Command) -> io::Result<std::process::Child> {
    retry_etxtbsy(|| cmd.spawn())
}

/// [`Command::status`] wrapped in [`retry_etxtbsy`].
pub fn status_retry_etxtbsy(cmd: &mut Command) -> io::Result<ExitStatus> {
    retry_etxtbsy(|| cmd.status())
}

/// [`Command::output`] wrapped in [`retry_etxtbsy`].
pub fn output_retry_etxtbsy(cmd: &mut Command) -> io::Result<Output> {
    retry_etxtbsy(|| cmd.output())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt as _;

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.args(["-c", script]);
        c
    }

    fn sleeper() -> Command {
        sh("sleep 30; :")
    }

    /// WP-524: `forward_and_wait` forwards the signal to the child's process
    /// group, waits at most `grace`, and escalates to `SIGKILL` for any child
    /// (and its group descendants) that ignores the forwarded signal. Kills
    /// the unbounded-wait mutant. Synchronises on a ready line on stdout.
    #[test]
    fn wp524_forward_and_wait_escalates_stubborn_group_after_grace() {
        use std::io::{BufRead as _, BufReader};
        static T: Table = Table::new();
        let script = "trap '' TERM; sleep 60 & g=$!; printf '%s %s\\n' \"$$\" \"$g\"; wait";
        let mut child = Child::spawn_in(&T, &sh(script), Io::piped(), &Limits::default()).unwrap();
        let child_pid = child.id();
        let mut reader = BufReader::new(child.take_stdout().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let nums: Vec<u32> =
            line.split_whitespace().filter_map(|w| w.parse::<u32>().ok()).collect();
        assert_eq!(nums.len(), 2, "unexpected ready line: {line:?}");
        let (p1, p2) = (nums[0], nums[1]);
        assert_eq!(p1, child_pid);

        let started = Instant::now();
        let report = T.forward_and_wait(15, Duration::from_millis(200));
        let elapsed = started.elapsed();
        assert_eq!(report.forwarded, 1, "{report:?}");
        assert_eq!(report.escalated_pids, vec![child_pid], "{report:?}");
        assert!(
            elapsed < Duration::from_secs(5),
            "forward_and_wait should finish promptly after 200 ms grace, took {elapsed:?}"
        );
        let proc_alive = |p: u32| -> bool {
            let Ok(text) = std::fs::read_to_string(format!("/proc/{p}/stat")) else {
                return false;
            };
            let Some((_, rest)) = text.rsplit_once(')') else {
                return false;
            };
            rest.split_whitespace().next() != Some("Z")
        };
        let gone_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < gone_deadline {
            if !proc_alive(p1) && !proc_alive(p2) {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!proc_alive(p1), "leader {p1} survived");
        assert!(!proc_alive(p2), "grandchild {p2} survived");
        drop(child);
    }

    /// §4 "Table", §7: the shutdown kills a registered child's whole group
    /// and reaps it although nobody else polls; a spawn in flight when it
    /// starts is killed as it registers; later spawns fail. (A private
    /// table: the global one is shared with the other tests.)
    #[test]
    fn shutdown_kills_and_reaps_live_children() {
        static T: Table = Table::new();
        let mut first = Child::spawn_in(&T, &sleeper(), Io::null(), &Limits::default()).unwrap();
        let late = T.begin_spawn().unwrap();
        let late = thread::spawn(move || {
            // Wait deterministically until `T.shutdown` sets `shutdown = true`
            // (WP-235: no ordering sleep).
            let st = T
                .changed
                .wait_while(T.lock(), |st| !st.shutdown)
                .unwrap_or_else(PoisonError::into_inner);
            drop(st);
            let c = sleeper().stdin(Stdio::null()).process_group_spawn();
            let entry = Arc::new(Entry {
                pid: c.id(),
                state: Mutex::new(EntryState { child: c, status: None, killed: None }),
            });
            late.spawned(&entry);
            entry
        });
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            // Grace (~10 min) is far above the 60 s hang backstop so a broken
            // early-exit condition fails deterministically instead of racing
            // the backstop (WP-235 N-5).
            let _ = tx.send(T.shutdown(Duration::from_mins(10)));
        });
        let killed = rx
            .recv_timeout(Duration::from_mins(1))
            .expect("Table::shutdown hung (did not finish within 60s)");
        // The registered child and the late one (§4.1 "A spawn in flight
        // is counted and killed as it registers").
        assert_eq!(killed, 2);
        assert!(T.pids().is_empty());
        let late = late.join().unwrap();
        assert_eq!(late.lock().status.and_then(|s| s.signal()), Some(9));
        assert_eq!(late.lock().killed, Some(Killed::Signal));
        let s = first.try_wait().unwrap().unwrap();
        assert_eq!(s.signal(), Some(9));
        assert_eq!(first.killed(), Some(Killed::Signal));
        let refused = Child::spawn_in(&T, &sleeper(), Io::null(), &Limits::default())
            .map(|_| ())
            .unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::Interrupted);
    }

    /// §4.1 "A spawn in flight is counted and killed as it registers", §7.1
    /// (`killed K` of the signal line): a child whose spawn began before the
    /// shutdown and registers after it is in the count the shutdown returns,
    /// not only killed. The interleaving is forced: the spawn is begun, the
    /// shutdown starts, and only then does the child register. This is the
    /// signal line's `killed 3 child process(es)` for five killed children
    /// (WP-377).
    #[test]
    fn shutdown_counts_a_spawn_in_flight() {
        static T: Table = Table::new();
        let late = T.begin_spawn().unwrap();
        let late = thread::spawn(move || {
            let st = T
                .changed
                .wait_while(T.lock(), |st| !st.shutdown)
                .unwrap_or_else(PoisonError::into_inner);
            drop(st);
            let c = sleeper().stdin(Stdio::null()).process_group_spawn();
            let entry = Arc::new(Entry {
                pid: c.id(),
                state: Mutex::new(EntryState { child: c, status: None, killed: None }),
            });
            late.spawned(&entry);
            entry
        });
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(T.shutdown(Duration::from_mins(10)));
        });
        let killed = rx
            .recv_timeout(Duration::from_mins(1))
            .expect("Table::shutdown hung (did not finish within 60s)");
        assert_eq!(killed, 1, "the spawn in flight is counted");
        let late = late.join().unwrap();
        assert_eq!(late.lock().status.and_then(|s| s.signal()), Some(9));
        assert_eq!(late.lock().killed, Some(Killed::Signal));
        assert!(T.pids().is_empty());
    }

    /// §7.1 `killed K`: a child already reaped when the shutdown starts (its
    /// owner reaped it and has not yet removed it from the table) is not
    /// signalled, so it is not counted.
    #[test]
    fn shutdown_does_not_count_a_reaped_child() {
        static T: Table = Table::new();
        let child = Child::spawn_in(&T, &sh(":"), Io::null(), &Limits::default()).unwrap();
        // Reaped through the entry only, as `try_wait` does before it
        // removes the pid from the table.
        while child.entry.reap().unwrap().0.is_none() {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(T.pids(), [child.id()]);
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(T.shutdown(Duration::from_mins(10)));
        });
        // The owner removes it once the shutdown has started.
        let st = T
            .changed
            .wait_while(T.lock(), |st| !st.shutdown)
            .unwrap_or_else(PoisonError::into_inner);
        drop(st);
        T.remove(child.id());
        let killed = rx
            .recv_timeout(Duration::from_mins(1))
            .expect("Table::shutdown hung (did not finish within 60s)");
        assert_eq!(killed, 0);
        assert_eq!(child.killed(), None);
    }

    /// Starts a shutdown of `t` (10 min grace) on its own thread and returns
    /// once it has begun; the count arrives on the receiver.
    fn begin_shutdown(t: &'static Table) -> std::sync::mpsc::Receiver<usize> {
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(t.shutdown(Duration::from_mins(10)));
        });
        let st = t
            .changed
            .wait_while(t.lock(), |st| !st.shutdown)
            .unwrap_or_else(PoisonError::into_inner);
        drop(st);
        rx
    }

    /// Polls (bounded, 60 s) until a late child is in `t`'s live list and
    /// returns `spawning` then. `spawned` does not notify before its kill, so
    /// this polls the table rather than waiting on `changed`.
    fn registered(t: &Table) -> usize {
        let end = Instant::now() + Duration::from_mins(1);
        loop {
            let st = t.lock();
            if !st.live.is_empty() {
                return st.spawning;
            }
            drop(st);
            assert!(Instant::now() < end, "the late child never registered");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// A child of `script` in its own group, as a table entry not yet
    /// registered.
    fn late_entry(script: &str) -> Arc<Entry> {
        let c = sh(script).stdin(Stdio::null()).process_group_spawn();
        Arc::new(Entry {
            pid: c.id(),
            state: Mutex::new(EntryState { child: c, status: None, killed: None }),
        })
    }

    /// §4.1 "A spawn in flight is counted and killed as it registers"
    /// (WP-377): a late spawn stays in flight until its kill is counted. The
    /// late entry's lock is held here, so `spawned` registers the child and
    /// then blocks in its kill; `spawning` must still be 1 then, so the
    /// shutdown cannot return its count before the kill is in it.
    #[test]
    fn shutdown_waits_for_a_late_kill_to_be_counted() {
        static T: Table = Table::new();
        let late = T.begin_spawn().unwrap();
        let rx = begin_shutdown(&T);
        let entry = late_entry("sleep 30; :");
        let guard = entry.lock();
        let e2 = Arc::clone(&entry);
        let h = thread::spawn(move || late.spawned(&e2));
        let spawning = registered(&T);
        drop(guard);
        h.join().unwrap();
        assert_eq!(spawning, 1, "a late spawn left flight before its kill was counted");
        let killed = rx
            .recv_timeout(Duration::from_mins(1))
            .expect("Table::shutdown hung (did not finish within 60s)");
        assert_eq!(killed, 1);
        assert_eq!(entry.lock().killed, Some(Killed::Signal));
    }

    /// §7.1 `killed K` (WP-377): a late child its owner reaped before the
    /// late kill reached it is not signalled, so it is not counted. The
    /// late entry's lock is held while `spawned` registers the child; the
    /// child is reaped under that lock (as `Entry::reap` does) before the
    /// kill can run.
    #[test]
    fn shutdown_does_not_count_a_late_child_reaped_before_its_kill() {
        static T: Table = Table::new();
        let late = T.begin_spawn().unwrap();
        let rx = begin_shutdown(&T);
        let entry = late_entry(":");
        let mut guard = entry.lock();
        let e2 = Arc::clone(&entry);
        let h = thread::spawn(move || late.spawned(&e2));
        let _ = registered(&T);
        let s = guard.child.wait().unwrap();
        guard.status = Some(s);
        drop(guard);
        h.join().unwrap();
        T.remove(entry.pid);
        let killed = rx
            .recv_timeout(Duration::from_mins(1))
            .expect("Table::shutdown hung (did not finish within 60s)");
        assert_eq!(killed, 0, "a late child reaped before its kill was counted");
        assert_eq!(entry.lock().killed, None);
    }

    /// §4.1, WP-377: the forced late-spawn interleaving of
    /// `shutdown_counts_a_spawn_in_flight`, repeated with busy threads to
    /// raise preemption between `spawned`'s registration and its kill.
    /// Every round's shutdown counts the late child.
    ///
    /// A stress run, ignored by default: its busy threads cost about 2 CPU-s,
    /// and the two lock-forced tests above kill the ordering mutants on every
    /// run. Run it on demand with
    /// `cargo test -p slip_exec --lib -- --ignored shutdown_counts_a_spawn_in_flight_every_round`.
    #[test]
    #[ignore = "stress run on demand; the lock-forced ordering tests run by default"]
    fn shutdown_counts_a_spawn_in_flight_every_round() {
        const ROUNDS: usize = 200;
        let stop = Arc::new(AtomicBool::new(false));
        let busy: Vec<_> = (0..4)
            .map(|_| {
                let stop = Arc::clone(&stop);
                thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        std::hint::spin_loop();
                    }
                })
            })
            .collect();
        let mut wrong = 0;
        for _ in 0..ROUNDS {
            let t: &'static Table = Box::leak(Box::new(Table::new()));
            let late = t.begin_spawn().unwrap();
            let h = thread::spawn(move || {
                let st = t
                    .changed
                    .wait_while(t.lock(), |st| !st.shutdown)
                    .unwrap_or_else(PoisonError::into_inner);
                drop(st);
                let entry = late_entry("sleep 30; :");
                late.spawned(&entry);
                entry
            });
            let killed = t.shutdown(Duration::from_mins(1));
            let entry = h.join().unwrap();
            assert_eq!(entry.lock().killed, Some(Killed::Signal));
            if killed != 1 {
                wrong += 1;
            }
        }
        stop.store(true, Ordering::Relaxed);
        for b in busy {
            b.join().unwrap();
        }
        assert_eq!(wrong, 0, "{wrong} of {ROUNDS} rounds miscounted the late child");
    }

    /// §7: the immediate kill reaches every group and refuses later spawns.
    #[test]
    fn kill_now_kills_without_waiting() {
        static T: Table = Table::new();
        let mut a = Child::spawn_in(&T, &sleeper(), Io::null(), &Limits::default()).unwrap();
        T.kill_now();
        assert_eq!(a.wait().unwrap().signal(), Some(9));
        assert_eq!(a.killed(), Some(Killed::Signal));
        assert!(Child::spawn_in(&T, &sleeper(), Io::null(), &Limits::default()).is_err());
    }

    trait SpawnGroup {
        fn process_group_spawn(&mut self) -> std::process::Child;
    }
    impl SpawnGroup for Command {
        fn process_group_spawn(&mut self) -> std::process::Child {
            configure(self).spawn().unwrap()
        }
    }
}
