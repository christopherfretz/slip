#!/usr/bin/env python3
"""Review of WP-265 (probe): apply one named mutant in place (no restore)."""
import sys

DRV = "crates/slip_refactor/tests/common/migrate_driver.rs"
POOL = "crates/slip_exec/tests/pool.rs"
INC = "crates/slip_kiln/src/inclusions.rs"

CB_START = "                    |unit| {\n"
CB_END = "(out, front_end_ticks(worker))"
TOTAL = "coord_dt.zip(worker_cpu_ticks).map(|(a, b)| a.saturating_add(b))"
WORKER = "(dt.zip(fe).map(|(a, b)| a.saturating_add(b)), res)"

MUTANTS = {
    # Z6: the front-end reading becomes a delta from the callback's start.
    "Z6": (DRV, [(CB_START, CB_START + "                        let cb0 = thread_cpu_ticks();\n", 2),
                 (CB_END, "(out, front_end_ticks(worker).zip(cb0).map(|(a, b)| a.saturating_sub(b)))", 2)]),
    # Z6-start: the absolute reading taken at the callback's entry.
    "Z6-start": (DRV, [(CB_START, CB_START + "                        let fe0 = front_end_ticks(worker);\n", 2),
                       (CB_END, "(out, fe0)", 2)]),
    # Z7: the coordinator's own delta dropped from the total.
    "Z7": (DRV, [(TOTAL, "coord_dt.zip(worker_cpu_ticks).map(|(_a, b)| b)", 3)]),
    # Z8: each worker thread's own delta dropped (front-end reading kept).
    "Z8": (DRV, [(WORKER, "(dt.zip(fe).map(|(_a, b)| b), res)", 2)]),
    # C: no second `worker_image` look after the reads.
    "C": (POOL, [("            && worker_image(pid) == image\n", "", 1)]),
    # E: the non-empty `environ` rule dropped.
    "E": (POOL, [("            && !limits.is_empty()\n            && !environ.is_empty();\n",
                  "            && !limits.is_empty();\n", 1)]),
    # K: `FakeSampler::calls` never counts (is `calls() == 0` vacuous?).
    "K": (POOL, [("        self.calls.fetch_add(1, Ordering::Relaxed);\n", "", 1)]),
    # N10: X1's per-read undef rescan through the RAW record that
    # `from_record_counted` still holds beside the metered view.
    "N10": (INC, [("        let stream = build_stream(&mrec, sm, main_file, &rows, tracked, &def_origin);\n",
                   "        let stream = build_stream(&mrec, sm, main_file, &rows, tracked, &def_origin);\n"
                   "        for c in 0..record.conds().len() {\n"
                   "            for r in record.reads(CondIx::from_index(c)) {\n"
                   "                std::hint::black_box(record.undefs().iter().filter(|u| u.name == r.name).count());\n"
                   "            }\n"
                   "        }\n", 1)]),
}

name = sys.argv[1]
path, edits = MUTANTS[name]
s = open(path).read()
for old, new, count in edits:
    got = s.count(old)
    if got != count:
        sys.exit(f"{name}: anchor found {got} times, want {count}: {old!r}")
    s = s.replace(old, new)
open(path, "w").write(s)
print(path)
