//! What a long run says of itself while it goes on
//! (`spec/landed/migrate/WP-1009.md`).
//!
//! A run is a row of steps. A step begins where the one before it ends, so
//! every second of the run is one step's. The command starts a [`Run`] on its
//! thread, and [`begin`] and the other free functions say where it is. On a
//! thread without a run they do nothing: a worker process, and a command that
//! starts none, print what they always did.
//!
//! [`Steps`] makes the lines from times that its caller gives it. [`Run`] has
//! the clock, the one thread and the two files.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Seek as _, Write as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use slip_model::json::{self, Value};

use crate::process::Sample;
use crate::signals;

/// How often a step that goes on says how far it is.
pub const EVERY: Duration = Duration::from_secs(30);
/// When a job is first named as a slow one, and how often after that.
pub const SLOW: Duration = Duration::from_mins(1);
pub const SLOW_AGAIN: Duration = Duration::from_mins(5);
/// How often the thread looks whether a line is due.
const LOOK: Duration = Duration::from_secs(1);
/// How long the signal path waits for a thread that is writing a line.
const PATIENCE: Duration = Duration::from_secs(1);

// ----- the lines ----------------------------------------------------------------

/// One line, without its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// For the log, and for standard error only with `-v`.
    pub detail: bool,
}

/// The resident size of the top process and its largest so far, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Memory {
    pub now: u64,
    pub peak: u64,
}

impl Memory {
    /// From `/proc/self/status`; `None` where that says nothing.
    pub fn read() -> Option<Self> {
        let text = std::fs::read_to_string("/proc/self/status").ok()?;
        let Sample { rss, hwm, .. } = Sample::from_proc_status(&text);
        (rss != 0).then_some(Self { now: rss, peak: hwm.max(rss) })
    }
}

fn mib(bytes: u64) -> u64 {
    bytes.div_ceil(1 << 20)
}

fn top(memory: Option<Memory>) -> String {
    memory.map_or_else(String::new, |m| format!(", top process {} MiB", mib(m.now)))
}

/// A step that has ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    pub name: String,
    /// How many of what it was about.
    pub count: Option<(u64, &'static str)>,
    pub took: Duration,
    /// Of the top process when it ended.
    pub memory: Option<Memory>,
}

/// How a step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Done,
    Failed,
}

#[derive(Debug)]
struct Going {
    phase: &'static str,
    file: String,
    since: Duration,
    /// When it is named as slow, the next time.
    slow_at: Duration,
}

#[derive(Debug)]
struct Open {
    name: String,
    count: Option<u64>,
    what: &'static str,
    since: Duration,
    next: Duration,
    /// What is done of `count`; `None` while nobody counts.
    done: Option<Arc<AtomicU64>>,
    /// Whether it has jobs, so that a line says how many run.
    jobs: bool,
    /// It has failed, whatever ends it ([`failed`]).
    failed: bool,
}

/// The steps of a run. All times are since the run began.
#[derive(Debug, Default)]
pub struct Steps {
    open: Option<Open>,
    ended: Vec<Ended>,
    going: BTreeMap<u64, Going>,
    next_job: u64,
    /// How often each group of steps was entered ([`Steps::next`]).
    rounds: BTreeMap<String, u64>,
}

impl Steps {
    /// `of` begins once more: `<of> #` in the name of a step has its number.
    pub fn next(&mut self, of: &str) {
        *self.rounds.entry(of.to_owned()).or_default() += 1;
    }

    fn name(&self, name: &str) -> String {
        let Some((of, rest)) = name.split_once('#') else { return name.to_owned() };
        let round = self.rounds.get(of.trim_end()).copied().unwrap_or(1);
        format!("{of}{round}{rest}")
    }

    /// Ends the open step and begins `name`, which is about `count` of `what`.
    pub fn begin(
        &mut self,
        name: &str,
        count: Option<u64>,
        what: &'static str,
        now: Duration,
        memory: Option<Memory>,
    ) -> Vec<Line> {
        let mut lines = self.close(End::Done, now, memory);
        let name = self.name(name);
        let of = count.map_or_else(String::new, |n| format!(": {n} {what}"));
        lines.push(self.line_of(&name, &format!("start{of}")));
        let next = now + EVERY;
        let (done, jobs, failed) = (None, false, false);
        self.open = Some(Open { name, count, what, since: now, next, done, jobs, failed });
        lines
    }

    /// The open step is about `count`.
    pub fn count(&mut self, count: u64) {
        if let Some(open) = &mut self.open {
            open.count = Some(count);
        }
    }

    /// The open step has failed because of `why`. What ends it says so.
    pub fn failed(&mut self, why: &str) -> Line {
        if let Some(open) = &mut self.open {
            open.failed = true;
        }
        self.note(&format!("failed: {why}"))
    }

    /// What counts the open step from now on.
    pub fn counter(&mut self) -> Counter {
        Counter(self.open.as_mut().map(|open| Arc::clone(open.done.get_or_insert_default())))
    }

    /// A job of the open step that is about `file` has begun.
    pub fn job(&mut self, phase: &'static str, file: &[u8], now: Duration) -> u64 {
        let _ = self.counter();
        if let Some(open) = &mut self.open {
            open.jobs = true;
        }
        let (id, file) = (self.next_job, String::from_utf8_lossy(file).into_owned());
        self.next_job += 1;
        self.going.insert(id, Going { phase, file, since: now, slow_at: now + SLOW });
        id
    }

    /// Job `id` has ended with `said`; `last`: its file needs no other job.
    pub fn job_ended(&mut self, id: u64, last: bool, said: &str, now: Duration) -> Option<Line> {
        let job = self.going.remove(&id)?;
        if last {
            self.counter().add();
        }
        let took = now.saturating_sub(job.since).as_secs_f64();
        Some(self.note(&format!("{} {}: {took:.1} s, {said}", job.phase, job.file)))
    }

    /// Something that explains the open step.
    pub fn note(&self, text: &str) -> Line {
        let name = self.open.as_ref().map_or("", |open| &open.name);
        Line { detail: true, ..self.line_of(name, text) }
    }

    // A path can have a line end in it.
    #[allow(clippy::unused_self, reason = "every line of the steps is made here")]
    fn line_of(&self, name: &str, text: &str) -> Line {
        let text = format!("slip: [{name}] {text}").replace(char::is_control, "?");
        Line { text, detail: false }
    }

    /// The lines that are due: of the open step, and of each slow job.
    pub fn due(&mut self, now: Duration, memory: impl FnOnce() -> Option<Memory>) -> Vec<Line> {
        let mut texts = Vec::new();
        let Some(open) = &mut self.open else { return Vec::new() };
        if now >= open.next {
            open.next = now + EVERY;
            let mut text = String::new();
            if let (Some(done), Some(count)) = (&open.done, open.count) {
                text = format!("{} of {count}, ", done.load(Ordering::Relaxed));
            }
            if open.jobs {
                let _ = write!(text, "{} running, ", self.going.len());
            }
            let took = now.saturating_sub(open.since).as_secs();
            texts.push(format!("{text}{took} s{}", top(memory())));
        }
        for job in self.going.values_mut().filter(|job| now >= job.slow_at) {
            job.slow_at = now + SLOW_AGAIN;
            let took = now.saturating_sub(job.since).as_secs();
            texts.push(format!("still running after {took} s: {}", job.file));
        }
        let name = self.open.as_ref().map_or("", |open| &open.name);
        texts.iter().map(|text| self.line_of(name, text)).collect()
    }

    /// Ends the open step.
    fn close(&mut self, end: End, now: Duration, memory: Option<Memory>) -> Vec<Line> {
        let Some(open) = self.open.take() else { return Vec::new() };
        self.going.clear();
        let end = if open.failed { End::Failed } else { end };
        let took = now.saturating_sub(open.since);
        let done = open.done.as_ref().map(|done| done.load(Ordering::Relaxed));
        let mut text = match (end, open.count, done) {
            (End::Done, Some(n), _) => format!("done: {n} {}, ", open.what),
            (End::Done, None, _) => "done: ".into(),
            (End::Failed, Some(n), Some(done)) => format!("failed: {done} of {n}, "),
            (End::Failed, ..) => "failed: ".into(),
        };
        let _ = write!(text, "{:.1} s{}", took.as_secs_f64(), top(memory));
        let line = self.line_of(&open.name, &text);
        let count = open.count.map(|n| (n, open.what));
        self.ended.push(Ended { name: open.name, count, took, memory });
        vec![line]
    }

    /// A signal ends the run: which step it was in, and what ran.
    fn interrupted(&mut self, now: Duration, memory: Option<Memory>) -> Vec<Line> {
        let Some(open) = &self.open else { return Vec::new() };
        let since = |at: Duration| now.saturating_sub(at).as_secs_f64();
        let ran = |job: &Going| {
            self.note(&format!(
                "{} {}: {:.1} s, interrupted",
                job.phase,
                job.file,
                since(job.since)
            ))
        };
        let mut lines: Vec<_> = self.going.values().map(ran).collect();
        let text = format!("slip: interrupted in [{}] after {:.1} s", open.name, since(open.since));
        lines.push(Line { text, detail: false });
        self.close(End::Failed, now, memory);
        lines
    }

    pub fn ended(&self) -> &[Ended] {
        &self.ended
    }

    /// The step times as JSON. Neither a path nor a name of the source is in it.
    pub fn times(&self, end: &str, total: Duration) -> Value {
        let size = |bytes: Option<u64>| bytes.map_or(Value::Null, |b| Value::Int(mib(b).into()));
        let step = |step: &Ended| {
            object([
                ("name", Value::Str(step.name.clone())),
                ("count", step.count.map_or(Value::Null, |(n, _)| Value::Int(n.into()))),
                ("of", step.count.map_or(Value::Null, |(_, what)| Value::Str(what.into()))),
                ("wall_s", seconds(step.took)),
                ("top_process_mib", size(step.memory.map(|m| m.now))),
            ])
        };
        let last = self.ended.last();
        object([
            ("version", Value::Int(1)),
            ("end", Value::Str(end.into())),
            ("last_step", last.map_or(Value::Null, |step| Value::Str(step.name.clone()))),
            ("wall_s", seconds(total)),
            ("top_process_peak_mib", size(last.and_then(|step| step.memory).map(|m| m.peak))),
            ("steps", Value::Array(self.ended.iter().map(step).collect())),
        ])
    }
}

fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Object(fields.map(|(key, value)| (key.to_owned(), value)).into())
}

/// In milliseconds, so that the text has no long tail.
fn seconds(d: Duration) -> Value {
    Value::Float((d.as_secs_f64() * 1000.0).round() / 1000.0)
}

/// Counts what is done of a step. Any thread may add.
#[derive(Debug, Clone, Default)]
pub struct Counter(Option<Arc<AtomicU64>>);

impl Counter {
    pub fn add(&self) {
        if let Some(done) = &self.0 {
            done.fetch_add(1, Ordering::Relaxed);
        }
    }
}

// ----- the run --------------------------------------------------------------------

/// Where the lines of a run go.
#[derive(Debug, Clone, Default)]
pub struct To {
    /// No line goes to standard error.
    pub quiet: bool,
    /// Details go to standard error too.
    pub verbose: bool,
    /// The log and the step times. They are written anew ([`Run::write_files`]).
    pub log: Option<PathBuf>,
    /// The first line of the log until [`describe`] has a better one.
    pub first: String,
    pub times: Option<PathBuf>,
}

#[derive(Debug)]
struct State {
    steps: Steps,
    log: Option<File>,
    /// Whether the two files are those of this run ([`Run::write_files`]).
    files: bool,
    /// The lines of the log so far, until its first one is known ([`describe`]).
    /// `None` also where there is to be no log.
    early: Option<Vec<String>>,
    /// Nothing is said after the end.
    over: bool,
}

#[derive(Debug)]
struct Shared {
    began: Instant,
    to: To,
    state: Mutex<State>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same for the signal path, which has not all the time.
    fn lock_soon(&self) -> Option<MutexGuard<'_, State>> {
        let since = Instant::now();
        loop {
            match self.state.try_lock() {
                Ok(state) => return Some(state),
                Err(TryLockError::Poisoned(state)) => return Some(state.into_inner()),
                Err(TryLockError::WouldBlock) if since.elapsed() >= PATIENCE => return None,
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    fn say(&self, state: &mut State, lines: impl IntoIterator<Item = Line>) {
        let mut shown = String::new();
        for line in lines {
            if !self.to.quiet && (!line.detail || self.to.verbose) {
                shown += &line.text;
                shown.push('\n');
            }
            state.write(&line.text);
        }
        if !shown.is_empty() {
            let _ = std::io::stderr().write_all(shown.as_bytes());
        }
    }

    /// Does `with` for the steps, unless the run is over.
    fn tell<T: Default>(&self, with: impl FnOnce(&mut Steps, Duration) -> (Vec<Line>, T)) -> T {
        let mut state = self.lock();
        if state.over {
            return T::default();
        }
        let (lines, answer) = with(&mut state.steps, self.began.elapsed());
        self.say(&mut state, lines);
        answer
    }

    fn look(&self) {
        let mut state = self.lock();
        if state.over {
            return;
        }
        let lines = state.steps.due(self.began.elapsed(), Memory::read);
        self.say(&mut state, lines);
    }

    /// The end: `end` for the step times. `closing` are the last lines.
    fn end(
        &self,
        state: Option<MutexGuard<'_, State>>,
        end: &str,
        closing: impl FnOnce(&mut Steps, Duration, Option<Memory>) -> Vec<Line>,
    ) {
        let Some(mut state) = state else { return };
        if std::mem::replace(&mut state.over, true) {
            return;
        }
        let (now, memory) = (self.began.elapsed(), Memory::read());
        let lines = closing(&mut state.steps, now, memory);
        self.say(&mut state, lines);
        if let Some(path) = self.to.times.as_ref().filter(|_| state.files)
            && let Ok(text) = json::write_pretty(&state.steps.times(end, now))
        {
            let _ = std::fs::write(path, text);
        }
    }

    fn interrupted(&self) {
        self.end(self.lock_soon(), "interrupted", Steps::interrupted);
    }
}

impl State {
    /// A log that cannot be written does not end the run.
    fn write(&mut self, text: &str) {
        if self.log.is_none() && self.early.is_none() {
            return;
        }
        let line = format!("{} {text}\n", clock(SystemTime::now()));
        if let Some(log) = &mut self.log {
            let _ = log.write_all(line.as_bytes());
        }
        if let Some(early) = &mut self.early {
            early.push(line);
        }
    }

    /// Begins the two files anew, the log with the lines that there are.
    fn write_files(&mut self, to: &To) {
        if self.over || std::mem::replace(&mut self.files, true) {
            return;
        }
        if let Some(times) = &to.times {
            // Those of an earlier run are not of this one.
            let _ = std::fs::remove_file(times);
        }
        self.log = to.log.as_ref().and_then(|path| File::create(path).ok());
        match (&mut self.log, &self.early) {
            (Some(log), Some(early)) => {
                let _ = log.write_all(early.concat().as_bytes());
            }
            _ => self.early = None,
        }
    }

    /// Writes the log again with another first line.
    fn first(&mut self, line: String) {
        let Some(log) = &mut self.log else { return };
        let Some(mut early) = self.early.take() else { return };
        early[0] = line;
        let _ = log.rewind();
        let _ = log.write_all(early.concat().as_bytes());
        let end = log.stream_position();
        let _ = end.and_then(|end| log.set_len(end));
    }
}

/// `HH:MM:SS` of the day, UTC.
fn clock(at: SystemTime) -> String {
    let s = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// The day, UTC, as `YYYY-MM-DD` (Hinnant's `civil_from_days`).
fn day(at: SystemTime) -> String {
    let z = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) / 86_400 + 719_468;
    let (era, of_era) = (z / 146_097, z % 146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = year + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}", of_year - (153 * shifted + 2) / 5 + 1)
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}

fn current() -> Option<Arc<Shared>> {
    CURRENT.with(|run| run.borrow().clone())
}

/// A run that says where it is, on the thread that started it, until it is
/// finished or dropped.
#[derive(Debug)]
pub struct Run {
    shared: Arc<Shared>,
    before: Option<Arc<Shared>>,
    thread: Option<(Sender<()>, JoinHandle<()>)>,
}

impl Run {
    /// It touches no file before [`Run::write_files`].
    pub fn start(to: To) -> Self {
        let first = || vec![first_line(&to.first, SystemTime::now())];
        let early = to.log.as_ref().map(|_| first());
        let steps = Steps::default();
        let state = State { steps, log: None, files: false, early, over: false };
        let shared = Arc::new(Shared { began: Instant::now(), to, state: Mutex::new(state) });
        let (stop, stopped) = mpsc::channel();
        let of_thread = Arc::clone(&shared);
        let thread = std::thread::Builder::new().name("slip-progress".into()).spawn(move || {
            while stopped.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {
                of_thread.look();
            }
        });
        let before = CURRENT.with(|run| run.replace(Some(Arc::clone(&shared))));
        Self { shared, before, thread: thread.ok().map(|thread| (stop, thread)) }
    }

    /// The run writes its two files from here on; the lines so far are in the log.
    /// Another run can be writing them until this one has the store. So a run that
    /// does not get it leaves them as they are.
    pub fn write_files(&self) {
        self.shared.lock().write_files(&self.shared.to);
    }

    /// What the signal path does for the run, before anything else of its
    /// cleanup.
    pub fn on_signal(&self) -> impl FnOnce() + Send + 'static {
        let shared = Arc::clone(&self.shared);
        move || shared.interrupted()
    }

    /// The run ends: with exit status `Some`, or because its last step failed.
    pub fn finish(self, exit: Option<u8>) {
        self.close(exit);
    }

    fn close(&self, exit: Option<u8>) {
        if signals::interrupted().is_some() {
            return self.shared.interrupted();
        }
        let end = exit.map_or_else(|| "failure".to_owned(), |code| format!("exit {code}"));
        let how = if exit.is_some() { End::Done } else { End::Failed };
        self.shared.end(Some(self.shared.lock()), &end, |steps, now, memory| {
            let mut lines = steps.close(how, now, memory);
            let text = format!("slip: end of the run: {end}, {:.1} s", now.as_secs_f64());
            lines.push(Line { text, detail: true });
            lines
        });
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.close(None);
        CURRENT.with(|run| *run.borrow_mut() = self.before.take());
        if let Some((stop, thread)) = self.thread.take() {
            drop(stop);
            let _ = thread.join();
        }
    }
}

// ----- what the code of a run calls -------------------------------------------------

/// The first line of the log, which says when the run began.
fn first_line(text: &str, began: SystemTime) -> String {
    let (text, at) = (text.replace(char::is_control, "?"), clock(began));
    format!("{at} {text}, started {} {at} UTC\n", day(began))
}

/// The first line of the log is `text`, and when the run began.
pub fn describe(text: &str) {
    let Some(run) = current() else { return };
    let began = SystemTime::now().checked_sub(run.began.elapsed()).unwrap_or(UNIX_EPOCH);
    run.lock().first(first_line(text, began));
}

/// `of` begins once more ([`Steps::next`]).
pub fn next(of: &str) {
    if let Some(run) = current() {
        run.tell(|steps, _| (Vec::new(), steps.next(of)));
    }
}

/// The step `name` begins, and the one before it ends. It is about `count` of
/// `what`.
pub fn begin(name: &str, count: usize, what: &'static str) {
    if let Some(run) = current() {
        run.tell(|steps, now| {
            (steps.begin(name, Some(count as u64), what, now, Memory::read()), ())
        });
    }
}

/// The same for a step that knows its count only later ([`count`]).
pub fn begin_uncounted(name: &str, what: &'static str) {
    if let Some(run) = current() {
        run.tell(|steps, now| (steps.begin(name, None, what, now, Memory::read()), ()));
    }
}

/// The step is about `count`.
pub fn count(count: usize) {
    if let Some(run) = current() {
        run.tell(|steps, _| (Vec::new(), steps.count(count as u64)));
    }
}

/// Counts what is done of the step from here on.
pub fn counter() -> Counter {
    current().map_or_else(Counter::default, |run| run.tell(|s, _| (Vec::new(), s.counter())))
}

/// A line that explains the step, for the log.
pub fn note(text: impl FnOnce() -> String) {
    if let Some(run) = current() {
        let text = text();
        run.tell(|steps, _| (vec![steps.note(&text)], ()));
    }
}

/// The run ends because of `why`, and the step it is in has failed. The log has
/// the reason.
pub fn failed(why: impl FnOnce() -> String) {
    if let Some(run) = current() {
        let why = why();
        run.tell(|steps, _| (vec![steps.failed(&why)], ()));
    }
}

/// The jobs of the step, for any thread.
pub fn jobs() -> Jobs {
    Jobs(current())
}

#[derive(Debug, Clone, Default)]
pub struct Jobs(Option<Arc<Shared>>);

impl Jobs {
    /// A job about `file` begins.
    pub fn begin(&self, phase: &'static str, file: &[u8]) -> Job {
        let id = |run: &Arc<Shared>| {
            let id = run.tell(|steps, now| (Vec::new(), Some(steps.job(phase, file, now))));
            Some((Arc::clone(run), id?))
        };
        Job(self.0.as_ref().and_then(id))
    }

    /// [`note`], for any thread.
    pub fn note(&self, text: impl FnOnce() -> String) {
        if let Some(run) = &self.0 {
            let text = text();
            run.tell(|steps, _| (vec![steps.note(&text)], ()));
        }
    }
}

/// A job that goes on. One that is dropped without [`Job::end`] is forgotten,
/// unless a signal ended it: the last lines name it.
#[derive(Debug, Default)]
pub struct Job(Option<(Arc<Shared>, u64)>);

impl Job {
    /// It has ended with what `said` says; `last`: its file is done.
    pub fn end(mut self, last: bool, said: impl FnOnce() -> String) {
        if let Some((run, id)) = self.0.take() {
            let said = said();
            run.tell(|steps, now| {
                (steps.job_ended(id, last, &said, now).into_iter().collect(), ())
            });
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some((run, id)) = self.0.take()
            && signals::interrupted().is_none()
        {
            run.tell(|steps, now| {
                steps.job_ended(id, false, "", now);
                (Vec::new(), ())
            });
        }
    }
}

#[cfg(test)]
mod tests;
