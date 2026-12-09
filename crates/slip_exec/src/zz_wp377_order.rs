//! Review probe (WP-377): `Spawning::spawned` keeps a late spawn in flight
//! until its kill is added to `killed_late`, so the shutdown's count includes
//! it. Loops the forced interleaving many times, with busy threads to raise
//! preemption, and counts rounds whose shutdown returned 0 for a killed late
//! child. Set ZZ_WP377_ROUNDS (default 2000).
use super::*;
use std::process::Stdio;

#[test]
fn zz_wp377_late_spawn_always_counted() {
    let rounds: usize =
        std::env::var("ZZ_WP377_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let burners: Vec<_> = (0..4)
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
    for _ in 0..rounds {
        let t: &'static Table = Box::leak(Box::new(Table::new()));
        let late = t.begin_spawn().unwrap();
        let h = thread::spawn(move || {
            let st = t.changed.wait_while(t.lock(), |st| !st.shutdown).unwrap_or_else(PoisonError::into_inner);
            drop(st);
            let mut c = Command::new("sh");
            c.args(["-c", "sleep 30; :"]).stdin(Stdio::null());
            let c = configure(&mut c).spawn().unwrap();
            let entry = Arc::new(Entry {
                pid: c.id(),
                state: Mutex::new(EntryState { child: c, status: None, killed: None }),
            });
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
    for b in burners {
        b.join().unwrap();
    }
    eprintln!("zz_wp377: {wrong} of {rounds} rounds miscounted the late child");
    assert_eq!(wrong, 0, "{wrong} of {rounds} rounds miscounted the late child");
}

/// Starts a shutdown of `t` on its own thread and waits until it has begun.
fn begin_shutdown(t: &'static Table) -> std::sync::mpsc::Receiver<usize> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(t.shutdown(Duration::from_mins(10)));
    });
    drop(t.changed.wait_while(t.lock(), |st| !st.shutdown).unwrap_or_else(PoisonError::into_inner));
    rx
}

/// Waits (bounded, 60 s) until the late child is in `live`; `spawned` does
/// not notify before its kill, so this polls. Returns `spawning` then.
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

fn late_entry(script: &str) -> Arc<Entry> {
    let mut c = Command::new("sh");
    c.args(["-c", script]).stdin(Stdio::null());
    let c = configure(&mut c).spawn().unwrap();
    Arc::new(Entry { pid: c.id(), state: Mutex::new(EntryState { child: c, status: None, killed: None }) })
}

/// Deterministic: while a late child's kill is pending (its entry is locked
/// here, so `Entry::kill` blocks), the spawn is still in flight, so the
/// shutdown cannot finish (and return its count) before the kill is counted.
#[test]
fn zz_wp377_late_spawn_stays_in_flight_until_counted() {
    static T: Table = Table::new();
    let late = T.begin_spawn().unwrap();
    let rx = begin_shutdown(&T);
    let entry = late_entry("sleep 30; :");
    let guard = entry.lock();
    let e2 = Arc::clone(&entry);
    let h = thread::spawn(move || late.spawned(&e2));
    // Wait until `spawned` has registered it (and is now blocked in the kill).
    let spawning = registered(&T);
    drop(guard);
    h.join().unwrap();
    assert_eq!(spawning, 1, "a late spawn left flight before its kill was counted");
    assert_eq!(rx.recv_timeout(Duration::from_mins(1)).unwrap(), 1);
}

/// Deterministic: a late child that its owner reaped before the late kill
/// (so the kill signals nothing) is not counted (WP-377 spec: a child
/// already reaped is not signalled, so it is not counted).
#[test]
fn zz_wp377_late_child_reaped_before_kill_not_counted() {
    static T: Table = Table::new();
    let late = T.begin_spawn().unwrap();
    let rx = begin_shutdown(&T);
    let entry = late_entry(":");
    let mut guard = entry.lock();
    let e2 = Arc::clone(&entry);
    let h = thread::spawn(move || late.spawned(&e2));
    let _ = registered(&T);
    // Reaped (as `Entry::reap` does) before `spawned` gets to kill it.
    let s = guard.child.wait().unwrap();
    guard.status = Some(s);
    drop(guard);
    h.join().unwrap();
    T.remove(entry.pid);
    assert_eq!(rx.recv_timeout(Duration::from_mins(1)).unwrap(), 0);
}
