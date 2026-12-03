"""Re-check b of WP-235 FR1: mutant definitions. Usage: python3 -I zz_review-235b_mutants.py KEY
(run from the worktree root). Each entry is a list of (file, old, new) edits; old must occur once."""
import sys
M = {
 # round 1 verbatim
 "X1": [("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box(record.undefs().iter().filter(|u| u.name == r.name).count());\n")],
 "X2": [("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box(stack.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);")],
 "X3": [("crates/slip_exec/src/jobserver.rs",
        "                    sh.give_back(b);\n                    None",
        "                    st.reading = false;\n                    drop(st);\n                    std::thread::sleep(std::time::Duration::from_millis(20));\n                    st = sh.lock();\n                    sh.give_back(b);\n                    None")],
 "X5": [("crates/slip_exec/src/admission.rs",
        "        let mut out = Vec::new();\n        if self.config.budget == 0 {\n            return out;\n        }",
        "        let mut out = Vec::new();")],
 "X6": [("crates/slip_exec/src/process.rs",
        "            if st.live.is_empty() && st.spawning == 0 {\n                break;\n            }",
        "            if st.live.is_empty() && st.spawning == 0 && false {\n                break;\n            }")],
 "X7": [("crates/slip_reduce/src/lib.rs",
        "                    if f.folded != before {\n                        wake.notify_all();",
        "                    if f.folded != before {\n                        wake.notify_one();")],
 # neon's
 "X2-local": [("crates/slip_digest/src/local.rs",
        "        w.bump_local_steps(w.local.record.types.take_visits());\n        if !w.local.record.seen.insert(t) {",
        "        std::hint::black_box(w.local.record.types.iter().any(|&x| x == t));\n        w.bump_local_steps(w.local.record.types.take_visits());\n        if !w.local.record.seen.insert(t) {")],
 "M3": [("crates/slip_reduce/src/fold.rs",
        "        blob_decodes += 1;\n        let blob = FactBlob::from_bytes(&bytes)",
        "        for _ in 1..multiplicity { blob_decodes += 1; let _ = std::hint::black_box(FactBlob::from_bytes(&bytes)); }\n        blob_decodes += 1;\n        let blob = FactBlob::from_bytes(&bytes)")],
 # mine: MF-4's original defect (handler outlives the scope, canceller blocks in recv)
 "S5-orig": [("crates/slip_kiln/tests/session.rs",
        "    let (tx, rx) = mpsc::channel();\n    std::thread::scope(|t| {",
        "    let (tx, rx) = mpsc::channel();\n    let mut handler = SignalOnCall(Some(tx));\n    std::thread::scope(|t| {"),
       ("crates/slip_kiln/tests/session.rs",
        "            match rx.recv_timeout(HANDSHAKE_BACKSTOP) {",
        "            let _ = HANDSHAKE_BACKSTOP;\n            match rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) {"),
       ("crates/slip_kiln/tests/session.rs",
        "        let mut handler = SignalOnCall(Some(tx));\n        let report = s.run(entry, &mut handler, budget, cancel);\n        drop(handler);\n        report",
        "        s.run(entry, &mut handler, budget, cancel)")],
 # mine (Y1): a loop over the inner Vec that bypasses WorkIter (a slice accessor)
 "Y1-bypass": [("crates/slip_digest/src/walk.rs",
        "    #[inline]\n    pub(crate) fn take_visits(&self) -> u64 {",
        "    #[inline]\n    pub(crate) fn as_slice(&self) -> &[T] {\n        &self.buf\n    }\n\n    #[inline]\n    pub(crate) fn take_visits(&self) -> u64 {"),
       ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box(stack.as_slice().iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);")],
 # mine (Y2): the canceller races the next run: detached, and cancels when the run ends early
 "Y2-s5-race": [("crates/slip_kiln/tests/session.rs",
        "        t.spawn(move || {\n            // Wait until the entry signals us",
        "        let _ = t;\n        std::thread::spawn(move || {\n            // Wait until the entry signals us"),
       ("crates/slip_kiln/tests/session.rs",
        "                Err(mpsc::RecvTimeoutError::Disconnected) => {}",
        "                Err(mpsc::RecvTimeoutError::Disconnected) => other.cancel(),")],
 # mine (Y3): chain() back to the bulk count MF-2 named
 "Y3-chain-bulk": [("crates/slip_digest/src/units.rs",
        "            iterated = true;\n            self.count_work(1);\n            self.bump_chain_steps(1);\n",
        "            iterated = true;\n"),
       ("crates/slip_digest/src/units.rs",
        "            if !iterated {\n                self.count_work(1);\n                self.bump_chain_steps(1);\n            }\n            out.push(e);\n        }\n",
        "            let _ = iterated;\n            out.push(e);\n        }\n        self.count_work(out.len() as u64);\n        self.bump_chain_steps(out.len() as u64);\n")],
 # mine (Y4): the clear() visits bug neon fixed in aa1b6ce76, both halves reverted
 "Y4-clear": [("crates/slip_digest/src/walk.rs",
        "        self.buf.clear();\n        self.visits.set(0);",
        "        self.buf.clear();"),
       ("crates/slip_digest/src/local.rs",
        "        w.unit.local.scopes.pop();\n        w.bump_local_steps(w.unit.local.scopes.take_visits());",
        "        w.unit.local.scopes.pop();")],
 # mine (Y5): X1's shape through the module-private `inner` field, bypassing MeteredRecord
 "Y5-inner": [("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box(record.inner.undefs().iter().filter(|u| u.name == r.name).count());\n")],
}
k = sys.argv[1]
for f, old, new in M[k]:
    s = open(f).read()
    assert s.count(old) == 1, (k, f, s.count(old))
    s = s.replace(old, new)
    open(f, "w").write(s)
    print(f)
