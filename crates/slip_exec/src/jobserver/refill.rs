//! `refill` (`spec/exec.md` §3 "Inspection"): writes the tokens a pool lacks,
//! if and only if it can tell that no client holds one.
//!
//! A client has the fifo open for as long as it holds a token, but a look at
//! the processes takes time, and tokens change hands meanwhile: one client
//! can return its token and close before its turn comes, and another, already
//! looked at, open the fifo and take it. So the fifo is watched for opens
//! from before the first look to after the count. If no process has it open,
//! and none opened it in all that time, nobody holds a token at the end, and
//! the count is exact. Nothing is ever taken from the pool.

use super::{File, Path, REFILL_LIMITS, RefillReport, io, open_fifo, sys};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use rustix::io::Errno;
use std::collections::HashSet;
use std::io::{ErrorKind, Write as _};
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::os::unix::fs::MetadataExt as _;

/// How many times the processes are listed before `refill` gives up on a
/// host that starts new ones all the time. A quiet host needs two or three.
pub(super) const MAX_LISTINGS: usize = 200;

/// Where a test steps in.
#[derive(Debug)]
#[cfg_attr(not(test), allow(dead_code, reason = "only a test looks into a step"))]
pub(super) enum Step<'a> {
    /// The watch is set. Nothing has been looked at yet.
    Watched(&'a OwnedFd),
    /// The processes have been listed, for the n-th time (from 1).
    Listed(usize),
    /// This process has been looked at.
    Looked(u32),
    /// All that is left is to write.
    Sure,
}

/// A process: a number is used again, a number with a start time is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Process {
    pid: u32,
    start: u64,
}

pub(super) fn refill(
    fifo: &Path,
    jobs: usize,
    holder: Option<u32>,
    proc_dir: &Path,
    step: &mut dyn FnMut(Step<'_>),
) -> io::Result<RefillReport> {
    // Our own open comes before the watch, which would report it.
    let mut fifo = open_fifo(fifo)?;
    let watch = watch(&fifo).map_err(|e| {
        refusal(&format!("cannot watch the fifo for clients that open it now: {e}"))
    })?;
    step(Step::Watched(&watch));
    nobody_has_it_open(&fifo, holder, proc_dir, step)?;
    let idle = sys::unread(&fifo)?;
    nobody_opened_it(&watch)?;
    step(Step::Sure);
    let added = jobs.saturating_sub(idle);
    fifo.write_all(&vec![b'+'; added])?;
    Ok(RefillReport { idle, added })
}

fn refusal(why: &str) -> io::Error {
    io::Error::other(format!(
        "refused, as a client may hold a token, which would come back on top of the refill: \
         {why}. {REFILL_LIMITS}"
    ))
}

/// A queue that gets an event for each open of this fifo, by any path.
fn watch(fifo: &File) -> io::Result<OwnedFd> {
    let queue = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
    // The open file and not the path, which can name another fifo by now.
    let own = format!("/proc/self/fd/{}", fifo.as_raw_fd());
    inotify::add_watch(&queue, own, WatchFlags::OPEN)?;
    Ok(queue)
}

fn nobody_opened_it(watch: &OwnedFd) -> io::Result<()> {
    let mut buf = [MaybeUninit::uninit(); 4096];
    let mut events = inotify::Reader::new(watch, &mut buf);
    let (mut any, mut overflow) = (false, false);
    loop {
        match events.next() {
            Ok(event) => {
                any = true;
                overflow |= event.events().contains(ReadFlags::QUEUE_OVERFLOW);
            }
            Err(Errno::WOULDBLOCK) => break,
            Err(Errno::INTR) => {}
            Err(e) => {
                return Err(refusal(&format!("cannot read the watch on the fifo: {e}")));
            }
        }
    }
    if overflow {
        return Err(refusal("the watch on the fifo overflowed, so an open can have been missed"));
    }
    if any {
        return Err(refusal("a process opened the fifo during the check"));
    }
    Ok(())
}

/// Looks at every process until a listing has none that was not looked at.
/// Only the holder may have the fifo open, and it must. A client that hands its open fifo to a child and ends
/// is gone when its turn comes, but the child is in the next listing.
fn nobody_has_it_open(
    fifo: &File,
    holder: Option<u32>,
    proc_dir: &Path,
    step: &mut dyn FnMut(Step<'_>),
) -> io::Result<()> {
    let m = fifo.metadata()?;
    let key = (m.dev(), m.ino());
    let mut looked = HashSet::new();
    let mut found = Vec::new();
    // The holder's number belongs to the process that has it first. If that
    // one ends, a client can get the number.
    let mut the_holder = None;
    for listing in 1..=MAX_LISTINGS {
        let mut new =
            processes(proc_dir).map_err(|e| refusal(&format!("cannot list the processes: {e}")))?;
        new.retain(|p| !looked.contains(p));
        step(Step::Listed(listing));
        if new.is_empty() {
            return match (holder, the_holder) {
                (Some(pid), None) => Err(refusal(&format!(
                    "process {pid}, named as the pool's holder, does not have the fifo open"
                ))),
                _ => Ok(()),
            };
        }
        for p in new {
            looked.insert(p);
            let dir = proc_dir.join(p.pid.to_string());
            // Of our own descriptors, the one of this check is no client's.
            let own = (p.pid == std::process::id()).then(|| fifo.as_raw_fd().to_string());
            match has_open(&dir, key, own.as_deref()) {
                Ok(true) if holder == Some(p.pid) && the_holder.is_none() => the_holder = Some(p),
                Ok(true) => {
                    let name = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
                    found.push(format!("{} ({})", p.pid, name.trim_end()));
                }
                Ok(false) => {}
                Err(e) if is_gone(&e) => {}
                Err(e) => {
                    return Err(refusal(&format!(
                        "cannot see which files process {} has open: {e}",
                        p.pid
                    )));
                }
            }
            step(Step::Looked(p.pid));
        }
        if !found.is_empty() {
            return Err(refusal(&format!(
                "these processes have the fifo open: {} (if one of them only keeps the pool \
                 open and never takes a token, name it as the pool's holder)",
                found.join(", ")
            )));
        }
    }
    Err(refusal(&format!(
        "new processes keep starting; {MAX_LISTINGS} listings each had one not looked at yet"
    )))
}

/// The process, or its descriptor, does not exist any more.
fn is_gone(e: &io::Error) -> bool {
    e.kind() == ErrorKind::NotFound || e.raw_os_error() == Some(Errno::SRCH.raw_os_error())
}

fn processes(proc_dir: &Path) -> io::Result<Vec<Process>> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(proc_dir)? {
        let entry = entry?;
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else { continue };
        match std::fs::read(entry.path().join("stat")) {
            Ok(stat) => {
                let since = start_time(&stat)
                    .ok_or_else(|| io::Error::other(format!("process {pid}: no start time")))?;
                all.push(Process { pid, start: since });
            }
            Err(e) if is_gone(&e) => {}
            Err(e) => return Err(e),
        }
    }
    // A /proc can be mounted so that it leaves out the processes of others.
    if !all.iter().any(|p| p.pid == 1) {
        return Err(io::Error::other("process 1 is not shown, so others can be missing too"));
    }
    Ok(all)
}

/// Field 22 of `/proc/<pid>/stat`. Field 2, the name in parentheses, may
/// contain anything.
fn start_time(stat: &[u8]) -> Option<u64> {
    let name_ends = stat.iter().rposition(|&b| b == b')')?;
    let rest = std::str::from_utf8(&stat[name_ends + 1..]).ok()?;
    rest.split_ascii_whitespace().nth(22 - 3)?.parse().ok()
}

/// Whether the process of `dir` has the file `key` open, not counting its
/// descriptor `except`.
fn has_open(dir: &Path, key: (u64, u64), except: Option<&str>) -> io::Result<bool> {
    let mut any = false;
    if table_has_open(&dir.join("fd"), key, except, &mut any)? {
        return Ok(true);
    }
    if !any {
        // None at all: the main thread can have ended before the others,
        // which still show the files of the process.
        for thread in std::fs::read_dir(dir.join("task"))? {
            match table_has_open(&thread?.path().join("fd"), key, except, &mut any) {
                Ok(true) => return Ok(true),
                Err(e) if !is_gone(&e) => return Err(e),
                _ => {}
            }
        }
    }
    Ok(false)
}

fn table_has_open(
    fds: &Path,
    key: (u64, u64),
    except: Option<&str>,
    any: &mut bool,
) -> io::Result<bool> {
    for fd in std::fs::read_dir(fds)? {
        let fd = fd?;
        *any = true;
        if except.is_some_and(|e| fd.file_name() == e) {
            continue;
        }
        // Follows the link to the open file itself, opening nothing.
        match std::fs::metadata(fd.path()) {
            Ok(m) if (m.dev(), m.ino()) == key => return Ok(true),
            Err(e) if !is_gone(&e) => return Err(e),
            _ => {}
        }
    }
    Ok(false)
}
