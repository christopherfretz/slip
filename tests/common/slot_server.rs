//! A make jobserver for the tests, counting its slots (`spec/exec.md` §3).
//!
//! Its pool is a fifo, or a pseudo-terminal in raw mode of which this server
//! keeps the master. Safe Rust cannot open a pseudo-terminal, so the server
//! is a `python3` process (standard library only; the gate's preflight
//! requires the program). It answers one line per command and ends when its
//! standard input closes, so it never outlives its test. It never sees a
//! pool that is not its own.

#![allow(dead_code, reason = "each test binary uses a part")]

use super::proc;
use std::fmt;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::time::{Duration, Instant};

/// What the slots travel through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Fifo,
    Terminal,
}

/// Every form, for a test body that has to hold for both.
pub const FORMS: [Form; 2] = [Form::Fifo, Form::Terminal];

impl Form {
    pub fn name(self) -> &'static str {
        match self {
            Form::Fifo => "fifo",
            Form::Terminal => "terminal",
        }
    }
}

/// The server's program. Slot `i` is the byte `i`: every slot has its own
/// value, and the values include those a terminal outside raw mode would act
/// on.
const PROGRAM: &str = r#"
import fcntl, os, select, struct, sys, termios, time

form, tokens, path = sys.argv[1], int(sys.argv[2]), sys.argv[3]
slots = bytes(range(tokens))
if form == "terminal":
    import pty, tty
    try:
        master, end = pty.openpty()
    except OSError as e:
        sys.exit(f"no pseudo-terminal can be opened ({e}): the tests need /dev/ptmx and a mounted /dev/pts")
    tty.setraw(end)
    path = os.ttyname(end)
    os.set_blocking(master, False)
else:
    master = None
    os.mkfifo(path)
    end = os.open(path, os.O_RDWR)
os.set_blocking(end, False)
into = end if master is None else master

def read(fd):
    try:
        return os.read(fd, 65536)
    except BlockingIOError:
        return b""

def held():
    return tokens - struct.unpack("i", fcntl.ioctl(end, termios.FIONREAD, b"\0" * 4))[0]

os.write(into, slots)
# A terminal gets them a moment later. Before they are there no slot is held.
patience = time.monotonic() + 60
while held() != 0:
    if time.monotonic() > patience:
        sys.exit(f"{held()} of {tokens} slots did not reach the pool")
    time.sleep(0.001)
high = returned = unknown = 0

def step():
    """Hands every byte that came back out again."""
    global high, returned, unknown
    if end is None:
        return
    high = max(high, held())
    if master is not None:
        for b in read(master):
            returned += 1
            unknown += b not in slots
            os.write(master, bytes([b]))

print(path, flush=True)
commands = b""
while True:
    ready = select.select([0] if master is None else [0, master], [], [], 0.002)[0]
    step()
    if 0 not in ready:
        continue
    got = os.read(0, 4096)
    if not got:
        break
    commands += got
    while b"\n" in commands:
        command, commands = commands.split(b"\n", 1)
        if command == b"count":
            print(held(), high, returned, unknown, flush=True)
        elif command == b"drain":
            print(read(end).hex(), flush=True)
        elif command == b"end":
            os.close(end)
            if master is not None:
                os.close(master)
            else:
                os.unlink(path)
            end = master = None
            print("ended", flush=True)
        else:
            sys.exit(f"unknown command {command!r}")
if master is None and end is not None:
    os.unlink(path)
"#;

/// What the server has counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    /// Slots the clients hold now. On a terminal, one that is on its way back
    /// counts as held.
    pub held: usize,
    /// The most slots seen held at once (looked at every 2 ms and at every
    /// return, so a lower bound).
    pub high: usize,
    /// Slots that came back (terminal only: in a fifo a slot goes from one
    /// client to the next unseen).
    pub returned: usize,
    /// Bytes that came back with a value that was never handed out
    /// (terminal only).
    pub unknown: usize,
}

/// How long the slots may take to settle (a loaded machine).
const PATIENCE: Duration = Duration::from_mins(1);

/// How long a count has to stay the same to be the settled one.
const SETTLED: Duration = Duration::from_millis(10);

pub struct SlotServer {
    server: Child,
    commands: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
    path: PathBuf,
    slots: usize,
}

impl fmt::Debug for SlotServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SlotServer({})", self.path.display())
    }
}

impl SlotServer {
    /// A server of `slots` slots (at most 256). A fifo is made as `fifo` in
    /// `dir`. Panics where the server cannot be had: a test never skips.
    pub fn start(form: Form, slots: usize, dir: &Path) -> Self {
        assert!(slots <= 256, "a slot is one byte of its own value");
        let mut server = proc::tool("python3")
            .args(["-I", "-c", PROGRAM, form.name(), &slots.to_string()])
            .arg(dir.join("fifo"))
            .env_remove("MAKEFLAGS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("python3 is required (checked by `cargo xtask ci` preflight)");
        let commands = server.stdin.take();
        let mut answers = BufReader::new(server.stdout.take().unwrap());
        let mut line = String::new();
        answers.read_line(&mut line).unwrap();
        assert!(line.ends_with('\n'), "the {} slot server did not start", form.name());
        let path = PathBuf::from(line.trim_end());
        Self { server, commands, answers, path, slots }
    }

    /// The pool, as clients open it.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `MAKEFLAGS` as make sets it for a child.
    pub fn makeflags(&self) -> String {
        format!(" -j{} --jobserver-auth=fifo:{}", self.slots, self.path.display())
    }

    fn ask(&mut self, command: &str) -> String {
        writeln!(self.commands.as_mut().unwrap(), "{command}").unwrap();
        let mut line = String::new();
        self.answers.read_line(&mut line).unwrap();
        assert!(line.ends_with('\n'), "the slot server ended at `{command}`");
        line.trim_end().to_owned()
    }

    /// The count at this moment. It may still change after the clients have
    /// done everything they do, so a test asks [`SlotServer::wait_held`].
    fn count(&mut self) -> Count {
        let line = self.ask("count");
        let n: Vec<usize> = line
            .split(' ')
            // `held` is below zero when a slot was given back twice.
            .map(|n| n.parse().unwrap_or_else(|_| panic!("more slots than handed out: {line}")))
            .collect();
        Count { held: n[0], high: n[1], returned: n[2], unknown: n[3] }
    }

    /// Waits until the clients hold `held` slots and that has settled, and
    /// returns the count. Panics when it does not come to that: a slot that
    /// is lost never comes back.
    ///
    /// The one way to look at the server's counts. The kernel hands a byte
    /// that is written to a terminal over to the other side a moment later,
    /// so a slot is still on its way when its client has already ended.
    pub fn wait_held(&mut self, held: usize) -> Count {
        let start = Instant::now();
        let mut since = None;
        loop {
            let count = self.count();
            if count.held != held {
                since = None;
            } else if since.get_or_insert_with(Instant::now).elapsed() >= SETTLED {
                return count;
            }
            assert!(start.elapsed() < PATIENCE, "waiting for {held} slots held: {count:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Waits as [`SlotServer::wait_held`] does until the clients hold `held`
    /// slots, takes the others out of the pool, and returns them in ascending
    /// order.
    pub fn drain(&mut self, held: usize) -> Vec<u8> {
        self.wait_held(held);
        let hex = self.ask("drain");
        let mut slots: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        slots.sort_unstable();
        slots
    }

    /// Every slot the server handed out, as [`SlotServer::drain`] returns
    /// them when none is missing and none was changed.
    pub fn all(&self) -> Vec<u8> {
        (0..self.slots).map(|i| u8::try_from(i).unwrap()).collect()
    }

    /// Ends the server: a terminal is hung up, a fifo's name goes away.
    pub fn end(&mut self) {
        assert_eq!(self.ask("end"), "ended");
    }
}

impl Drop for SlotServer {
    fn drop(&mut self) {
        drop(self.commands.take());
        let _ = self.server.wait();
    }
}
