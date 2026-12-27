//! The connection to a jobserver: takes one slot, gives one back
//! (`spec/exec.md` §3 "The path"). Nothing outside this module knows what a
//! slot travels through; a slot itself is the byte that was read, whose
//! value means nothing and is given back unchanged.

use std::fs::{File, FileType, Metadata};
use std::io::{self, ErrorKind, PipeReader, PipeWriter, Read as _, Write as _};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long [`Transport::give`] waits for room when the pool is full, which
/// happens only if its server has stopped reading.
const ROOM_BOUND: Duration = Duration::from_secs(2);

/// How long [`Transport::take`] waits after a byte it was woken for went to
/// somebody else.
const BACK_OFF: Duration = Duration::from_millis(1);

/// An open jobserver.
pub(super) struct Transport {
    /// This process's own opening of the path, read+write (so a fifo never
    /// shows end of file or a broken pipe while it is open) and
    /// non-blocking: another client may take the byte that made it readable.
    end: File,
    /// Ends [`Transport::take`]'s wait when [`Transport::stop`] closes the
    /// other end.
    stopped: PipeReader,
    stop: Mutex<Option<PipeWriter>>,
    /// Test only: the bytes that are there cannot be had, as beside a client
    /// that waits in a blocking read of a terminal and is slow to run.
    #[cfg(test)]
    pub(super) contended: std::sync::atomic::AtomicBool,
    /// Test only: how often [`Transport::take`] was woken in vain.
    #[cfg(test)]
    pub(super) in_vain: std::sync::atomic::AtomicU64,
}

impl Transport {
    /// Opens the fifo or character device at `path`. No open of it makes it
    /// this process's controlling terminal, and no terminal setting is read
    /// or changed.
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        // Before the open, which can have effects of its own on a device.
        PathKind::of(&std::fs::metadata(path)?)?;
        let end = sys::open(path)?;
        // The path may name something else by now.
        PathKind::of(&end.metadata()?)?;
        let (stopped, stop) = io::pipe()?;
        Ok(Self {
            end,
            stopped,
            stop: Mutex::new(Some(stop)),
            #[cfg(test)]
            contended: std::sync::atomic::AtomicBool::new(false),
            #[cfg(test)]
            in_vain: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Waits for a slot. `None` once [`Transport::stop`] was called, and then
    /// nothing was taken; an error when the jobserver is gone or failed.
    pub(super) fn take(&self) -> io::Result<Option<u8>> {
        loop {
            let ready = sys::wait_readable(&self.end, &self.stopped)?;
            if ready.stopped {
                return Ok(None);
            }
            if let Some(slot) = self.take_now()? {
                return Ok(Some(slot));
            }
            // Another client was faster, unless there will be no more.
            if ready.hung_up {
                return Err(end_of_file());
            }
            // On a terminal the byte may still be there: a client waiting in
            // a blocking read has the read lock, so ours is refused, and
            // `poll` reports the byte until that client has run (measured on
            // Linux 6.8 with a slow one: 92279 refusals for 30 bytes, up to
            // 75 ms in a row). Do not spin on it.
            #[cfg(test)]
            self.in_vain.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(BACK_OFF);
        }
    }

    /// A slot that is there at this moment, without waiting.
    pub(super) fn take_now(&self) -> io::Result<Option<u8>> {
        #[cfg(test)]
        if self.contended.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(None);
        }
        let mut byte = [0u8; 1];
        loop {
            return match (&self.end).read(&mut byte) {
                Ok(0) => Err(end_of_file()),
                Ok(_) => Ok(Some(byte[0])),
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
                Err(e) => Err(e),
            };
        }
    }

    /// Gives `slot` back: exactly the byte that was read, in a write of its
    /// own.
    pub(super) fn give(&self, slot: u8) -> io::Result<()> {
        let deadline = Instant::now() + ROOM_BOUND;
        loop {
            match (&self.end).write_all(&[slot]) {
                Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                    sys::wait_writable(&self.end, deadline)?;
                }
                done => return done,
            }
        }
    }

    /// Ends the wait of [`Transport::take`], now and from now on.
    pub(super) fn stop(&self) {
        drop(self.stop.lock().unwrap_or_else(PoisonError::into_inner).take());
    }
}

fn end_of_file() -> io::Error {
    io::Error::new(ErrorKind::UnexpectedEof, "end of file")
}

/// Whether an error of [`Transport::take`] or [`Transport::give`] says that
/// the server has ended (end of file, `EIO` of a hung-up terminal, a broken
/// pipe): nobody is left who could miss a slot.
pub(super) fn is_end(e: &io::Error) -> bool {
    const EIO: i32 = 5;
    matches!(e.kind(), ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe)
        || e.raw_os_error() == Some(EIO)
}

/// What a jobserver's path may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathKind {
    Fifo,
    /// A character device: the slave of a pseudo-terminal whose master the
    /// server holds.
    Device,
}

impl PathKind {
    fn of(meta: &Metadata) -> io::Result<Self> {
        Self::of_type(meta.file_type())
    }

    #[cfg(unix)]
    fn of_type(t: FileType) -> io::Result<Self> {
        use std::os::unix::fs::FileTypeExt as _;
        let what = if t.is_fifo() {
            return Ok(Self::Fifo);
        } else if t.is_char_device() {
            return Ok(Self::Device);
        } else if t.is_file() {
            "a regular file"
        } else if t.is_dir() {
            "a directory"
        } else if t.is_socket() {
            "a socket"
        } else {
            "a block device"
        };
        Err(io::Error::other(format!("it is {what}, neither a fifo nor a character device")))
    }

    #[cfg(not(unix))]
    fn of_type(_: FileType) -> io::Result<Self> {
        Err(io::Error::other("not supported on this platform"))
    }
}

/// Opens the fifo at `path` as [`Transport::open`] does, for an inspection.
/// Refuses everything else, a character device included.
pub(super) fn open_to_inspect(path: &Path) -> io::Result<File> {
    let refuse = |meta: &Metadata| match PathKind::of(meta)? {
        PathKind::Fifo => Ok(()),
        PathKind::Device => Err(io::Error::other(
            "it is a character device: its server counts the slots, so ask the host's own \
             status command",
        )),
    };
    refuse(&std::fs::metadata(path)?)?;
    let file = sys::open(path)?;
    refuse(&file.metadata()?)?;
    Ok(file)
}

/// What [`sys::wait_readable`] saw.
struct Ready {
    stopped: bool,
    /// Nothing more will come.
    hung_up: bool,
}

/// The system calls (rustix's safe functions).
#[cfg(unix)]
mod sys {
    use super::Ready;
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::fs::{Mode, OFlags};
    use std::fs::File;
    use std::io::{self, PipeReader};
    use std::path::Path;
    use std::time::Instant;

    /// Every open of a jobserver's path. `NOCTTY`: a session leader without a
    /// terminal would otherwise acquire this one. `CLOEXEC`: no child gets
    /// the descriptor (it opens the path itself). `NONBLOCK` is a property of
    /// this opening alone; no other process shares it.
    pub(super) fn open(path: &Path) -> io::Result<File> {
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC;
        Ok(rustix::fs::open(path, flags, Mode::empty())?.into())
    }

    /// Waits, in the kernel, until `end` has a byte or hangs up, or the other
    /// end of `stopped` is closed.
    pub(super) fn wait_readable(end: &File, stopped: &PipeReader) -> io::Result<Ready> {
        let mut fds = [PollFd::new(end, PollFlags::IN), PollFd::new(stopped, PollFlags::IN)];
        wait(&mut fds, None)?;
        let gone = PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL;
        Ok(Ready {
            stopped: !fds[1].revents().is_empty(),
            hung_up: fds[0].revents().intersects(gone),
        })
    }

    /// Waits until `end` has room or `deadline` has passed.
    pub(super) fn wait_writable(end: &File, deadline: Instant) -> io::Result<()> {
        let left = deadline.saturating_duration_since(Instant::now());
        let left = Timespec::try_from(left).map_err(io::Error::other)?;
        wait(&mut [PollFd::new(end, PollFlags::OUT)], Some(&left))
    }

    fn wait(fds: &mut [PollFd<'_>], left: Option<&Timespec>) -> io::Result<()> {
        loop {
            match poll(fds, left) {
                Err(rustix::io::Errno::INTR) => {}
                done => return Ok(done.map(drop)?),
            }
        }
    }
}

#[cfg(not(unix))]
mod sys {
    use super::Ready;
    use std::fs::File;
    use std::io::{self, PipeReader};
    use std::path::Path;
    use std::time::Instant;

    pub(super) fn open(_: &Path) -> io::Result<File> {
        Err(io::Error::other("not supported on this platform"))
    }

    pub(super) fn wait_readable(_: &File, _: &PipeReader) -> io::Result<Ready> {
        Err(io::Error::other("not supported on this platform"))
    }

    pub(super) fn wait_writable(_: &File, _: Instant) -> io::Result<()> {
        Err(io::Error::other("not supported on this platform"))
    }
}
