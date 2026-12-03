"""Re-check c of WP-235 FR2: the implementer's mutants (copied from .build/impl-235/fr2/mutants_fr2.py) plus re-check c's own (R*, E*). WP-235 FR2 mutants. Usage: python3 -I mutants_fr2.py KEY (from the worktree root).
Each entry is a list of (file, old, new) edits; old must occur once. Re-check b's Y1-Y5,
re-targeted at FR2's layout (same shapes), plus the implementer's variants (Z*)."""
import sys
M = {
 # FR1's MF-1 shape: the front-end thread is not counted (only worker + coordinator).
 "MF1-orig": [("crates/slip_refactor/tests/common/migrate_driver.rs",
        "    if std::thread::current().id() == worker { Some(0) } else { thread_cpu_ticks() }",
        "    let _ = worker;\n    Some(0)")],
 # Y1: a slice accessor on WorkStack, and X2's rescan through it.
 "Y1": [("crates/slip_digest/src/walk.rs",
        "        #[inline]\n        pub(crate) fn take_visits(&self) -> u64 {\n            self.visits.replace(0)\n        }\n\n        #[inline]\n        pub(crate) fn into_vec",
        "        #[inline]\n        pub(crate) fn as_slice(&self) -> &[T] {\n            &self.buf\n        }\n\n        #[inline]\n        pub(crate) fn take_visits(&self) -> u64 {\n            self.visits.replace(0)\n        }\n\n        #[inline]\n        pub(crate) fn into_vec"),
       ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box(stack.as_slice().iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);")],
 # Y2: the canceller races the next run: detached, and cancels when the run ends early.
 "Y2": [("crates/slip_kiln/tests/session.rs",
        "        t.spawn(move || {\n            // Wait until the entry signals us",
        "        let _ = t;\n        std::thread::spawn(move || {\n            // Wait until the entry signals us"),
       ("crates/slip_kiln/tests/session.rs",
        "                Err(mpsc::RecvTimeoutError::Disconnected) => Handshake::Disconnected,",
        "                Err(mpsc::RecvTimeoutError::Disconnected) => {\n                    other.cancel();\n                    Handshake::Disconnected\n                }")],
 # Y3: chain() back to the bulk count of what it returns.
 "Y3": [("crates/slip_digest/src/units.rs",
        "            iterated = true;\n            self.count_work(1);\n            self.bump_chain_steps(1);\n",
        "            iterated = true;\n"),
       ("crates/slip_digest/src/units.rs",
        "        let visits = out.take_visits();\n        self.count_work(visits);\n        self.bump_chain_steps(visits);\n",
        "        let visits = out.take_visits();\n        self.count_work(visits);\n        self.bump_chain_steps(visits);\n        self.count_work(out.len() as u64);\n        self.bump_chain_steps(out.len() as u64);\n")],
 # Y4: the clear() visits bug, both halves.
 "Y4": [("crates/slip_digest/src/walk.rs",
        "            self.buf.clear();\n            self.visits.set(0);",
        "            self.buf.clear();"),
       ("crates/slip_digest/src/local.rs",
        "        w.unit.local.scopes.pop();\n        w.bump_local_steps(w.unit.local.scopes.take_visits());",
        "        w.unit.local.scopes.pop();")],
 # Y5: X1's shape through `record.inner`, bypassing MeteredRecord.
 "Y5": [("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box(record.inner.undefs().iter().filter(|u| u.name == r.name).count());\n")],
 # Z1: Y5 with the field opened to the file (`pub(super)`): compiles; the lint must refuse it.
 "Z1": [("crates/slip_kiln/src/inclusions.rs",
        "    pub(super) struct MeteredRecord<'a> {\n        inner: &'a PpRecord,",
        "    pub(super) struct MeteredRecord<'a> {\n        pub(super) inner: &'a PpRecord,"),
       ("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box(record.inner.undefs().iter().filter(|u| u.name == r.name).count());\n")],
 # Z2: the chain list's metering dropped (its visits never reach the counters).
 "Z2": [("crates/slip_digest/src/units.rs",
        "        let visits = out.take_visits();\n        self.count_work(visits);\n        self.bump_chain_steps(visits);\n",
        "        let _ = out.take_visits();\n")],
 # Z3: WorkIter stops counting (the metering of every WorkStack removed).
 "Z3": [("crates/slip_digest/src/walk.rs",
        "            let item = self.inner.next()?;\n            self.visits.set(self.visits.get().saturating_add(1));\n            Some(item)",
        "            let item = self.inner.next()?;\n            Some(item)")],
 # Z4: N-5's loop without its per-statement count.
 "Z4": [("crates/slip_digest/src/stmt.rs",
        "        w.bump_stmt_steps(1);\n        next = node(w, s, cur);",
        "        next = node(w, s, cur);")],
 # Z5: a Deref for WorkStack (Y1's kin through a trait): the lint must refuse it.
 "Z5": [("crates/slip_digest/src/walk.rs",
        "    impl<'a, T> IntoIterator for &'a WorkStack<T> {",
        "    impl<T> std::ops::Deref for WorkStack<T> {\n        type Target = [T];\n        fn deref(&self) -> &[T] {\n            &self.buf\n        }\n    }\n\n    impl<'a, T> IntoIterator for &'a WorkStack<T> {")],
 # Z6: MF-1 read as a delta from the callback's start: misses the parse before it (both rounds).
 "Z6": [("crates/slip_refactor/tests/common/migrate_driver.rs",
        "|unit| {\n                    let out = (|| {",
        "|unit| {\n                    let cb0 = thread_cpu_ticks().unwrap_or(0);\n                    let out = (|| {", 2),
       ("crates/slip_refactor/tests/common/migrate_driver.rs",
        "                    (out, front_end_ticks(worker))\n",
        "                    (out, front_end_ticks(worker).map(|t| t.saturating_sub(cb0)))\n", 2)],
 # ---- re-check c (mine) ----
 # R1 (lint): a Deref for WorkStack through a `use` alias of the trait, and X2's rescan through it.
 "R1": [("crates/slip_digest/src/walk.rs",
        "    impl<'a, T> IntoIterator for &'a WorkStack<T> {",
        "    use std::ops::Deref as Dr;\n    impl<T> Dr for WorkStack<T> {\n        type Target = [T];\n        fn deref(&self) -> &[T] {\n            &self.buf\n        }\n    }\n\n    impl<'a, T> IntoIterator for &'a WorkStack<T> {"),
       ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box({ let sl: &[Item] = &stack; sl.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)) });\n                write_node(w, s, e, keep, false, &mut items);")],
 # R2 (ChainList): a `contains` on ChainList (no banned name) and a production rescan of `out` per redeclaration.
 "R2": [("crates/slip_digest/src/units.rs",
        "        #[inline]\n        pub(crate) fn take_visits(&self) -> u64 {\n            self.visits.replace(0)\n        }\n\n        #[inline]\n        pub(crate) fn finish",
        "        #[inline]\n        pub(crate) fn contains(&self, d: DeclId) -> bool {\n            self.items.as_ref().contains(&d)\n        }\n\n        #[inline]\n        pub(crate) fn take_visits(&self) -> u64 {\n            self.visits.replace(0)\n        }\n\n        #[inline]\n        pub(crate) fn finish"),
       ("crates/slip_digest/src/units.rs",
        "            let d = if template {\n                match ast.described_template(d) {",
        "            std::hint::black_box(out.contains(d));\n            let d = if template {\n                match ast.described_template(d) {")],
 # E1b: Deref for WorkStack through a type alias.
 "E1b": [("crates/slip_digest/src/walk.rs",
        "    impl<'a, T> IntoIterator for &'a WorkStack<T> {",
        "    type Ws<T> = WorkStack<T>;\n    impl<T> std::ops::Deref for Ws<T> {\n        type Target = [T];\n        fn deref(&self) -> &[T] {\n            &self.buf\n        }\n    }\n\n    impl<'a, T> IntoIterator for &'a WorkStack<T> {"),
       ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box({ let sl: &[Item] = &stack; sl.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)) });\n                write_node(w, s, e, keep, false, &mut items);")],
 # E2: a method returning &Vec, and X2's rescan through it.
 "E2": [("crates/slip_digest/src/walk.rs",
        "        #[inline]\n        pub(crate) fn take_visits(&self) -> u64 {\n            self.visits.replace(0)\n        }\n\n        #[inline]\n        pub(crate) fn into_vec",
        "        #[inline]\n        pub(crate) fn raw(&self) -> &Vec<T> {\n            &self.buf\n        }\n\n        #[inline]\n        pub(crate) fn take_visits(&self) -> u64 {\n            self.visits.replace(0)\n        }\n\n        #[inline]\n        pub(crate) fn into_vec"),
       ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box(stack.raw().iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);")],
 # E3: `impl IntoIterator for &WorkStack` yielding the inner slice::Iter, and X2's rescan through `&stack`.
 "E3": [("crates/slip_digest/src/walk.rs",
        "        type IntoIter = WorkIter<'a, T>;\n\n        #[inline]\n        fn into_iter(self) -> Self::IntoIter {\n            self.iter()\n        }",
        "        type IntoIter = std::slice::Iter<'a, T>;\n\n        #[inline]\n        fn into_iter(self) -> Self::IntoIter {\n            self.buf.iter()\n        }"),
       ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box((&stack).into_iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);")],
 # E4: WorkStack::iter returns the inner slice::Iter (every iter() unmetered).
 "E4": [("crates/slip_digest/src/walk.rs",
        "        pub(crate) fn iter(&self) -> WorkIter<'_, T> {\n            WorkIter { inner: self.buf.iter(), visits: &self.visits }\n        }",
        "        pub(crate) fn iter(&self) -> std::slice::Iter<'_, T> {\n            self.buf.iter()\n        }"),
       ("crates/slip_digest/src/walk.rs",
        "        type IntoIter = WorkIter<'a, T>;\n\n        #[inline]\n        fn into_iter(self) -> Self::IntoIter {\n            self.iter()\n        }",
        "        type IntoIter = std::slice::Iter<'a, T>;\n\n        #[inline]\n        fn into_iter(self) -> Self::IntoIter {\n            self.iter()\n        }")],
 # E5a: a macro defined inside `mod metered` reading the private field, used outside (X1's scan).
 "E5a": [("crates/slip_kiln/src/inclusions.rs",
        "    /// Metered view over `&PpRecord` used throughout",
        "    macro_rules! raw_record { ($r:expr) => { $r.inner } }\n    pub(super) use raw_record;\n\n    /// Metered view over `&PpRecord` used throughout"),
       ("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box(metered::raw_record!(record).undefs().iter().filter(|u| u.name == r.name).count());\n")],
 # E5b: Z1's pub(super) field, read outside through a field-name macro.
 "E5b": [("crates/slip_kiln/src/inclusions.rs",
        "    pub(super) struct MeteredRecord<'a> {\n        inner: &'a PpRecord,",
        "    pub(super) struct MeteredRecord<'a> {\n        pub(super) inner: &'a PpRecord,"),
       ("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            macro_rules! fld { ($r:expr, $f:ident) => { $r.$f } }\n            std::hint::black_box(fld!(record, inner).undefs().iter().filter(|u| u.name == r.name).count());\n")],
 # E5c: Z1's pub(super) field, read outside by destructuring (no `.`).
 "E5c": [("crates/slip_kiln/src/inclusions.rs",
        "    pub(super) struct MeteredRecord<'a> {\n        inner: &'a PpRecord,",
        "    pub(super) struct MeteredRecord<'a> {\n        pub(super) inner: &'a PpRecord,"),
       ("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            let MeteredRecord { inner: raw, .. } = *record;\n            std::hint::black_box(raw.undefs().iter().filter(|u| u.name == r.name).count());\n")],
 # E6: Deref for MeteredSlice (not one of the lint's lists), and X1's scan through it.
 "E6": [("crates/slip_kiln/src/inclusions.rs",
        "    impl<T> Index<usize> for MeteredSlice<'_, T> {",
        "    impl<T> std::ops::Deref for MeteredSlice<'_, T> {\n        type Target = [T];\n        fn deref(&self) -> &[T] {\n            self.slice\n        }\n    }\n\n    impl<T> Index<usize> for MeteredSlice<'_, T> {"),
       ("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box({ let u: &[crate::kiln::pp::Undef] = &record.undefs(); u.iter().filter(|u| u.name == r.name).count() });\n")],
 # E7: the field opened to the crate (`pub(crate) buf`) and read in another file (expr.rs), X2's rescan.
 "E7": [("crates/slip_digest/src/walk.rs",
        "    pub(crate) struct WorkStack<T> {\n        buf: Vec<T>,",
        "    pub(crate) struct WorkStack<T> {\n        pub(crate) buf: Vec<T>,"),
       ("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box(stack.buf.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);")],
 # re-check b's X1 and X2 (verbatim round-1 shapes), on FR2's layout.
 "X1": [("crates/slip_kiln/src/inclusions.rs",
        "            let Some(&name) = names.get(&r.name) else { continue };\n",
        "            let Some(&name) = names.get(&r.name) else { continue };\n            std::hint::black_box(record.undefs().iter().filter(|u| u.name == r.name).count());\n")],
 "X2": [("crates/slip_digest/src/expr.rs",
        "            Item::Node(e, keep) => {\n                write_node(w, s, e, keep, false, &mut items);",
        "            Item::Node(e, keep) => {\n                std::hint::black_box(stack.iter().any(|i| matches!(i, Item::Node(x, _) if *x == e)));\n                write_node(w, s, e, keep, false, &mut items);")],
}
k = sys.argv[1]
for e in M[k]:
    f, old, new = e[:3]
    n = e[3] if len(e) > 3 else 1
    s = open(f).read()
    assert s.count(old) == n, (k, f, s.count(old))
    s = s.replace(old, new)
    open(f, "w").write(s)
    print(f)
