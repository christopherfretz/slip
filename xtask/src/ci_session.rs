//! The test step's session (`docs/design/notes/258r2-test-step-accounting.md`
//! §4): the gate listens on a Unix socket while cargo runs the step's
//! tests (phase B), and every `xtask ci-run-test` cargo starts asks it what
//! to do with the invocation cargo gave it.
//!
//! The evidence lives in the gate's memory: [`State`] holds one record per
//! member of `E` (the test executables `cargo test --no-run` named), the
//! count of invocations run in place, the reason an attempt is void and the
//! protocol violations. A wrapper exits 0 only on the gate's [`Reply::Pass`],
//! which [`decide`] gives after the record is stored. Nothing is written to
//! disk but one socket, in a directory of mode 0700 whose name no sweeper
//! matches.
//!
//! [`decide`] compares bytes with `E`; it parses no runner, path or
//! configuration file.

use crate::ci::CI_TEST_PLAN_ENV;
use crate::test_runner::{
    self, CapturedInvocation, RegisteredDir, bytes_to_os, encode_capture_record, os_to_bytes,
    parse_capture_record,
};
use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::hash::BuildHasher as _;
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The first bytes of a request.
pub const REQUEST_MAGIC: &[u8] = b"SLIPRUN2\0";

/// The largest request the gate reads (64 MiB); a longer one is a
/// violation.
pub const MAX_REQUEST: usize = 64 << 20;

/// How long the gate waits for one connection's request.
pub const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// The session directory's name: this prefix and 16 hex digits.
pub const SESSION_DIR_PREFIX: &str = "slip-ci-s-";

/// The socket's name in the session directory.
pub const SOCKET_NAME: &str = "s";

/// The longest socket path `bind` takes: `sun_path` holds it and a NUL.
#[cfg(target_os = "linux")]
pub const SUN_PATH_MAX: usize = 107;
/// The longest socket path `bind` takes: `sun_path` holds it and a NUL.
#[cfg(not(target_os = "linux"))]
pub const SUN_PATH_MAX: usize = 103;

/// The gate's answer to one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// `P`: the gate holds the record; the wrapper exits 0.
    Pass,
    /// `R` and the restore list: the wrapper sets the variables back,
    /// removes `SLIP_CI_TEST_PLAN` and `exec`s the invocation in place.
    Restore(Vec<(OsString, OsString)>),
    /// `F`: the wrapper exits 3.
    Fail,
}

fn push_len(buf: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    let len = u32::try_from(bytes.len()).map_err(|_| "a field over 4 GiB".to_owned())?;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(bytes);
    Ok(())
}

fn take_len<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (head, tail) = rest.split_first_chunk::<4>()?;
    let len = usize::try_from(u32::from_le_bytes(*head)).ok()?;
    if tail.len() < len {
        return None;
    }
    let (field, tail) = tail.split_at(len);
    *rest = tail;
    Some(field)
}

impl Reply {
    /// `P`, `F`, or `R`, a little-endian `u32` count and that many
    /// length-prefixed name and value pairs.
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        match self {
            Reply::Pass => Ok(b"P".to_vec()),
            Reply::Fail => Ok(b"F".to_vec()),
            Reply::Restore(list) => {
                let mut buf = b"R".to_vec();
                let n = u32::try_from(list.len()).map_err(|_| "a restore list too long")?;
                buf.extend_from_slice(&n.to_le_bytes());
                for (k, v) in list {
                    push_len(&mut buf, &os_to_bytes(k))?;
                    push_len(&mut buf, &os_to_bytes(v))?;
                }
                Ok(buf)
            }
        }
    }

    /// The reply `bytes` hold, or `None` for anything else: an empty
    /// reply, `PP`, a truncated `R`, trailing bytes, a variable name that
    /// is empty or holds `=` or NUL, a value that holds NUL.
    pub fn parse(bytes: &[u8]) -> Option<Reply> {
        match bytes {
            b"P" => Some(Reply::Pass),
            b"F" => Some(Reply::Fail),
            [b'R', rest @ ..] => {
                let (count, mut rest) = rest.split_first_chunk::<4>()?;
                let count = u32::from_le_bytes(*count);
                let mut list = Vec::new();
                for _ in 0..count {
                    let k = take_len(&mut rest)?;
                    let v = take_len(&mut rest)?;
                    if k.is_empty() || k.contains(&b'=') || k.contains(&0) || v.contains(&0) {
                        return None;
                    }
                    list.push((bytes_to_os(k.to_vec()), bytes_to_os(v.to_vec())));
                }
                rest.is_empty().then_some(Reply::Restore(list))
            }
            _ => None,
        }
    }
}

/// One wrapper's request: the token and the invocation cargo gave it
/// (argv, current directory, whole environment).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub token: Vec<u8>,
    pub invocation: CapturedInvocation,
}

/// [`REQUEST_MAGIC`], the length-prefixed token, then the invocation in
/// `SLIPCAP1`'s encoding ([`encode_capture_record`]).
pub fn encode_request(token: &[u8], invocation: &CapturedInvocation) -> Result<Vec<u8>, String> {
    let mut buf = REQUEST_MAGIC.to_vec();
    push_len(&mut buf, token)?;
    buf.extend_from_slice(&encode_capture_record(invocation)?);
    Ok(buf)
}

/// Parses a request; fails closed on a wrong magic, a truncation or
/// trailing bytes.
pub fn parse_request(bytes: &[u8]) -> Result<Request, String> {
    let mut rest = bytes.strip_prefix(REQUEST_MAGIC).ok_or("no request magic")?;
    let token = take_len(&mut rest).ok_or("a truncated token")?.to_vec();
    let invocation = parse_capture_record(rest)?;
    Ok(Request { token, invocation })
}

/// What the gate knows before B: `E` (as bytes, in A0's order; a member is
/// its index), the token, and the restore list (the original value of
/// every variable it rewrote).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub e: Vec<Vec<u8>>,
    pub token: Vec<u8>,
    pub restore: Vec<(OsString, OsString)>,
}

/// The session's evidence, owned by the gate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// One record per member of `E` (by index) that cargo handed to a
    /// wrapper, as cargo asked for it, with the restore list applied and
    /// `SLIP_CI_TEST_PLAN` removed.
    pub records: BTreeMap<usize, CapturedInvocation>,
    /// Invocations run in place (doc tests, anything not in `E`).
    pub in_place: usize,
    /// Why the attempt is void, if it is.
    pub void: Option<String>,
    /// Protocol violations; any fails the step.
    pub violations: Vec<String>,
}

/// The invocation's environment as cargo gave it: `SLIP_CI_TEST_PLAN`
/// removed and every variable of `restore` set back.
fn restored(mut inv: CapturedInvocation, restore: &[(OsString, OsString)]) -> CapturedInvocation {
    let plan_key = OsStr::new(CI_TEST_PLAN_ENV);
    inv.env.retain(|(k, _)| k != plan_key && !restore.iter().any(|(rk, _)| rk == k));
    inv.env.extend(restore.iter().cloned());
    inv
}

/// The gate's answer to one request (note §4.3), first matching row wins:
/// 1. malformed, truncated, over the limit or timed out: no reply, a
///    violation;
/// 2. a token that differs: `F`, a violation;
/// 3. `<arg 1>` holds `/` and does not start with `/`: `F`, the attempt is
///    void (`relative runner path`);
/// 4. exactly one `<arg>` is byte-equal to a member of `E` that has a
///    record: `F`, a violation (a duplicate);
/// 5. exactly one `<arg>` is byte-equal to a member of `E`: the record is
///    stored, then `P`;
/// 6. otherwise: `R` and the restore list, `in_place += 1`.
pub fn decide(plan: &Plan, state: &mut State, request: Result<Request, String>) -> Option<Reply> {
    let request = match request {
        Ok(r) => r,
        Err(e) => {
            state.violations.push(format!("a malformed request: {e}"));
            return None;
        }
    };
    if request.token != plan.token {
        state.violations.push("a request with a wrong token".to_owned());
        return Some(Reply::Fail);
    }
    let inv = request.invocation;
    let program = os_to_bytes(inv.executable.as_os_str());
    if program.contains(&b'/') && !program.starts_with(b"/") {
        state.void.get_or_insert_with(|| "relative runner path".to_owned());
        return Some(Reply::Fail);
    }
    let member_of = |arg: &[u8]| plan.e.iter().position(|m| m.as_slice() == arg);
    let hits: Vec<usize> = std::iter::once(program)
        .chain(inv.args.iter().map(|a| os_to_bytes(a)))
        .filter_map(|a| member_of(&a))
        .collect();
    if let [member] = hits[..] {
        if state.records.contains_key(&member) {
            state.violations.push(format!(
                "cargo asked twice for `{}`",
                bytes_to_os(plan.e[member].clone()).to_string_lossy()
            ));
            return Some(Reply::Fail);
        }
        state.records.insert(member, restored(inv, &plan.restore));
        return Some(Reply::Pass);
    }
    state.in_place += 1;
    Some(Reply::Restore(plan.restore.clone()))
}

/// Reads one request from `conn` (at most [`MAX_REQUEST`] bytes, to end
/// of file), answers it through [`decide`] and writes the reply. The
/// record is in `state` before the reply is written; a reply that cannot
/// be written leaves the wrapper without `P`, so it exits non-zero.
pub fn serve_one(plan: &Plan, state: &mut State, conn: &mut dyn Read, reply_to: &mut dyn Write) {
    let mut buf = Vec::new();
    let limit = u64::try_from(MAX_REQUEST).unwrap_or(u64::MAX).saturating_add(1);
    let request = match conn.take(limit).read_to_end(&mut buf) {
        Err(e) => Err(format!("cannot read it: {e}")),
        Ok(_) if buf.len() > MAX_REQUEST => Err("over 64 MiB".to_owned()),
        Ok(_) => parse_request(&buf),
    };
    if let Some(reply) = decide(plan, state, request) {
        match reply.encode() {
            Ok(bytes) => {
                let _ = reply_to.write_all(&bytes).and_then(|()| reply_to.flush());
            }
            Err(e) => state.violations.push(format!("cannot encode a reply: {e}")),
        }
    }
}

static SESSION_SEQ: AtomicU64 = AtomicU64::new(0);

fn random_u64(salt: u8) -> u64 {
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    RandomState::new().hash_one((std::process::id(), nanos, seq, salt))
}

/// A bound listener, before B: its socket path and token go into
/// `SLIP_CI_TEST_PLAN`.
#[derive(Debug)]
pub struct Listening {
    dir: RegisteredDir,
    listener: UnixListener,
    socket: PathBuf,
    token: String,
}

/// Opens the session under `base` (the step's scratch base): a new
/// directory `<base>/slip-ci-s-<16 hex>` of mode 0700, registered with
/// the signal cleanup, and a socket `s` in it, bound and listening, with a
/// new 32-hex-digit token. `Err` is the reason the step runs plain.
pub fn open(base: &Path) -> Result<Listening, String> {
    let dir = base.join(format!("{SESSION_DIR_PREFIX}{:016x}", random_u64(0)));
    let socket = dir.join(SOCKET_NAME);
    let len = os_to_bytes(socket.as_os_str()).len();
    if len > SUN_PATH_MAX {
        return Err(format!(
            "the session socket path `{}` is {len} bytes, over the {SUN_PATH_MAX} a socket address holds",
            socket.display()
        ));
    }
    std::fs::create_dir_all(base)
        .map_err(|e| format!("cannot create the scratch base `{}`: {e}", base.display()))?;
    let dir = RegisteredDir::create_private(dir)
        .map_err(|e| format!("cannot create the session directory: {e}"))?;
    let listener = UnixListener::bind(&socket)
        .and_then(|l| l.set_nonblocking(true).map(|()| l))
        .map_err(|e| format!("cannot listen on `{}`: {e}", socket.display()))?;
    let token = format!("{:016x}{:016x}", random_u64(1), random_u64(2));
    Ok(Listening { dir, listener, socket, token })
}

impl Listening {
    /// `SLIP_CI_TEST_PLAN`'s value: `<socket path>:<token>`.
    pub fn plan_value(&self) -> OsString {
        let mut v = self.socket.as_os_str().to_os_string();
        v.push(":");
        v.push(&self.token);
        v
    }

    /// The token.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The session directory.
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }

    /// Starts the accept thread, which serves one connection at a time
    /// through [`serve_one`] until [`Session::finish`].
    pub fn start(self, e: Vec<Vec<u8>>, restore: Vec<(OsString, OsString)>) -> Session {
        let Listening { dir, listener, token, .. } = self;
        let plan = Plan { e, token: token.into_bytes(), restore };
        let stop = Arc::new(AtomicBool::new(false));
        let stop_seen = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("slip-ci-session".to_owned())
            .spawn(move || accept_loop(&listener, &plan, &stop_seen));
        Session { dir, stop, thread }
    }
}

fn accept_loop(listener: &UnixListener, plan: &Plan, stop: &AtomicBool) -> State {
    let mut state = State::default();
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let set = stream
                    .set_nonblocking(false)
                    .and_then(|()| stream.set_read_timeout(Some(READ_TIMEOUT)))
                    .and_then(|()| stream.set_write_timeout(Some(READ_TIMEOUT)));
                if let Err(e) = set {
                    state.violations.push(format!("cannot set up a connection: {e}"));
                    continue;
                }
                serve_one(plan, &mut state, &mut &stream, &mut &stream);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if stop.load(Ordering::Acquire) {
                    return state;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => {
                state.violations.push(format!("the gate's listener failed: {e}"));
                return state;
            }
        }
    }
}

/// The running session.
#[derive(Debug)]
pub struct Session {
    dir: RegisteredDir,
    stop: Arc<AtomicBool>,
    thread: std::io::Result<JoinHandle<State>>,
}

impl Session {
    /// After cargo has exited: stops the accept thread (it first serves
    /// every connection already waiting), removes the session directory
    /// and returns the state. A thread that could not start or panicked
    /// is a violation.
    pub fn finish(self) -> State {
        self.stop.store(true, Ordering::Release);
        let state = match self.thread {
            Ok(handle) => handle.join().unwrap_or_else(|_| State {
                violations: vec!["the gate's listener thread panicked".to_owned()],
                ..State::default()
            }),
            Err(e) => State {
                violations: vec![format!("cannot start the gate's listener thread: {e}")],
                ..State::default()
            },
        };
        drop(self.dir);
        state
    }
}

/// `E` as bytes, for [`Plan::e`].
pub fn executables_as_bytes(tests: &[test_runner::TestArtifact]) -> Vec<Vec<u8>> {
    tests.iter().map(|t| os_to_bytes(t.executable.as_os_str())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn inv(argv: &[&str]) -> CapturedInvocation {
        CapturedInvocation {
            executable: PathBuf::from(argv[0]),
            args: argv[1..].iter().map(OsString::from).collect(),
            cwd: PathBuf::from("/w"),
            env: vec![
                ("A".into(), "1".into()),
                (CI_TEST_PLAN_ENV.into(), "/s/s:tok".into()),
                ("CARGO_TARGET_X_RUNNER".into(), "/p ci-run-test r".into()),
            ],
        }
    }

    fn plan() -> Plan {
        Plan {
            e: vec![b"/t/a-1".to_vec(), b"/t/b-2".to_vec()],
            token: b"tok".to_vec(),
            restore: vec![("CARGO_TARGET_X_RUNNER".into(), "r".into())],
        }
    }

    #[allow(clippy::unnecessary_wraps, reason = "`decide` takes the parsed request")]
    fn req(token: &str, argv: &[&str]) -> Result<Request, String> {
        Ok(Request { token: token.as_bytes().to_vec(), invocation: inv(argv) })
    }

    /// Note §4.3, one case per row, and the order of the rows.
    #[test]
    fn wp258_decide_table() {
        let p = plan();
        // Row 1: malformed (no reply, a violation, nothing stored).
        let mut s = State::default();
        assert_eq!(decide(&p, &mut s, Err("truncated".into())), None);
        assert_eq!(s.violations.len(), 1);
        assert!(s.records.is_empty() && s.void.is_none() && s.in_place == 0);
        for bad in [&b""[..], b"SLIPRUN2\0", b"SLIPRUN1\0\x03\0\0\0tok", b"garbage"] {
            let mut s = State::default();
            assert_eq!(decide(&p, &mut s, parse_request(bad)), None, "{bad:?}");
            assert_eq!(s.violations.len(), 1, "{bad:?}");
        }
        // Row 2: a wrong token, and it wins over rows 3 to 6 (a bad token
        // with a relative runner is a violation, not a void).
        for argv in [&["rel/run", "/t/a-1"][..], &["/t/a-1"], &["/bin/sh", "x"]] {
            let mut s = State::default();
            assert_eq!(decide(&p, &mut s, req("tok2", argv)), Some(Reply::Fail), "{argv:?}");
            assert_eq!(s.violations, vec!["a request with a wrong token".to_owned()]);
            assert!(s.void.is_none() && s.records.is_empty() && s.in_place == 0, "{argv:?}");
        }
        // Row 3: a relative runner, before rows 4 to 6.
        let mut s = State::default();
        assert_eq!(decide(&p, &mut s, req("tok", &["rel/run", "/t/a-1"])), Some(Reply::Fail));
        assert_eq!(s.void.as_deref(), Some("relative runner path"));
        assert!(s.records.is_empty() && s.violations.is_empty());
        // A bare program name (no `/`) and an absolute one are not row 3.
        let mut s = State::default();
        assert_eq!(decide(&p, &mut s, req("tok", &["run", "/t/a-1"])), Some(Reply::Pass));
        assert!(s.void.is_none());
        // Row 5: exactly one member, stored with the restore list applied
        // and the plan variable gone, then `P`.
        let mut s = State::default();
        assert_eq!(decide(&p, &mut s, req("tok", &["/t/a-1", "--show-output"])), Some(Reply::Pass));
        let rec = &s.records[&0];
        assert_eq!(rec.executable, PathBuf::from("/t/a-1"));
        assert_eq!(rec.args, vec![OsString::from("--show-output")]);
        assert_eq!(
            rec.env,
            vec![("A".into(), "1".into()), ("CARGO_TARGET_X_RUNNER".into(), "r".into()),]
        );
        // Row 4: the same member again (in another position) is a duplicate:
        // `F`, a violation, and the first record stays.
        assert_eq!(decide(&p, &mut s, req("tok", &["/r", "/t/a-1"])), Some(Reply::Fail));
        assert_eq!(s.violations.len(), 1);
        assert_eq!(s.records[&0].executable, PathBuf::from("/t/a-1"));
        assert_eq!(s.records.len(), 1);
        // A runner word in front of the other member: row 5 for member 1.
        assert_eq!(decide(&p, &mut s, req("tok", &["/r", "-x", "/t/b-2"])), Some(Reply::Pass));
        assert_eq!(s.records[&1].executable, PathBuf::from("/r"));
        // Row 6: no member, two members, the same member twice: `R` with
        // the restore list, nothing stored.
        for argv in [&["/doc/rust_out"][..], &["/t/a-1", "/t/b-2"], &["/t/b-2", "/t/b-2"]] {
            let mut s = State::default();
            assert_eq!(
                decide(&p, &mut s, req("tok", argv)),
                Some(Reply::Restore(p.restore.clone())),
                "{argv:?}"
            );
            assert_eq!(s.in_place, 1);
            assert!(s.records.is_empty() && s.violations.is_empty() && s.void.is_none());
        }
        // Bytes, not names: a prefix, a suffix or another spelling of a
        // member is no member.
        for argv in [&["/t/a-"][..], &["/t/a-1/"], &["/t//a-1"], &["/t/./a-1"]] {
            let mut s = State::default();
            assert!(matches!(decide(&p, &mut s, req("tok", argv)), Some(Reply::Restore(_))));
        }
    }

    /// With a reply writer that fails, the record is still in the state.
    #[test]
    fn wp258_ack_follows_store() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::Error::other("closed"))
            }
        }
        let p = plan();
        let body = encode_request(b"tok", &inv(&["/t/b-2"])).unwrap();
        let mut s = State::default();
        serve_one(&p, &mut s, &mut body.as_slice(), &mut Broken);
        assert!(s.records.contains_key(&1), "{s:?}");
        // And the reply that is written is `P`, after the store.
        let mut s = State::default();
        let mut reply = Vec::new();
        serve_one(&p, &mut s, &mut body.as_slice(), &mut reply);
        assert_eq!(Reply::parse(&reply), Some(Reply::Pass));
        assert!(s.records.contains_key(&1));
        // Over the limit: a violation and no reply.
        let mut s = State::default();
        let mut reply = Vec::new();
        let big = vec![0u8; MAX_REQUEST + 1];
        serve_one(&p, &mut s, &mut big.as_slice(), &mut reply);
        assert!(reply.is_empty() && s.violations.len() == 1, "{:?}", s.violations);
    }

    #[test]
    fn wp258_reply_encoding_round_trips_and_fails_closed() {
        let r =
            Reply::Restore(vec![("A".into(), "x y".into()), ("B".into(), String::new().into())]);
        for reply in [Reply::Pass, Reply::Fail, Reply::Restore(Vec::new()), r] {
            assert_eq!(Reply::parse(&reply.encode().unwrap()), Some(reply));
        }
        let full = Reply::Restore(vec![("A".into(), "1".into())]).encode().unwrap();
        for n in 0..full.len() {
            assert_eq!(Reply::parse(&full[..n]), None, "{n}");
        }
        let mut long = full.clone();
        long.push(0);
        for bad in [&b"PP"[..], b"", b"p", b"FF", b"P\n", &long, b"R\x01\0\0\0\0\0\0\0\0\0\0\0"] {
            assert_eq!(Reply::parse(bad), None, "{bad:?}");
        }
    }
}
