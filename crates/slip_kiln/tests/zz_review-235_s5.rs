//! Review of WP-235 (probe): `session.rs::s5_cancel_from_another_thread`'s
//! (B) handshake has no backstop. When the run ends before `host(1, 0)` (any
//! regression that stops `forever` early or fails it before its host call),
//! the canceller thread blocks in `rx.recv()` forever, because the sender
//! lives in `handler`, which outlives the `std::thread::scope`. The scope
//! then never joins: the test hangs instead of failing.

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use slip_kiln::session::{
    Budget, Cancel, CompileError, Handler, Out, Session, TransformCommand, with_transform,
};

const BUDGET: Budget = Budget { steps: 1 << 32, bytes: 256 << 20, depth: 4096 };
const STACK: usize = 64 << 20;

const PRELUDE: &str = r"
using u64 = unsigned long long;
consteval u64 host(unsigned op, u64 a) {
  u64 in[1] = {a};
  const char bin[1] = {0};
  u64 out[1] = {0};
  char bout[1] = {0};
  return __builtin_kiln_host_call(op, in, 1, bin, 0, out, 1, bout, 1);
}
";

fn command(name: &str, text: &str) -> TransformCommand {
    let dir = common::work_root().join(format!("zz-review-235-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    let file = dir.join(format!("{name}.cpp"));
    std::fs::write(&file, text).unwrap();
    let inc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource/include");
    let inc: PathBuf = std::fs::canonicalize(inc).unwrap();
    TransformCommand::new(inc, &[], file).expect("a valid command")
}

fn with<R: Send>(cmd: &TransformCommand, f: impl FnOnce(&mut Session<'_>) -> R + Send) -> R {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(s, || {
                with_transform(cmd, STACK - (1 << 20), |o: Result<Session<'_>, CompileError>| {
                    f(&mut o.expect("compiles"))
                })
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

struct SignalOnCall(Option<mpsc::Sender<()>>);
impl Handler for SignalOnCall {
    fn call(&mut self, _: u32, _: &[u64], _: &[u8], _: &mut dyn Out) -> Result<u64, String> {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
        Ok(0)
    }
}

/// The exact handshake of `s5_cancel_from_another_thread`, on a `forever`
/// that ends before its host call (standing in for a regression). The body
/// runs on a thread of its own; it never finishes.
#[test]
fn zz_review_235_s5_handshake_hangs_when_the_run_ends_early() {
    let cmd = command(
        "s5early",
        &format!(
            "{PRELUDE}consteval void forever() {{
               for (u64 i = 0; i < 2000; ++i) {{}}
               return;
               host(1, 0);
             }}"
        ),
    );
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::spawn(move || {
        with(&cmd, |s| {
            let forever = s.entry("forever").unwrap();
            let cancel = Cancel::new();
            let budget = Budget { steps: u64::MAX, ..BUDGET };
            let (tx, rx) = mpsc::channel();
            let mut handler = SignalOnCall(Some(tx));
            let during = std::thread::scope(|t| {
                let other = cancel.clone();
                t.spawn(move || {
                    if rx.recv().is_ok() {
                        other.cancel();
                    }
                });
                s.run(forever, &mut handler, budget, &cancel)
            });
            let _ = during;
        });
        let _ = done_tx.send(());
    });
    let r = done_rx.recv_timeout(Duration::from_secs(20));
    assert!(r.is_ok(), "the s5 handshake hung: the run ended, the canceller never returned");
}
