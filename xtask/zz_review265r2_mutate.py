#!/usr/bin/env python3
"""WP-265 FR2 mutants: apply one named mutant in place. Usage: mutate.py NAME.
Prints the mutated file paths. Restoring is `git checkout -- <paths>` by the caller."""
import sys

INC = "crates/slip_kiln/src/inclusions.rs"
KB = "crates/slip_kiln/src/metered_record.rs"
KA = "crates/slip_digest/src/metered.rs"
LINT = "xtask/src/lint/metered.rs"
HARN = "xtask/tests/metered_boundary.rs"
DRV = "crates/slip_refactor/tests/common/migrate_driver.rs"

def rescan(r, ind="    "):
    return (f"{ind}for c in 0..{r}.conds().len() {{\n"
            f"{ind}    for r in {r}.reads(CondIx::from_index(c)) {{\n"
            f"{ind}        std::hint::black_box({r}.undefs().iter().filter(|u| u.name == r.name).count());\n"
            f"{ind}    }}\n"
            f"{ind}}}\n")

def raw_rescan(r, ind="    "):
    # The same rescan on a raw `&PpRecord`.
    return rescan(r, ind)

BUILD_SIG = "pub(crate) fn build(\n    record: MeteredRecord<'_>,\n"
BUILD_FIRST = "    let mut rows = inclusion_rows(&record);\n"
STREAM = "    let stream = build_stream(&record, sm, main_file, &rows, tracked, &def_origin);\n"
USE_MR = "use crate::metered_record::MeteredRecord;\n"
FORWARD = "        Self::from_record_counted(record, sm, interner, main_file).0\n"

TOTAL = "coord_dt.zip(worker_cpu_ticks).map(|(a, b)| a.saturating_add(b))"
WORKER = "(dt.zip(fe).map(|(a, b)| a.saturating_add(b)), res)"
CB_END = "                        burn_cpu(burn.cb);\n                        (out, front_end_ticks(worker))\n"
CB_OPEN = "                    |unit| {\n                        let out = (|| {\n"

MUTANTS = {
    # Re-check 1 WA-a: `build` asks for the raw record under a `use … as` alias.
    "WA-use-as": [(INC, [
        (USE_MR, USE_MR + "use crate::kiln::pp::PpRecord as ZzRec;\n", 1),
        (BUILD_SIG, "pub(crate) fn build(\n    record: &ZzRec,\n", 1),
        (BUILD_FIRST, raw_rescan("record") + "    let record: MeteredRecord<'_> = todo!();\n" + BUILD_FIRST, 1)])],
    # Re-check 1 WA-b: a generic parameter bounded by `Borrow<PpRecord>`.
    "WA-generic": [(INC, [
        (BUILD_SIG, "pub(crate) fn build<R: std::borrow::Borrow<crate::kiln::pp::PpRecord>>(\n    record: &R,\n", 1),
        (BUILD_FIRST, "    let zz_raw: &crate::kiln::pp::PpRecord = std::borrow::Borrow::borrow(record);\n"
         + raw_rescan("zz_raw") + "    let record: MeteredRecord<'_> = todo!();\n" + BUILD_FIRST, 1)])],
    # Re-check 1 WA-c: the forward calls a method on the raw record.
    "WA-forward-method": [(KB, [(FORWARD, "        Self::from_record_counted(record.zz_rescanned(), sm, interner, main_file).0\n", 1)]),
        (INC, [(USE_MR, USE_MR + "\npub(crate) trait ZzRescan {\n    fn zz_rescanned(&self) -> &Self;\n}\n\n"
                 "impl ZzRescan for crate::kiln::pp::PpRecord {\n    fn zz_rescanned(&self) -> &Self {\n"
                 + raw_rescan("self", "        ") + "        self\n    }\n}\n", 1)]),
        (KB, [("use crate::inclusions::Inclusions;\n", "use crate::inclusions::{Inclusions, ZzRescan};\n", 1)])],
    # Review 0 N10: the raw record beside the view, as one more parameter.
    "N10-param": [(INC, [
        (BUILD_SIG, BUILD_SIG + "    raw: &crate::kiln::pp::PpRecord,\n", 1),
        (BUILD_FIRST, raw_rescan("raw") + BUILD_FIRST, 1)])],
    # Review 0 N10 through the view: counted, so G2 fails by its count.
    "N10-view": [(INC, [(STREAM, STREAM + rescan("record"), 1)])],
    # WP-235 re-check c R1, inside kernel A.
    "R1": [(KA, [("use ::std::slice::Iter;\n", "use ::std::slice::Iter;\nuse ::std::ops::Deref as Dr;\n\nimpl<T> Dr for WorkStack<T> {\n    type Target = [T];\n    fn deref(&self) -> &[T] {\n        &self.buf\n    }\n}\n", 1)])],
    # WP-235 re-check c R2, inside kernel A.
    "R2": [(KA, [("    /// Ends the metering.\n    #[inline]\n    pub(crate) fn finish",
                  "    #[allow(dead_code, reason = \"mutant\")]\n    pub(crate) fn contains<T: PartialEq>(&self, x: &T) -> bool\n    where\n        L: ListStore<T>,\n    {\n        self.items.as_slice().contains(x)\n    }\n\n    /// Ends the metering.\n    #[inline]\n    pub(crate) fn finish", 1)])],
    # Kernel accessors stop counting (the pin is updated by the caller).
    "K-witer": [(KA, [("impl<'a, T> Iterator for WorkIter<'a, T> {\n    type Item = &'a T;\n\n    #[inline]\n    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        self.visits.set(self.visits.get().saturating_add(1));\n        Some(item)\n",
                       "impl<'a, T> Iterator for WorkIter<'a, T> {\n    type Item = &'a T;\n\n    #[inline]\n    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        let _ = self.visits;\n        Some(item)\n", 1)])],
    "K-miter": [(KB, [("    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        self.steps.set(self.steps.get().saturating_add(1));\n        Some(item)\n",
                       "    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        let _ = self.steps;\n        Some(item)\n", 1)])],
    "K-get": [(KB, [("    pub(crate) fn get(&self, index: usize) -> Option<&'a T> {\n        self.steps.set(self.steps.get().saturating_add(1));\n",
                     "    pub(crate) fn get(&self, index: usize) -> Option<&'a T> {\n", 1)])],
    "K-scalar": [(KB, [("    pub(crate) fn def(&self, d: DefIx) -> &'a Definition {\n        self.bump(1);\n",
                        "    pub(crate) fn def(&self, d: DefIx) -> &'a Definition {\n", 1)])],
    # Each lint clause dropped.
    "M-pin": [(LINT, [("        pinned(repo, k, &mut out);\n", "", 1)])],
    "M-mount": [(LINT, [("        mounted(repo, k, &lib, &mut out);\n", "", 1)])],
    "M-extern": [(LINT, [("            if w[0].text == \"extern\" && w[1].text == \"crate\" {", "            if false && w[0].text == \"extern\" && w[1].text == \"crate\" {", 1)])],
    # The boundary harness accepts any error.
    "M-marks": [(HARN, [("    if want.is_empty() || &got != want {", "    if got.is_empty() {", 1)])],
    # The CPU backstop drops one term.
    "Z6": [(DRV, [(CB_OPEN, "                    |unit| {\n                        let zz_t0 = front_end_ticks(worker);\n                        let out = (|| {\n", 2),
                  (CB_END, "                        burn_cpu(burn.cb);\n                        (out, front_end_ticks(worker).zip(zz_t0).map(|(b, a)| b.saturating_sub(a)))\n", 2)])],
    "Z6-start": [(DRV, [(CB_OPEN, "                    |unit| {\n                        let zz_fe = front_end_ticks(worker);\n                        let out = (|| {\n", 2),
                        (CB_END, "                        burn_cpu(burn.cb);\n                        (out, zz_fe)\n", 2)])],
    # WP-266 carry-overs on the refactored `record_worker`.
    "C": [("crates/slip_exec/tests/pool.rs", [("            && worker_image(pid) == image\n", "", 1)])],
    "E": [("crates/slip_exec/tests/pool.rs", [("            && !environ.is_empty();\n", ";\n", 1), ("            && !limits.is_empty()\n", "            && !limits.is_empty()\n", 1)])],
    "Z7": [(DRV, [(TOTAL, "coord_dt.zip(worker_cpu_ticks).map(|(_a, b)| b)", 3)])],
    "Z8": [(DRV, [(WORKER, "(dt.zip(fe).map(|(_a, b)| b), res)", 2)])],
}


# ---- review-265r2's own mutants (outside the kernels) ----
UNITS = "crates/slip_digest/src/units.rs"
STORE_PUSH = "    fn push(&mut self, item: DeclId) {\n        SmallDecls::push(self, item);\n"
STORE_LEN = "    fn len(&self) -> usize {\n        <[DeclId]>::len(self)\n"
MF2_NEXT = "    /// Counts one candidate `canonical_decl` keys, or (`read`) reads.\n"
MUTANTS.update({
    # TAKE-discard2: forward the honest visits, then rescan and drop only the
    # rescan's count (the sink of kernel A's meter is outside code).
    "TAKE-discard2": [(UNITS, [("            let d = if template {\n",
        "            let zz_keep = out.take_visits();\n            self.count_work(zz_keep);\n            self.bump_chain_steps(zz_keep);\n            std::hint::black_box(out.iter().any(|&prev| prev == d));\n            let _ = out.take_visits();\n            let d = if template {\n", 1)])],
    # TAKE-discard: a rescan through the metered iterator (counted in the
    # kernel's Cell), whose count the outside caller then drops.
    "TAKE-discard": [(UNITS, [("            out.push(d);\n        }\n",
        "            std::hint::black_box(out.iter().any(|&prev| prev == d));\n            let _ = out.take_visits();\n            out.push(d);\n        }\n", 1)])],
    # Review 0's K (refs/archive/review-265 zz_review-265_mutate.py:31): drop the `calls` increment.
    "K": [("crates/slip_exec/tests/pool.rs", [("        self.calls.fetch_add(1, Ordering::Relaxed);\n", "", 1)])],
    # WA-store-push: MF-2's own shape (a `contains` scan per redeclaration),
    # written in the store impl of `units.rs`, outside kernel A.
    "WA-store-push": [(UNITS, [(STORE_PUSH,
        "    fn push(&mut self, item: DeclId) {\n        std::hint::black_box(<[DeclId]>::iter(self).any(|&p| p == item));\n        SmallDecls::push(self, item);\n", 1)])],
    # WA-store-len: `len` scans the store; `chain` calls it per redeclaration.
    "WA-store-len": [(UNITS, [(STORE_LEN,
        "    fn len(&self) -> usize {\n        <[DeclId]>::iter(self).count()\n", 1)])],
    # The instrumented form of WA-store-push plus a probe test: the hidden
    # scan visits tri(n) elements while chain_steps stays n.
    "WA-store-probe": [(UNITS, [
        (STORE_PUSH,
         "    fn push(&mut self, item: DeclId) {\n        #[cfg(test)]\n        tests::ZZ_SCANNED.with(|c| c.set(c.get() + <[DeclId]>::iter(self).filter(|&&p| p != item).count() as u64));\n        SmallDecls::push(self, item);\n", 1),
        (MF2_NEXT,
         "    thread_local! { pub(super) static ZZ_SCANNED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }\n\n"
         "    #[test]\n    fn zz_review265r2_store_scan_is_uncounted() {\n"
         "        for n in [50usize, 500] {\n"
         "            let src = format!(\"{}int x = 1;\\n\", \"extern int x;\\n\".repeat(n - 1));\n"
         "            let (len, steps, scanned) = with_walk(&src, |w| {\n"
         "                let x = w.entity(named(w, \"x\", DeclKind::Var)[0]);\n"
         "                w.digest_work.reset();\n"
         "                ZZ_SCANNED.with(|c| c.set(0));\n"
         "                let chain = w.chain(x);\n"
         "                (chain.len(), w.digest_work.snapshot().chain_steps, ZZ_SCANNED.with(std::cell::Cell::get))\n"
         "            });\n"
         "            let tri = (n as u64) * (n as u64 - 1) / 2;\n"
         "            eprintln!(\"zz n={n} len={len} chain_steps={steps} scanned_uncounted={scanned}\");\n"
         "            assert_eq!((len, steps, scanned), (n, n as u64, tri));\n"
         "        }\n    }\n\n" + MF2_NEXT, 1)])],
    # Second mounts of a kernel under another name, outside the kernels.
    "MOUNT2-A": [("crates/slip_digest/src/walk.rs", [("\n#[cfg(test)]\n#[path = \"late_tests.rs\"]", "\n#[allow(dead_code, unused_imports)]\n#[path = \"metered.rs\"]\nmod zz_copy;\n\n#[cfg(test)]\n#[path = \"late_tests.rs\"]", 1)])],
    "MOUNT2-B": [("crates/slip_kiln/src/inclusions.rs", [("pub(crate) fn build(\n", "#[allow(dead_code, unused_imports)]\n#[path = \"metered_record.rs\"]\nmod zz_copy;\n\npub(crate) fn build(\n", 1)])],
    "INCLUDE-A": [("crates/slip_digest/src/walk.rs", [("\n#[cfg(test)]\n#[path = \"late_tests.rs\"]", "\n#[allow(dead_code)]\nmod zz_copy {\n    include!(\"metered.rs\");\n    impl<T> WorkStack<T> {\n        pub(crate) fn zz_raw(&self) -> &[T] {\n            &self.buf\n        }\n    }\n}\n\n#[cfg(test)]\n#[path = \"late_tests.rs\"]", 1)])],
    # Clause 2's crate-root check under TOML spellings cargo accepts.
    "ROOT-quoted": [("crates/slip_digest/Cargo.toml", [("[dev-dependencies]\n", "[\"lib\"]\npath = \"src/zz_lib.rs\"\n\n[dev-dependencies]\n", 1)])],
    "ROOT-inline": [("crates/slip_digest/Cargo.toml", [("[package]\n", "lib = { path = \"src/zz_lib.rs\" }\n\n[package]\n", 1)])],
    "ROOT-dotted": [("crates/slip_digest/Cargo.toml", [("[package]\n", "lib.path = \"src/zz_lib.rs\"\n\n[package]\n", 1)])],
})

name = sys.argv[1]
touched = []
for path, edits in MUTANTS[name]:
    s = open(path).read()
    for old, new, count in edits:
        got = s.count(old)
        if got != count:
            sys.exit(f"{name}: {path}: anchor found {got} times, want {count}: {old!r}")
        s = s.replace(old, new)
    open(path, "w").write(s)
    if path not in touched:
        touched.append(path)
print(" ".join(touched))
