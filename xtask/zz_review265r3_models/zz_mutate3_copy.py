#!/usr/bin/env python3
"""WP-265 FR3 mutants (design 265r2 table + the 21 of FR2, re-anchored).
Usage: mutate3.py NAME  (applies in place, prints touched paths)
       mutate3.py --hash NAME... (full SHA-256 committed vs mutated, in memory)"""
import hashlib, sys

INC = "crates/slip_kiln/src/inclusions.rs"
KB = "crates/slip_kiln/src/metered_record.rs"
KA = "crates/slip_digest/src/metered.rs"
UNITS = "crates/slip_digest/src/units.rs"
EXPR = "crates/slip_digest/src/expr.rs"
STMT = "crates/slip_digest/src/stmt.rs"
LOCAL = "crates/slip_digest/src/local.rs"
WALK = "crates/slip_digest/src/walk.rs"
LINT = "xtask/src/lint/metered.rs"
LINTRS = "xtask/src/lint.rs"
CI = "xtask/src/ci.rs"
HARN = "xtask/tests/metered_boundary.rs"
DRV = "crates/slip_refactor/tests/common/migrate_driver.rs"
DCARGO = "crates/slip_digest/Cargo.toml"
KCARGO = "crates/slip_kiln/Cargo.toml"
MCARGO = "crates/slip_model/Cargo.toml"

def rescan(r, ind="    "):
    return (f"{ind}for c in 0..{r}.conds().len() {{\n"
            f"{ind}    for r in {r}.reads(CondIx::from_index(c)) {{\n"
            f"{ind}        std::hint::black_box({r}.undefs().iter().filter(|u| u.name == r.name).count());\n"
            f"{ind}    }}\n"
            f"{ind}}}\n")

BUILD_SIG = "pub(crate) fn build(\n    record: MeteredRecord<'_>,\n"
BUILD_FIRST = "    let mut rows = inclusion_rows(&record);\n"
STREAM = "    let stream = build_stream(&record, sm, main_file, &rows, tracked, &def_origin);\n"
USE_MR = "use crate::metered_record::MeteredRecord;\n"
FORWARD = "        Self::from_record_counted(record, sm, interner, main_file).0\n"
TOTAL = "coord_dt.zip(worker_cpu_ticks).map(|(a, b)| a.saturating_add(b))"
WORKER = "(dt.zip(fe).map(|(a, b)| a.saturating_add(b)), res)"
CB_END = "                        burn_cpu(burn.cb);\n                        (out, front_end_ticks(worker))\n"
CB_OPEN = "                    |unit| {\n                        let out = (|| {\n"

CHAIN_NEW = "        let mut out = ChainList::with_buffer(self.chain_buf.take(), self.digest_work.chain());\n"
CHAIN_D = "            let d = if template {\n"
CHAIN_RESCAN = "            std::hint::black_box(out.iter().any(|&prev| prev == d));\n"
EXPR_BIND = "    stack.bind(w.digest_work.expr());\n"
EXPR_NODE = "                write_node(w, s, e, keep, false, &mut items);\n"
SMALL = "impl SmallDecls {\n"
COUNT_SINK = "        if let Some(sink) = self.sink.get() {\n            sink.add(1);\n        }\n"
BIND_BODY = "        if self.sink.get().is_none() && self.sink.set(steps.share()).is_ok() {\n            steps.add(self.total.get());\n        }\n"

MUTANTS = {
    # ---- design 265r2 "Mutants that must die" ----
    # WA-store-push / WA-store-len as written by re-check 2: their site (the
    # `ListStore` impl in units.rs) is gone; applying them must fail.
    "WA-store-push": [(UNITS, [("    fn push(&mut self, item: DeclId) {\n        SmallDecls::push(self, item);\n",
        "    fn push(&mut self, item: DeclId) {\n        std::hint::black_box(<[DeclId]>::iter(self).any(|&p| p == item));\n        SmallDecls::push(self, item);\n", 1)])],
    "WA-store-len": [(UNITS, [("    fn len(&self) -> usize {\n        <[DeclId]>::len(self)\n",
        "    fn len(&self) -> usize {\n        <[DeclId]>::iter(self).count()\n", 1)])],
    # The store impl written back (FR2's shape, with WA-store-push's scan).
    "WA-store-impl": [(UNITS, [(SMALL,
        "impl crate::metered::ListStore<DeclId> for SmallDecls {\n    fn push(&mut self, item: DeclId) {\n        std::hint::black_box(<[DeclId]>::iter(self).any(|&p| p == item));\n        SmallDecls::push(self, item);\n    }\n}\n\n" + SMALL, 1)])],
    "WA-chain-rescan": [(UNITS, [(CHAIN_D, CHAIN_RESCAN + CHAIN_D, 1)])],
    "WA-store-trait": [(KA, [("/// The list `Walk::chain` builds",
        "#[allow(dead_code, reason = \"mutant\")]\npub(crate) trait ListStore<T> {\n    fn push(&mut self, item: T);\n    fn len(&self) -> usize;\n}\n\n/// The list `Walk::chain` builds", 1)])],
    "TAKE-discard2": [(UNITS, [(CHAIN_D,
        "            let zz_keep = out.take_visits();\n            self.count_work(zz_keep);\n            self.bump_chain_steps(zz_keep);\n            std::hint::black_box(out.iter().any(|&prev| prev == d));\n            let _ = out.take_visits();\n" + CHAIN_D, 1)])],
    "BIND-late": [(UNITS, [(CHAIN_NEW, CHAIN_NEW + "        out.bind(&crate::metered::Steps::new());\n", 1), (CHAIN_D, CHAIN_RESCAN + CHAIN_D, 1)])],
    "BIND-late-expr": [(EXPR, [(EXPR_BIND, EXPR_BIND + "    stack.bind(&crate::metered::Steps::new());\n", 1),
        (EXPR_NODE, EXPR_NODE + "                std::hint::black_box(stack.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n", 1)])],
    "BIND-first": [(UNITS, [(CHAIN_NEW, "        let mut out = ChainList::with_buffer(self.chain_buf.take(), &crate::metered::Steps::new());\n", 1)])],
    "NO-bind-expr": [(EXPR, [(EXPR_BIND, "", 1)])],
    "NO-bind-stmt": [(STMT, [("    sts.bind(w.digest_work.stmt());\n", "", 1)])],
    "NO-bind-local": [(LOCAL, [("    record.types.bind(w.digest_work.local());\n", "", 1)])],
    "NO-bind-local-type": [(LOCAL, [("        w.local.record.types.bind(w.digest_work.local());\n", "", 1)])],
    "NO-bind-local-types-both": [(LOCAL, [("    record.types.bind(w.digest_work.local());\n", "", 1),
        ("        w.local.record.types.bind(w.digest_work.local());\n", "", 1)])],
    "NO-bind-local-params": [(LOCAL, [("    record.params.bind(w.digest_work.local());\n", "", 1)])],
    "NO-bind-local-others": [(LOCAL, [("    record.others.bind(w.digest_work.local());\n", "", 1)])],
    "NO-bind-scopes-both": [(LOCAL, [("        w.unit.local.scopes.bind(w.digest_work.local());\n", "", 1),
        ("    w.unit.local.scopes.bind(w.digest_work.local());\n", "", 1)])],
    "K": [("crates/slip_exec/tests/pool.rs", [("self.calls.fetch_add(1, Ordering::Relaxed);\n", "\n", 1)])],
    "NO-bind-scopes-pop": [(LOCAL, [("        w.unit.local.scopes.bind(w.digest_work.local());\n", "", 1)])],
    "NO-bind-scopes-names": [(LOCAL, [("    around.reverse();\n    w.unit.local.scopes.bind(w.digest_work.local());\n", "    around.reverse();\n", 1)])],
    "K-count": [(KA, [(COUNT_SINK, "", 1)])],
    "K-rebind": [(KA, [("use ::std::cell::{Cell, OnceCell};\n", "use ::std::cell::{Cell, RefCell};\n", 1),
        ("    sink: OnceCell<Steps>,\n", "    sink: RefCell<Option<Steps>>,\n", 1),
        ("sink: OnceCell::new() }", "sink: RefCell::new(None) }", 1),
        ("        if let Some(sink) = self.sink.get() {\n", "        if let Some(sink) = self.sink.borrow().as_ref() {\n", 1),
        (BIND_BODY, "        steps.add(self.total.get());\n        *self.sink.borrow_mut() = Some(steps.share());\n", 1)])],
    "ROOT-quoted": [(DCARGO, [("[dev-dependencies]\n", "[\"lib\"]\npath = \"src/zz_lib.rs\"\n\n[dev-dependencies]\n", 1)])],
    "ROOT-inline": [(DCARGO, [("[package]\n", "lib = { path = \"src/zz_lib.rs\" }\n\n[package]\n", 1)])],
    "ROOT-dotted": [(DCARGO, [("[package]\n", "lib.path = \"src/zz_lib.rs\"\n\n[package]\n", 1)])],
    "ROOT-table": [(DCARGO, [("[dev-dependencies]\n", "[lib]\npath = \"src/zz_lib.rs\"\n\n[dev-dependencies]\n", 1)])],
    "STD-rename": [(KCARGO, [("slip_model.workspace = true\n", "std = { package = \"slip_model\", path = \"../slip_model\" }\n", 1)])],
    "STD-libname": [(MCARGO, [("[dependencies]\n", "[lib]\nname = \"std\"\n\n[dependencies]\n", 1)])],
    "STD-optional": [(KCARGO, [("slip_model.workspace = true\n", "std = { package = \"slip_model\", path = \"../slip_model\", optional = true }\n", 1)])],
    "M-root": [(LINT, [("        if !rooted {\n", "        if false && !rooted {\n", 1)])],
    "M-extern-names": [(LINT, [("            .filter(|n| matches!(*n, \"std\" | \"core\" | \"alloc\") || idents.contains(n))\n", "            .filter(|_| false)\n", 1)])],
    "M-gate": [(LINTRS, [("    match run_gate(root) {\n", "    match run(root) {\n", 1)])],
    "M-gate-ci": [(CI, [("match lint::run_gate_with(root, cargo, &env.gate_env) {", "match lint::run(root) {", 1)])],
    "M-all-features": [(LINT, [("        .args([\"metadata\", \"--format-version\", \"1\", \"--locked\", \"--all-features\"])\n", "        .args([\"metadata\", \"--format-version\", \"1\", \"--locked\"])\n", 1)])],
    "M-syntax": [(LINT, [("            out.extend(syntax(&file, text));\n", "            let _ = (&file, text);\n", 1)])],
    "M-config": [(LINT, [("    configs(repo, &mut out);\n", "", 1)])],
    "M-flags": [(LINT, [("    out.extend(rustflags(&vars));\n", "    let _ = vars;\n", 1)])],
    "M-flags-fn": [(LINT, [("        .filter(|(name, value)| is_rustflags(name) && value.contains(\"--extern\"))\n", "        .filter(|(name, value)| is_rustflags(name) && value.contains(\"--extern \"))\n", 1)])],
    "MOUNT2-A": [(WALK, [("\n#[cfg(test)]\n#[path = \"late_tests.rs\"]", "\n#[allow(dead_code, unused_imports)]\n#[path = \"metered.rs\"]\nmod zz_copy;\n\n#[cfg(test)]\n#[path = \"late_tests.rs\"]", 1)])],
    # ---- the 21 of FR2, re-anchored where FR3 moved their text ----
    "WA-use-as": [(INC, [
        (USE_MR, USE_MR + "use crate::kiln::pp::PpRecord as ZzRec;\n", 1),
        (BUILD_SIG, "pub(crate) fn build(\n    record: &ZzRec,\n", 1),
        (BUILD_FIRST, rescan("record") + "    let record: MeteredRecord<'_> = todo!();\n" + BUILD_FIRST, 1)])],
    "WA-generic": [(INC, [
        (BUILD_SIG, "pub(crate) fn build<R: std::borrow::Borrow<crate::kiln::pp::PpRecord>>(\n    record: &R,\n", 1),
        (BUILD_FIRST, "    let zz_raw: &crate::kiln::pp::PpRecord = std::borrow::Borrow::borrow(record);\n"
         + rescan("zz_raw") + "    let record: MeteredRecord<'_> = todo!();\n" + BUILD_FIRST, 1)])],
    "WA-forward-method": [(KB, [(FORWARD, "        Self::from_record_counted(record.zz_rescanned(), sm, interner, main_file).0\n", 1),
                                ("use crate::inclusions::Inclusions;\n", "use crate::inclusions::{Inclusions, ZzRescan};\n", 1)]),
        (INC, [(USE_MR, USE_MR + "\npub(crate) trait ZzRescan {\n    fn zz_rescanned(&self) -> &Self;\n}\n\n"
                 "impl ZzRescan for crate::kiln::pp::PpRecord {\n    fn zz_rescanned(&self) -> &Self {\n"
                 + rescan("self", "        ") + "        self\n    }\n}\n", 1)])],
    "N10-param": [(INC, [(BUILD_SIG, BUILD_SIG + "    raw: &crate::kiln::pp::PpRecord,\n", 1),
        (BUILD_FIRST, rescan("raw") + BUILD_FIRST, 1)])],
    "N10-view": [(INC, [(STREAM, STREAM + rescan("record"), 1)])],
    "R1": [(KA, [("use ::std::slice::Iter;\n", "use ::std::slice::Iter;\nuse ::std::ops::Deref as Dr;\n\nimpl<T> Dr for WorkStack<T> {\n    type Target = [T];\n    fn deref(&self) -> &[T] {\n        &self.buf\n    }\n}\n", 1)])],
    "R2": [(KA, [("    /// Ends the metering.\n    #[inline]\n    pub(crate) fn finish",
                  "    #[allow(dead_code, reason = \"mutant\")]\n    pub(crate) fn contains(&self, x: &T) -> bool\n    where\n        T: PartialEq,\n    {\n        self.items.contains(x)\n    }\n\n    /// Ends the metering.\n    #[inline]\n    pub(crate) fn finish", 1)])],
    "K-witer": [(KA, [("        let item = self.inner.next()?;\n        self.meter.count();\n        Some(item)\n",
                       "        let item = self.inner.next()?;\n        let _ = &self.meter;\n        Some(item)\n", 1)])],
    "K-miter": [(KB, [("    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        self.steps.set(self.steps.get().saturating_add(1));\n        Some(item)\n",
                       "    fn next(&mut self) -> Option<&'a T> {\n        let item = self.inner.next()?;\n        let _ = self.steps;\n        Some(item)\n", 1)])],
    "K-get": [(KB, [("    pub(crate) fn get(&self, index: usize) -> Option<&'a T> {\n        self.steps.set(self.steps.get().saturating_add(1));\n",
                     "    pub(crate) fn get(&self, index: usize) -> Option<&'a T> {\n", 1)])],
    "K-scalar": [(KB, [("    pub(crate) fn def(&self, d: DefIx) -> &'a Definition {\n        self.bump(1);\n",
                        "    pub(crate) fn def(&self, d: DefIx) -> &'a Definition {\n", 1)])],
    "M-pin": [(LINT, [("        out.extend(pin);\n", "        let _ = pin;\n", 1)])],
    "M-pin-fn": [(LINT, [("    (got != want).then(|| {\n", "    (got != want && false).then(|| {\n", 1)])],
    "M-mount": [(LINT, [("        mounted(repo, k, &lib, &mut out);\n", "", 1)])],
    "M-extern": [(LINT, [("            if w[0].text == \"extern\" && w[1].text == \"crate\" {", "            if false && w[0].text == \"extern\" && w[1].text == \"crate\" {", 1)])],
    "M-marks": [(HARN, [("    if want.is_empty() || &got != want {", "    if got.is_empty() {", 1)])],
    "Z6": [(DRV, [(CB_OPEN, "                    |unit| {\n                        let zz_t0 = front_end_ticks(worker);\n                        let out = (|| {\n", 2),
                  (CB_END, "                        burn_cpu(burn.cb);\n                        (out, front_end_ticks(worker).zip(zz_t0).map(|(b, a)| b.saturating_sub(a)))\n", 2)])],
    "Z6-start": [(DRV, [(CB_OPEN, "                    |unit| {\n                        let zz_fe = front_end_ticks(worker);\n                        let out = (|| {\n", 2),
                        (CB_END, "                        burn_cpu(burn.cb);\n                        (out, zz_fe)\n", 2)])],
    "C": [("crates/slip_exec/tests/pool.rs", [("            && worker_image(pid) == image\n", "", 1)])],
    "E": [("crates/slip_exec/tests/pool.rs", [("            && !environ.is_empty();\n", ";\n", 1)])],
    "Z7": [(DRV, [(TOTAL, "coord_dt.zip(worker_cpu_ticks).map(|(_a, b)| b)", 3)])],
    "Z8": [(DRV, [(WORKER, "(dt.zip(fe).map(|(_a, b)| b), res)", 2)])],
}

def mutate(name, write):
    files = {}
    for path, edits in MUTANTS[name]:
        s = files.get(path) or open(path).read()
        for old, new, count in edits:
            got = s.count(old)
            if got != count:
                sys.exit(f"{name}: {path}: anchor found {got} times, want {count}: {old!r}")
            s = s.replace(old, new)
        files[path] = s
    if write:
        for path, s in files.items():
            open(path, "w").write(s)
    return files

if __name__ == "__main__":
    if sys.argv[1] == "--hash":
        h = lambda b: hashlib.sha256(b).hexdigest()
        for name in sys.argv[2:]:
            for path, s in mutate(name, False).items():
                print(f"{name} | {path} | {h(open(path,'rb').read())} | {h(s.encode())}")
    elif sys.argv[1] == "--files":
        print(" ".join(dict.fromkeys(p for p, _ in MUTANTS[sys.argv[2]])))
    else:
        print(" ".join(mutate(sys.argv[1], True)))
