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
//! disk: the socket's address is a name in Linux's abstract namespace
//! (`slip-ci-s-<16 hex>`), so its length depends on no path and no file a
//! test removes can take it away (WP-258 fix round 5, re-check e MF1; note
//! §11 item 2). Any process in the network namespace can connect; a
//! request without the session's token is a violation, which fails the
//! step, never a record.
//!
//! [`decide`] compares bytes with `E`; it parses no runner, path or
//! configuration file.

use crate::ci::CI_TEST_PLAN_ENV;
use crate::test_runner::{
    self, CapturedInvocation, bytes_to_os, encode_capture_record, os_to_bytes, parse_capture_record,
};
use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::hash::BuildHasher as _;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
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

/// The session socket's abstract name: this prefix and 16 hex digits.
pub const SESSION_NAME_PREFIX: &str = "slip-ci-s-";

/// A listener bound to the abstract socket address `name` (Linux's
/// abstract namespace: no file, no path length).
#[cfg(target_os = "linux")]
pub fn bind_abstract(name: &[u8]) -> std::io::Result<UnixListener> {
    use std::os::linux::net::SocketAddrExt as _;
    UnixListener::bind_addr(&std::os::unix::net::SocketAddr::from_abstract_name(name)?)
}

/// A connection to the abstract socket address `name`.
#[cfg(target_os = "linux")]
pub fn connect_abstract(name: &[u8]) -> std::io::Result<UnixStream> {
    use std::os::linux::net::SocketAddrExt as _;
    UnixStream::connect_addr(&std::os::unix::net::SocketAddr::from_abstract_name(name)?)
}

/// Abstract socket addresses are Linux's; elsewhere the step runs plain.
#[cfg(not(target_os = "linux"))]
pub fn bind_abstract(_: &[u8]) -> std::io::Result<UnixListener> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "abstract socket addresses need Linux",
    ))
}

/// Abstract socket addresses are Linux's.
#[cfg(not(target_os = "linux"))]
pub fn connect_abstract(_: &[u8]) -> std::io::Result<UnixStream> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "abstract socket addresses need Linux",
    ))
}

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

/// A bound listener, before B: its abstract name and token go into
/// `SLIP_CI_TEST_PLAN`.
#[derive(Debug)]
pub struct Listening {
    listener: UnixListener,
    name: String,
    token: String,
}

/// Opens the session: a listener at the new abstract address
/// `slip-ci-s-<16 hex>`, non-blocking, with a new 32-hex-digit token.
/// `Err` is the reason the step runs plain (a bind that fails, e.g. on a
/// host without abstract sockets).
pub fn open() -> Result<Listening, String> {
    let name = format!("{SESSION_NAME_PREFIX}{:016x}", random_u64(0));
    let listener = bind_abstract(name.as_bytes())
        .and_then(|l| l.set_nonblocking(true).map(|()| l))
        .map_err(|e| format!("cannot listen on the abstract socket `{name}`: {e}"))?;
    let token = format!("{:016x}{:016x}", random_u64(1), random_u64(2));
    Ok(Listening { listener, name, token })
}

impl Listening {
    /// `SLIP_CI_TEST_PLAN`'s value: `<abstract name>:<token>`.
    pub fn plan_value(&self) -> OsString {
        OsString::from(format!("{}:{}", self.name, self.token))
    }

    /// The token.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// The socket's abstract name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Starts the accept thread, which serves one connection at a time
    /// through [`serve_one`] until [`Session::finish`].
    pub fn start(self, e: Vec<Vec<u8>>, restore: Vec<(OsString, OsString)>) -> Session {
        let Listening { listener, token, .. } = self;
        let plan = Plan { e, token: token.into_bytes(), restore };
        let stop = Arc::new(AtomicBool::new(false));
        let stop_seen = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("slip-ci-session".to_owned())
            .spawn(move || accept_loop(&listener, &plan, &stop_seen));
        Session { stop, thread }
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
    stop: Arc<AtomicBool>,
    thread: std::io::Result<JoinHandle<State>>,
}

impl Session {
    /// After cargo has exited: stops the accept thread (it first serves
    /// every connection already waiting; its end closes the listener and
    /// frees the name) and returns the state. A thread that could not
    /// start or panicked is a violation.
    pub fn finish(self) -> State {
        self.stop.store(true, Ordering::Release);
        match self.thread {
            Ok(handle) => handle.join().unwrap_or_else(|_| State {
                violations: vec!["the gate's listener thread panicked".to_owned()],
                ..State::default()
            }),
            Err(e) => State {
                violations: vec![format!("cannot start the gate's listener thread: {e}")],
                ..State::default()
            },
        }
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

    /// WP-258 fix round 5 (re-check e MF1): the session's socket is an
    /// abstract address, `slip-ci-s-<16 hex>`, of the same length on every
    /// host (no scratch path in it); two sessions have two names; a
    /// wrapper reaches it while it runs and the name is free once
    /// `finish` returns.
    #[cfg(target_os = "linux")]
    #[test]
    fn wp258_session_socket_is_abstract() {
        let (a, b) = (open().unwrap(), open().unwrap());
        assert_ne!(a.name(), b.name());
        for l in [&a, &b] {
            let hex = l.name().strip_prefix(SESSION_NAME_PREFIX).unwrap();
            assert!(hex.len() == 16 && hex.bytes().all(|c| c.is_ascii_hexdigit()), "{hex}");
            assert_eq!(l.token().len(), 32);
            let plan = l.plan_value().into_string().unwrap();
            assert_eq!(plan, format!("{}:{}", l.name(), l.token()));
        }
        let name = a.name().to_owned();
        let token = a.token().as_bytes().to_vec();
        let session = a.start(vec![b"/t/a-1".to_vec()], Vec::new());
        let mut conn = connect_abstract(name.as_bytes()).unwrap();
        conn.write_all(&encode_request(&token, &inv(&["/t/a-1"])).unwrap()).unwrap();
        conn.shutdown(std::net::Shutdown::Write).unwrap();
        let mut reply = Vec::new();
        conn.read_to_end(&mut reply).unwrap();
        assert_eq!(Reply::parse(&reply), Some(Reply::Pass));
        let state = session.finish();
        assert!(state.records.contains_key(&0) && state.violations.is_empty(), "{state:?}");
        // `finish` closed the listener, but another test in this process
        // may be spawning a child: between its clone and its exec the
        // child holds a copy of every fd, the CLOEXEC listener included,
        // so the name answers until that exec. Poll until refused, with a
        // deadline; the name must still be refused in the end.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let gone = loop {
            match connect_abstract(name.as_bytes()) {
                Err(e) => break e,
                Ok(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(c) => panic!("the name still answers 5 s after `finish`: {c:?}"),
            }
        };
        assert_eq!(gone.kind(), std::io::ErrorKind::ConnectionRefused, "{gone}");
        drop(b);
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
