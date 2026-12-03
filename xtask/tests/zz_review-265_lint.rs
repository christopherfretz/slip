//! Review of WP-265 (probe, not for merge): shapes that bypass a metered
//! list, are NOT among re-check c's nine fixtures or neon's 23 variants, and
//! that the allowlist `metered` lint accepts on head `06555b991`. Each one
//! is asserted ACCEPTED (zero `metered:` lines) so the probe documents the
//! gap; the permanent test is each inverted (one violation). Whether each
//! shape compiles is checked separately (`zz_review-265_compile.sh`, plain
//! `rustc` on the same module shapes) and the end-to-end raw-record shape
//! (N10) on the real `inclusions.rs` (`zz_review-265_mutants.sh`).

mod common;

use common::Fixture;

fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

fn metered_lines(name: &str, files: &[(&str, &str)]) -> Vec<String> {
    let f = Fixture::new(name);
    for &(p, t) in files {
        f.write(p, t);
    }
    lint(&f).into_iter().filter(|l| l.contains("metered:")).collect()
}

fn accepted(name: &str, files: &[(&str, &str)]) {
    let got = metered_lines(name, files);
    assert!(got.is_empty(), "{name}: the lint now refuses it: {got:?}");
    eprintln!("EVADES {name}");
}

fn refused(name: &str, files: &[(&str, &str)]) -> Vec<String> {
    let got = metered_lines(name, files);
    assert!(!got.is_empty(), "{name}: expected the lint to refuse it");
    eprintln!("REFUSED {name}: {got:?}");
    got
}

const WALK: &str = "crates/slip_digest/src/walk.rs";
const INC: &str = "crates/slip_kiln/src/inclusions.rs";

#[test]
fn zz_review_265_metered_evasions_accepted() {
    // N1: `vec!` is the one macro allowed in a metered fn body, by NAME. A
    // `macro_rules! vec` above the module (textual scope reaches the inline
    // module) destructures the guarded field; no `.buf` token outside the
    // module, no field token in the method.
    accepted(
        "n1-vec-shadow-same-file",
        &[(
            WALK,
            "macro_rules! vec {\n    (@raw $s:expr) => {{ let WorkStack { buf: ref b, .. } = *$s; b }};\n\
             ($($t:tt)*) => { ::std::vec![$($t)*] };\n}\n\
             mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn raw(&self) -> &Vec<T> { vec!(@raw self) } }\n}\n",
        )],
    );
    // N1b: the same shadow in lib.rs (never scanned); walk.rs holds only the
    // call.
    accepted(
        "n1b-vec-shadow-lib",
        &[
            (
                "crates/slip_digest/src/lib.rs",
                "macro_rules! vec {\n    (@raw $s:expr) => { &$s.buf };\n\
                 ($($t:tt)*) => { ::std::vec![$($t)*] };\n}\nmod walk;\n",
            ),
            (
                WALK,
                "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
                 impl<T> WorkStack<T> { pub(crate) fn raw(&self) -> &Vec<T> { vec!(@raw self) } }\n}\n",
            ),
        ],
    );
    // N2: an allowlisted method name re-used with a raw signature (only
    // `iter`/`metered_iter`/`IntoIter` signatures are pinned).
    accepted(
        "n2-allowlisted-name-raw-return",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn capacity(&self) -> &Vec<T> { &self.buf } }\n}\n",
        )],
    );
    // N3: the real `is_empty` is `#[cfg(test)]`, so outside tests its name
    // is free: a `cfg(not(test))` twin with a raw return.
    accepted(
        "n3-cfg-split-allowlisted-name",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> {\n\
             #[cfg(test)] pub(crate) fn is_empty(&self) -> bool { self.buf.is_empty() }\n\
             #[cfg(not(test))] pub(crate) fn is_empty(&self) -> &[T] { &self.buf }\n}\n}\n",
        )],
    );
    // N4: `Index<usize>` is allowlisted but its `Output` is not pinned: one
    // bump, then the whole slice unmetered.
    accepted(
        "n4-index-output-slice",
        &[(
            INC,
            "mod metered {\n    pub(super) struct MeteredSlice<'a, T> { slice: &'a [T], steps: &'a Cell<u64> }\n\
             impl<T> Index<usize> for MeteredSlice<'_, T> {\n\
             type Output = [T];\n\
             fn index(&self, _i: usize) -> &[T] { self.steps.set(self.steps.get() + 1); self.slice }\n}\n}\n",
        )],
    );
    // N5: a closure capturing the guarded field, returned out of an
    // allowlisted method.
    accepted(
        "n5-closure-capture",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn extend<'s>(&'s self) -> impl Fn(usize) -> Option<&'s T> + 's \
             { move |i| self.buf.get(i) } }\n}\n",
        )],
    );
    // N6: `std::mem::take` of the guarded field through `&mut self`, in the
    // allowlisted `clear`: the raw list leaves mid-walk.
    accepted(
        "n6-mem-take",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T>, visits: std::cell::Cell<u64> }\n\
             impl<T> WorkStack<T> { pub(crate) fn clear(&mut self) -> Vec<T> \
             { self.visits.set(0); std::mem::take(&mut self.buf) } }\n}\n",
        )],
    );
    // N7: allowlisted derives that read every element unmetered:
    // `PartialEq` (`a == b`) and `Debug` (`format!("{a:?}")`).
    accepted(
        "n7-derive-partialeq-debug",
        &[(
            INC,
            "mod metered {\n    #[derive(Clone, Copy, PartialEq, Debug)]\n\
             pub(super) struct MeteredSlice<'a, T> { slice: &'a [T], steps: &'a Cell<u64> }\n}\n",
        )],
    );
    // N8: a renamed (or new) field is unguarded: `fields` is a hand list,
    // not the struct's fields. `items` is not a `walk.rs` guarded field.
    accepted(
        "n8-renamed-field-unguarded",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { items: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn raw(&self) -> &Vec<T> { &self.items } }\n}\n",
        )],
    );
    // N9: a renamed type disarms the whole file (a file naming none of its
    // `types` is skipped), `Deref` included.
    accepted(
        "n9-renamed-type-skips-file",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct Stack<T> { buf: Vec<T> }\n\
             impl<T> std::ops::Deref for Stack<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n}\n",
        )],
    );
    // N10: the raw `&PpRecord` beside the metered view, outside the module:
    // Y5's undef rescan with no `.inner` (end-to-end mutant on the real file
    // in `zz_review-265_mutants.sh`).
    accepted(
        "n10-raw-record-beside-view",
        &[(
            INC,
            "mod metered {\n    pub(super) struct MeteredRecord<'a> { inner: &'a PpRecord, steps: &'a Cell<u64> }\n}\n\
             use metered::MeteredRecord;\n\
             fn compact_reads(record: &MeteredRecord<'_>, raw: &PpRecord) -> usize {\n\
             let mut n = 0; for r in record.incs() { n += raw.undefs().iter().filter(|u| u.name == r.name).count(); } n\n}\n",
        )],
    );
    // N12: `r#field` outside the module is not seen by the `.field` rule
    // (compile-blocked today only by field privacy).
    accepted(
        "n12-raw-ident-outside",
        &[(
            INC,
            "mod metered {\n    pub(super) struct MeteredRecord<'a> { inner: &'a PpRecord }\n}\n\
             fn compact(record: &MeteredRecord<'_>) { record.r#inner.undefs(); }\n",
        )],
    );
}

#[test]
fn zz_review_265_metered_controls_refused() {
    // C1: `cfg(test)` impl with an unlisted method naming a field.
    refused(
        "c1-cfg-test-impl",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             #[cfg(test)] impl<T> WorkStack<T> { pub(crate) fn raw(&self) -> &Vec<T> { &self.buf } }\n}\n",
        )],
    );
    // C2: `include!` at item level in the module.
    refused(
        "c2-include-item",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n    include!(\"evil.rs\");\n}\n",
        )],
    );
    // C3: `#[derive(Hash)]` / serde.
    refused(
        "c3-derive-serde",
        &[(
            WALK,
            "mod metered {\n    #[derive(serde::Serialize)]\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n",
        )],
    );
    // C4: `AsRef` outside the module (privacy blocks the field anyway).
    refused(
        "c4-asref-outside",
        &[(
            WALK,
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n}\n\
             impl<T> AsRef<[T]> for metered::WorkStack<T> { fn as_ref(&self) -> &[T] { &[] } }\n",
        )],
    );
    // Q5 narrowness: an ordinary `debug_assert!` in an allowlisted method,
    // a `use` inside a body, a manual `Debug`, `size_hint` on the iterator.
    for (name, text) in [
        (
            "q5-debug-assert",
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) fn pop(&mut self) -> Option<T> \
             { debug_assert!(self.buf.len() < usize::MAX); self.buf.pop() } }\n}\n",
        ),
        (
            "q5-size-hint",
            "mod metered {\n    pub(crate) struct WorkIter<'a, T> { inner: std::slice::Iter<'a, T> }\n\
             impl<'a, T> Iterator for WorkIter<'a, T> { type Item = &'a T; \
             fn next(&mut self) -> Option<&'a T> { self.inner.next() } \
             fn size_hint(&self) -> (usize, Option<usize>) { self.inner.size_hint() } }\n}\n",
        ),
        (
            "q5-const-fn",
            "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
             impl<T> WorkStack<T> { pub(crate) const fn empty() -> Self { Self { buf: Vec::new() } } }\n}\n",
        ),
    ] {
        refused(name, &[(WALK, text)]);
    }
}

// The newly public callback-catching `parse_observer_hooked` is not in the
// `swallowed-result` list: `let _ =` of it passes, `parse_observer_with`'s
// twin is refused.
#[test]
fn zz_review_265_swallowed_hooked() {
    let f = Fixture::new("zz265-swallowed-hooked");
    f.write(
        "crates/slip_digest/src/bad.rs",
        "fn a() {\n    let _ = parse_observer_hooked(&o, p, 0, opts, |_| {}, |_| {});\n}\n\
         fn b() {\n    let _ = parse_observer_with(&o, p, 0, opts, |_| {});\n}\n",
    );
    let got: Vec<String> =
        lint(&f).into_iter().filter(|l| l.contains("swallowed-result:")).collect();
    eprintln!("SWALLOWED {got:?}");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("bad.rs:5:"), "only the `parse_observer_with` line: {got:?}");
}
