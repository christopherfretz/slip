#!/usr/bin/env python3
"""Re-check 1 of WP-265 FR1 (probe): apply one named mutant in place (no restore)."""
import sys

INC = "crates/slip_kiln/src/inclusions.rs"
DRV = "crates/slip_refactor/tests/common/migrate_driver.rs"

def rescan(r, ind="        "):
    return (f"{ind}for c in 0..{r}.conds().len() {{\n"
            f"{ind}    for r in {r}.reads(CondIx::from_index(c)) {{\n"
            f"{ind}        std::hint::black_box({r}.undefs().iter().filter(|u| u.name == r.name).count());\n"
            f"{ind}    }}\n"
            f"{ind}}}\n")

SHADOW = "        let record = MeteredRecord::new(record, &steps);\n"
STREAM = "        let stream = build_stream(&record, sm, main_file, &rows, tracked, &def_origin);\n"
COUNTED_SIG = ("    pub fn from_record_counted(\n        record: &PpRecord,\n")
FORWARD = "        Self::from_record_counted(record, sm, interner, main_file).0\n"
USE_MR = "use metered::MeteredRecord;\n"

TOTAL = "coord_dt.zip(worker_cpu_ticks).map(|(a, b)| a.saturating_add(b))"
WORKER = "(dt.zip(fe).map(|(a, b)| a.saturating_add(b)), res)"

MUTANTS = {
    # Review 0's Z7 / Z8 re-run at head.
    "Z7": (DRV, [(TOTAL, "coord_dt.zip(worker_cpu_ticks).map(|(_a, b)| b)", 3)]),
    "Z8": (DRV, [(WORKER, "(dt.zip(fe).map(|(_a, b)| b), res)", 2)]),
    # Review 0's N10 re-run at head: the rescan now goes through the metered view.
    "N10-view": (INC, [(STREAM, STREAM + rescan("record"), 1)]),
    # Control: raw rescan before the shadow (refused by the lint, v16 shape).
    "C-before-shadow": (INC, [(SHADOW, rescan("record") + SHADOW, 1)]),
    # Control: raw rescan inside the second argument of `MeteredRecord::new`.
    "C-in-new-arg": (INC, [(SHADOW,
        "        let record = MeteredRecord::new(record, {\n" + rescan("record", "            ")
        + "            &steps\n        });\n", 1)]),
    # Control: a `type` alias of the raw record outside the module.
    "C-type-alias": (INC, [(USE_MR, USE_MR + "type ZzRec = PpRecord;\n", 1),
                           (COUNTED_SIG, "    pub fn from_record_counted(\n        record: &ZzRec,\n", 1),
                           (SHADOW, rescan("record") + SHADOW, 1)]),
    # WA-a: `use … as` alias outside the module hides the raw type from the guard.
    "WA-use-as": (INC, [("use crate::kiln::source::{FileId, Loc, SourceManager};\n",
                         "use crate::kiln::source::{FileId, Loc, SourceManager};\nuse crate::kiln::pp::PpRecord as ZzRec;\n", 1),
                        (COUNTED_SIG, "    pub fn from_record_counted(\n        record: &ZzRec,\n", 1),
                        (SHADOW, rescan("record") + SHADOW, 1)]),
    # WA-b: a generic parameter bounded by `Borrow<PpRecord>`: the param's type has no `PpRecord`.
    "WA-generic": (INC, [(COUNTED_SIG,
        "    pub fn from_record_counted<R: std::borrow::Borrow<PpRecord>>(\n        record: &R,\n", 1),
        (SHADOW, "        let zz_raw: &PpRecord = std::borrow::Borrow::borrow(record);\n"
                 + rescan("zz_raw") + "        let record = MeteredRecord::new(zz_raw, &steps);\n", 1)]),
    # WA-c: `from_record`'s "pure forward" admits a method call on the raw record.
    "WA-forward-method": (INC, [(FORWARD,
        "        Self::from_record_counted(record.zz_rescanned(), sm, interner, main_file).0\n", 1),
        (USE_MR, USE_MR + "\ntrait ZzRescan {\n    fn zz_rescanned(&self) -> &Self;\n}\n\n"
                 "impl ZzRescan for PpRecord {\n    fn zz_rescanned(&self) -> &Self {\n"
                 + rescan("self") + "        self\n    }\n}\n", 1)]),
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
