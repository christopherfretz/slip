import sys
M = {
 "M1": ("crates/slip_kiln/src/written_assoc.rs",
        "    if let Some(entry) = cache.types.get(&tid) {",
        "    if let Some(entry) = cache.types.get(&tid).filter(|_| false) {"),
 "M2": ("crates/slip_apply/src/compose.rs",
        "    if let Some((from, stop, end)) = *memo\n        && from < i",
        "    if let Some((from, stop, end)) = *memo\n        && false\n        && from < i"),
 "M3": ("crates/slip_reduce/src/fold.rs",
        "        blob_decodes += 1;\n        let blob = FactBlob::from_bytes(&bytes)",
        "        for _ in 1..multiplicity { blob_decodes += 1; let _ = std::hint::black_box(FactBlob::from_bytes(&bytes)); }\n        blob_decodes += 1;\n        let blob = FactBlob::from_bytes(&bytes)"),
 "M10": ("crates/slip_digest/src/types.rs",
        "        let use_memo = self.head_depth_base.is_none()\n            || !self",
        "        let use_memo = self.head_depth_base.is_none()\n            || false && !self"),
 # reviewer's own: a counter that lies (the WP-180 FR3 bug shape, per-read undef scan, in a pass counted by output size)
 "X1": ("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box(record.undefs().iter().filter(|u| u.name == r.name).count());\n"),
 # reviewer's own: an uncounted quadratic in the expression walk (a cycle check over the stack)
 "X2": ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box(stack.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);"),
 # reviewer's own (B): a sleep-ordered race in production: `reading` cleared before the late byte is back
 "X3": ("crates/slip_exec/src/jobserver.rs",
        "                    sh.give_back(b);\n                    None",
        "                    st.reading = false;\n                    drop(st);\n                    std::thread::sleep(std::time::Duration::from_millis(20));\n                    st = sh.lock();\n                    sh.give_back(b);\n                    None"),
 # reviewer's own: budget 0 no longer disables the pressure killer
 "X5": ("crates/slip_exec/src/admission.rs",
        "        let mut out = Vec::new();\n        if self.config.budget == 0 {\n            return out;\n        }",
        "        let mut out = Vec::new();"),
 # reviewer's own (B): late spawn not killed as it registers -> shutdown waits its whole grace
 "X6": ("crates/slip_exec/src/process.rs",
        "            if st.live.is_empty() && st.spawning == 0 {\n                break;\n            }",
        "            if st.live.is_empty() && st.spawning == 0 && false {\n                break;\n            }"),
 # reviewer's own (B): one fold wakes one parked worker, not all
 "X7": ("crates/slip_reduce/src/lib.rs",
        "                    if f.folded != before {\n                        wake.notify_all();",
        "                    if f.folded != before {\n                        wake.notify_one();"),
}
k = sys.argv[1]
f, old, new = M[k]
s = open(f).read()
assert s.count(old) == 1, (k, s.count(old))
open(f, "w").write(s.replace(old, new))
print(f)
