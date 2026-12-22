//! `refill` (`spec/exec.md` §3 "Inspection") beside clients that take, return
//! and hand on tokens. The clients are processes of their own (`sh`) on a
//! fifo of the test; `Step` tells the test where the check is, so that a
//! client moves exactly there and no test depends on a time.

use super::exit_tests::proc;
use super::refill::{MAX_LISTINGS, Step, refill};
use super::*;
use crate::store::case_scratch::Scratch;
use std::fs::OpenOptions;
use std::io::{BufRead as _, BufReader};
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

/// A pool held by the test itself.
struct Fifo {
    dir: Scratch,
    path: PathBuf,
    hold: File,
}

fn fifo(name: &str, tokens: usize) -> Fifo {
    let dir = Scratch::in_temp(&format!("slip-exec-refill-{name}")).unwrap();
    let path = dir.join("fifo");
    assert!(proc::tool("mkfifo").arg(&path).status().unwrap().success(), "mkfifo");
    let mut hold = OpenOptions::new().read(true).write(true).open(&path).unwrap();
    hold.write_all(&vec![b'+'; tokens]).unwrap();
    Fifo { dir, path, hold }
}

impl Fifo {
    fn refill(&self, jobs: usize, mut step: impl FnMut(Step<'_>)) -> Result<usize, String> {
        refill(&self.path, jobs, Some(std::process::id()), Path::new("/proc"), &mut step)
            .map(|r| r.added)
            .map_err(|e| e.to_string())
    }

    fn idle(&self) -> usize {
        status(&self.path).unwrap()
    }
}

/// A shell that runs the lines it is sent, and says when each is done.
struct Client {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

/// Takes one byte of descriptor 3. (`read` of the shell wants whole lines.)
const TAKE: &str = "dd bs=1 count=1 <&3 >/dev/null 2>&1";

impl Client {
    fn new(f: &Fifo) -> Client {
        let mut process = proc::tool("sh")
            .env("FIFO", &f.path)
            .env_remove("MAKEFLAGS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = process.stdin.take().unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        Client { process, input, output }
    }

    fn pid(&self) -> u32 {
        self.process.id()
    }

    fn run(&mut self, line: &str) {
        self.start(&format!("{line}; echo done"));
        self.wait_done();
    }

    fn start(&mut self, line: &str) {
        writeln!(self.input, "{line}").unwrap();
    }

    fn wait_done(&mut self) {
        let mut said = String::new();
        self.output.read_line(&mut said).unwrap();
        assert_eq!(said, "done\n");
    }

    fn open_and_take(&mut self) {
        self.run(&format!("exec 3<>\"$FIFO\"; {TAKE}"));
    }

    fn give_and_close(&mut self) {
        self.run("printf + >&3; exec 3>&-");
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn refused(result: &Result<usize, String>, why: &str) {
    let text = result.as_ref().expect_err("a refill beside a client");
    assert!(text.starts_with("refused, ") && text.contains(why), "{text}");
    assert!(text.ends_with(REFILL_LIMITS), "{text}");
}

const OPENED: &str = "a process opened the fifo during the check";

/// The only token is out. The client that has it returns it and closes the
/// fifo before its turn comes; one already looked at opens the fifo and takes
/// it. No look at the processes sees either of them.
#[test]
fn token_changing_hands_behind_the_check_is_seen() {
    let f = fifo("hands", 1);
    let (mut a, mut b) = (Client::new(&f), Client::new(&f));
    // Whichever is listed first is the one that takes the token later.
    let mut first = None;
    let _ = f.refill(1, |s| {
        if let Step::Looked(p) = s
            && first.is_none()
            && (p == a.pid() || p == b.pid())
        {
            first = Some(p);
        }
    });
    if first == Some(a.pid()) {
        std::mem::swap(&mut a, &mut b);
    }
    a.open_and_take();
    assert_eq!(f.idle(), 0);
    let taker = b.pid();
    let mut moved = false;
    let r = f.refill(1, |s| {
        if matches!(s, Step::Looked(p) if p == taker) {
            a.give_and_close();
            b.open_and_take();
            moved = true;
        }
    });
    assert!(moved, "the check never looked at the second client");
    refused(&r, OPENED);
    b.give_and_close();
    assert_eq!(f.idle(), 1);
    assert_eq!(f.refill(1, |_| ()), Ok(0));
}

/// The client that has the token hands it to a child and ends after it was
/// listed and before its turn comes.
#[test]
fn token_handed_to_a_child_is_seen() {
    let f = fifo("fork", 1);
    let mut a = Client::new(&f);
    a.open_and_take();
    let mut child = 0;
    let r = f.refill(1, |s| {
        if matches!(s, Step::Listed(1)) {
            a.start("exec 4<&0; { sh -c 'echo $PPID'; echo done; read _; } <&4 & exit");
            let mut line = String::new();
            a.output.read_line(&mut line).unwrap();
            child = line.trim().parse().unwrap();
            a.wait_done();
            a.process.wait().unwrap();
        }
    });
    assert_ne!(child, a.pid());
    refused(&r, &format!("{child} (sh)"));
}

/// A client ends after it was listed and before its turn comes. That is no
/// reason to refuse, and the number of tokens is right: the one it returned
/// is counted, the one it took with it is replaced.
#[test]
fn process_that_ends_before_its_turn_is_no_refusal() {
    for (last_act, added) in [("printf + >&3; exit", 0), ("exit", 1)] {
        let f = fifo("ends", 2);
        let mut a = Client::new(&f);
        a.open_and_take();
        assert_eq!(f.idle(), 1);
        let mut ended = false;
        let r = f.refill(2, |s| {
            if matches!(s, Step::Listed(1)) {
                a.start(last_act);
                a.process.wait().unwrap();
                ended = true;
            }
        });
        assert!(ended);
        assert_eq!((r, f.idle()), (Ok(added), 2), "{last_act}");
    }
}

/// An open is seen by whatever name: the path, another link to the fifo, the
/// open file of another process, a name the fifo got later.
#[test]
fn open_by_any_path_is_seen() {
    let f = fifo("paths", 1);
    let link = f.dir.join("link");
    std::fs::hard_link(&f.path, &link).unwrap();
    let mut client = Client::new(&f);
    let of_holder = format!("/proc/{}/fd/{}", std::process::id(), f.hold.as_raw_fd());
    for path in ["$FIFO", link.to_str().unwrap(), &of_holder] {
        let mut listed = 0;
        let r = f.refill(2, |s| {
            if matches!(s, Step::Listed(1)) {
                client.run(&format!("exec 3<>\"{path}\"; exec 3>&-"));
                listed += 1;
            }
        });
        assert_eq!(listed, 1);
        refused(&r, OPENED);
        assert_eq!(f.idle(), 1, "{path}");
    }
    assert_eq!(f.refill(2, |_| ()), Ok(1));
}

/// A client waits for a token in a blocking read: `refill` names it, and the
/// client gets its token afterwards.
#[test]
fn blocked_client_is_named_and_served() {
    let mut f = fifo("blocked", 0);
    let mut client = Client::new(&f);
    client.run("exec 3<>\"$FIFO\"");
    client.start(&format!("{TAKE}; echo done"));
    refused(&f.refill(1, |_| ()), &format!("{} (sh)", client.pid()));
    assert_eq!(f.idle(), 0);
    f.hold.write_all(b"+").unwrap();
    client.wait_done();
    assert_eq!(f.idle(), 0);
    client.give_and_close();
    assert_eq!(f.refill(1, |_| ()), Ok(0));
}

/// The process of the refill is a client as well, unless it is the holder.
#[test]
fn own_client_is_named() {
    let f = fifo("own", 1);
    let me = std::process::id();
    let run = |holder| {
        refill(&f.path, 2, holder, Path::new("/proc"), &mut |_| ())
            .map(|r| r.added)
            .map_err(|e| e.to_string())
    };
    refused(&run(None), &format!("{me} ("));
    assert_eq!(run(Some(me)), Ok(1));
}

/// Naming a holder exempts that process and nothing else: it must have the
/// fifo open, a client beside it is still named.
#[test]
fn named_holder_exempts_only_itself() {
    let f = fifo("holder", 1);
    let (mut idle, mut client) = (Client::new(&f), Client::new(&f));
    let own = made_up_proc(&f);
    let run = |holder: u32, dir: &Path| {
        refill(&f.path, 2, Some(holder), dir, &mut |_| ())
            .map(|r| r.added)
            .map_err(|e| e.to_string())
    };
    // Nobody has the fifo open but this process, and `idle` is named.
    refused(&run(idle.pid(), Path::new("/proc")), &format!("{} (", std::process::id()));
    refused(&run(41, &own), "process 41, named as the pool's holder, does not");
    refused(&run(77, &own), "process 77, named as the pool's holder, does not");
    idle.run("exec 3<>\"$FIFO\"");
    client.run("exec 3<>\"$FIFO\"");
    let r = f.refill(2, |_| ());
    refused(&r, &format!("{} (sh)", idle.pid()));
    refused(&r, &format!("{} (sh)", client.pid()));
    assert_eq!(f.idle(), 1);
}

/// The holder ends during the check and a client gets its number: that is
/// another process, by its start time.
#[test]
fn number_of_the_holder_used_again_is_a_client() {
    let f = fifo("holder-again", 1);
    let dir = made_up_proc(&f);
    std::os::unix::fs::symlink(&f.path, dir.join("41/fd/3")).unwrap();
    let run = |step: &mut dyn FnMut(Step<'_>)| {
        refill(&f.path, 2, Some(41), &dir, step).map(|r| r.added).map_err(|e| e.to_string())
    };
    let r = run(&mut |s| {
        if matches!(s, Step::Looked(41)) {
            let stat = std::fs::read_to_string(dir.join("41/stat")).unwrap();
            std::fs::write(dir.join("41/stat"), stat.replace(" 77 ", " 78 ")).unwrap();
        }
    });
    refused(&r, "these processes have the fifo open: 41 ()");
    assert_eq!(run(&mut |_| ()), Ok(1));
}

/// The queue of the watch has a limit: an open past it leaves no event of its
/// own, so a queue that overflowed says nothing about opens.
#[test]
fn overflowed_watch_refuses() {
    let f = fifo("overflow", 1);
    let limit = std::fs::read_to_string("/proc/sys/fs/inotify/max_queued_events").unwrap();
    let limit: usize = limit.trim().parse().unwrap();
    let files = [f.dir.join("a"), f.dir.join("b")];
    let fill = |watch: &OwnedFd| {
        use rustix::fs::inotify::{WatchFlags, add_watch};
        for file in &files {
            std::fs::write(file, "").unwrap();
            add_watch(watch, file, WatchFlags::OPEN).unwrap();
        }
        // Equal events in a row count once.
        for i in 0..=limit {
            File::open(&files[i % 2]).unwrap();
        }
    };
    let r = f.refill(2, |s| {
        if let Step::Watched(watch) = s {
            fill(watch);
        }
    });
    refused(&r, "the watch on the fifo overflowed");
    assert_eq!(f.idle(), 1);
}

/// A made-up `/proc`: process 1, and 41 as the test wants it.
fn made_up_proc(f: &Fifo) -> PathBuf {
    let dir = f.dir.join("proc");
    for pid in [1, 41] {
        let p = dir.join(pid.to_string());
        std::fs::create_dir_all(p.join("fd")).unwrap();
        std::fs::create_dir_all(p.join("task")).unwrap();
        let stat = format!("{pid} (a) b) S {} 77 0", vec!["0"; 18].join(" "));
        std::fs::write(p.join("stat"), stat).unwrap();
    }
    dir
}

/// Whatever cannot be read about a process is a refusal.
#[test]
fn unreadable_processes_refuse() {
    let f = fifo("unreadable", 1);
    let dir = made_up_proc(&f);
    let run = |dir: &Path| {
        refill(&f.path, 2, None, dir, &mut |_| ()).map(|r| r.added).map_err(|e| e.to_string())
    };
    refused(&run(&f.dir.join("nothing")), "cannot list the processes");
    // The descriptors: a file here, as no permission stops root.
    std::fs::remove_dir(dir.join("41/fd")).unwrap();
    std::fs::write(dir.join("41/fd"), "").unwrap();
    refused(&run(&dir), "cannot see which files process 41 has open");
    std::fs::remove_file(dir.join("41/fd")).unwrap();
    std::fs::create_dir(dir.join("41/fd")).unwrap();
    // The files of a process whose main thread has ended.
    std::fs::create_dir_all(dir.join("41/task/42/fd")).unwrap();
    std::os::unix::fs::symlink(&f.path, dir.join("41/task/42/fd/3")).unwrap();
    refused(&run(&dir), "these processes have the fifo open: 41 ()");
    std::fs::remove_file(dir.join("41/task/42/fd/3")).unwrap();
    std::fs::write(dir.join("41/stat"), "41 (a").unwrap();
    refused(&run(&dir), "process 41: no start time");
    std::fs::remove_file(dir.join("41/stat")).unwrap();
    std::fs::remove_dir_all(dir.join("1")).unwrap();
    refused(&run(&dir), "process 1 is not shown");
    assert_eq!(f.idle(), 1);
}

/// A process that ends when it was listed is no reason to refuse, and a new
/// process under the number of one already looked at is looked at.
#[test]
fn process_is_a_number_and_a_start_time() {
    let f = fifo("number", 1);
    let dir = made_up_proc(&f);
    let run = |mut step: Box<dyn FnMut(Step<'_>)>| {
        refill(&f.path, 2, None, &dir, &mut step).map(|r| r.added).map_err(|e| e.to_string())
    };
    let again = dir.clone();
    let path = f.path.clone();
    let r = run(Box::new(move |s| {
        if matches!(s, Step::Looked(41)) && !again.join("41/fd/3").exists() {
            let stat = std::fs::read_to_string(again.join("41/stat")).unwrap();
            std::fs::write(again.join("41/stat"), stat.replace(" 77 ", " 78 ")).unwrap();
            std::os::unix::fs::symlink(&path, again.join("41/fd/3")).unwrap();
        }
    }));
    refused(&r, "these processes have the fifo open: 41 ()");
    let gone = dir.join("41");
    let r = run(Box::new(move |s| {
        if matches!(s, Step::Listed(1)) {
            std::fs::remove_dir_all(&gone).unwrap();
        }
    }));
    assert_eq!(r, Ok(1));
}

/// New processes in every listing: the check gives up.
#[test]
fn listings_have_a_bound() {
    let f = fifo("bound", 1);
    let dir = made_up_proc(&f);
    let mut listings = 0;
    let r = refill(&f.path, 2, None, &dir, &mut |s| {
        if let Step::Listed(n) = s {
            listings = n;
            let p = dir.join((100 + n).to_string());
            std::fs::create_dir_all(p.join("fd")).unwrap();
            std::fs::create_dir_all(p.join("task")).unwrap();
            std::fs::copy(dir.join("1/stat"), p.join("stat")).unwrap();
        }
    })
    .map(|r| r.added)
    .map_err(|e| e.to_string());
    refused(&r, "new processes keep starting; 200 listings");
    assert_eq!(listings, MAX_LISTINGS);
    assert_eq!(f.idle(), 1);
}

// ----- two at once ------------------------------------------------------------

const PROBE_FIFO: &str = "SLIP_EXEC_REFILL_PROBE";

/// The re-executed side: one `refill` to 4 tokens for each line of standard
/// input. The line is a [`Step`], where it says so and waits for the next
/// line, or a number of microseconds to wait before it starts. The parent
/// holds the pool.
#[test]
fn refill_probe() {
    let Some(path) = std::env::var_os(PROBE_FIFO) else { return };
    let holder = Some(std::os::unix::process::parent_id());
    let mut lines = io::stdin().lines().map(Result::unwrap);
    while let Some(line) = lines.next() {
        if let Ok(delay) = line.parse() {
            std::thread::sleep(Duration::from_micros(delay));
        }
        let mut stopped = false;
        let r = refill(Path::new(&path), 4, holder, Path::new("/proc"), &mut |s| {
            if !stopped && format!("{s:?}").starts_with(&line) {
                stopped = true;
                println!("\nresult stopped");
                lines.next();
            }
        });
        match r {
            Ok(r) => println!("\nresult added {}", r.added),
            Err(e) => println!("\nresult error {e}"),
        }
    }
}

struct Refiller(Child, ChildStdin, BufReader<ChildStdout>);

impl Refiller {
    fn new(f: &Fifo) -> Refiller {
        let name = format!("{}::refill_probe", module_path!().split_once("::").unwrap().1);
        let mut p = proc::program(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture", "--test-threads=1", "-q"])
            .env(PROBE_FIFO, &f.path)
            .env_remove("MAKEFLAGS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (input, output) = (p.stdin.take().unwrap(), p.stdout.take().unwrap());
        Refiller(p, input, BufReader::new(output))
    }

    fn send(&mut self, line: &str) {
        writeln!(self.1, "{line}").unwrap();
    }

    fn said(&mut self) -> String {
        loop {
            let mut line = String::new();
            assert_ne!(self.2.read_line(&mut line).unwrap(), 0, "the probe ended");
            if let Some(said) = line.trim_end().strip_prefix("result ") {
                return said.to_owned();
            }
        }
    }

    fn result(&mut self) -> Result<usize, String> {
        let said = self.said();
        match said.strip_prefix("added ") {
            Some(n) => Ok(n.parse().unwrap()),
            None => Err(said.strip_prefix("error ").unwrap().to_owned()),
        }
    }
}

impl Drop for Refiller {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One `refill` runs from start to end while another one is at each of its
/// steps. The inner one sees the other's open fifo; the outer one was opened
/// behind its back, unless it had nothing left to do but write.
#[test]
fn refill_inside_another_never_overfills() {
    for step in ["Watched", "Listed", "Looked", "Sure"] {
        let f = fifo("inside", 1);
        let (mut outer, mut inner) = (Refiller::new(&f), Refiller::new(&f));
        outer.send(step);
        assert_eq!(outer.said(), "stopped");
        inner.send("0");
        refused(&inner.result(), &format!("{} (", outer.0.id()));
        outer.send("go on");
        let r = outer.result();
        if step == "Sure" {
            assert_eq!((r, f.idle()), (Ok(3), 4));
        } else {
            refused(&r, OPENED);
            assert_eq!(f.idle(), 1, "{step}");
        }
    }
}

/// Two at once, one a little later each time: never more than 4 tokens.
#[test]
fn refills_at_once_never_overfill() {
    const ROUNDS: usize = 60;
    let mut f = fifo("two", 1);
    let (mut a, mut b) = (Refiller::new(&f), Refiller::new(&f));
    for round in 0..ROUNDS {
        a.send("0");
        b.send(&(round * 500).to_string());
        let added: usize = [a.result(), b.result()].into_iter().flatten().sum();
        assert_eq!(f.idle(), 1 + added, "round {round}");
        assert!(added == 0 || added == 3, "round {round}: {added} added to 1 of 4");
        // One token again.
        f.hold.read_exact(&mut vec![0; added]).unwrap();
    }
}
