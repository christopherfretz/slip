//! Re-check c of WP-235 FR2 (probe, not for merge): shapes that bypass a
//! metered list and that the `metered` lint accepts today. Each fixture
//! compiles in the real file (see `xtask/zz_review-235c_mutants.py`, R1, E1b,
//! E2, E3, E5b, E5c, E6, R2). The permanent test is this one inverted: each
//! fixture gives one violation.

mod common;

use common::Fixture;

fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

fn accepted(name: &str, path: &str, text: &str) {
    let f = Fixture::new(name);
    f.write(path, text);
    let got: Vec<String> = lint(&f).into_iter().filter(|l| l.contains("metered")).collect();
    assert!(got.is_empty(), "{name}: the lint now refuses it: {got:?}");
    eprintln!("EVADES {name}");
}

#[test]
fn zz_review_235c_metered_evasions() {
    let walk = "crates/slip_digest/src/walk.rs";
    let inc = "crates/slip_kiln/src/inclusions.rs";
    let units = "crates/slip_digest/src/units.rs";
    // R1: the trait under a `use` alias.
    accepted(
        "r1-use-alias",
        walk,
        "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
         use std::ops::Deref as Dr;\n\
         impl<T> Dr for WorkStack<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n}\n",
    );
    // E1b: the list under a type alias.
    accepted(
        "e1b-type-alias",
        walk,
        "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
         type Ws<T> = WorkStack<T>;\n\
         impl<T> std::ops::Deref for Ws<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n}\n",
    );
    // E2: a method returning `&Vec`.
    accepted(
        "e2-ref-vec",
        walk,
        "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
         impl<T> WorkStack<T> { pub(crate) fn raw(&self) -> &Vec<T> { &self.buf } }\n}\n",
    );
    // E3: `IntoIterator for &WorkStack` yielding the slice iterator.
    accepted(
        "e3-into-iter",
        walk,
        "mod metered {\n    pub(crate) struct WorkStack<T> { buf: Vec<T> }\n\
         impl<'a, T> IntoIterator for &'a WorkStack<T> { type Item = &'a T; \
         type IntoIter = std::slice::Iter<'a, T>; fn into_iter(self) -> Self::IntoIter { self.buf.iter() } }\n}\n",
    );
    // E5b: Z1's `pub(super)` field read through a field-name macro.
    accepted(
        "e5b-macro",
        inc,
        "mod metered {\n    pub(super) struct MeteredRecord<'a> { pub(super) inner: &'a PpRecord }\n}\n\
         macro_rules! fld { ($r:expr, $f:ident) => { $r.$f } }\n\
         fn compact(record: &MeteredRecord<'_>) { fld!(record, inner).undefs(); }\n",
    );
    // E5c: Z1's `pub(super)` field read by destructuring.
    accepted(
        "e5c-destructure",
        inc,
        "mod metered {\n    pub(super) struct MeteredRecord<'a> { pub(super) inner: &'a PpRecord }\n}\n\
         fn compact(record: &MeteredRecord<'_>) { let MeteredRecord { inner: raw, .. } = *record; raw.undefs(); }\n",
    );
    // E6: Deref for MeteredSlice, which is not one of the file's lists.
    accepted(
        "e6-metered-slice",
        inc,
        "mod metered {\n    pub(super) struct MeteredRecord<'a> { inner: &'a PpRecord }\n\
         pub(super) struct MeteredSlice<'a, T> { slice: &'a [T] }\n\
         impl<T> std::ops::Deref for MeteredSlice<'_, T> { type Target = [T]; fn deref(&self) -> &[T] { self.slice } }\n}\n",
    );
    // E7: the field opened to the crate and read in another file of it.
    {
        let f = Fixture::new("e7-other-file");
        f.write(walk, "mod metered {\n    pub(crate) struct WorkStack<T> { pub(crate) buf: Vec<T> }\n}\n");
        f.write(
            "crates/slip_digest/src/expr.rs",
            "fn walk_items(stack: &WorkStack<Item>) { stack.buf.iter().any(|_| true); }\n",
        );
        let got: Vec<String> = lint(&f).into_iter().filter(|l| l.contains("metered")).collect();
        assert!(got.is_empty(), "e7: the lint now refuses it: {got:?}");
        eprintln!("EVADES e7-other-file");
    }
    // R2: an unmetered `contains` on ChainList (no banned name).
    accepted(
        "r2-chain-contains",
        units,
        "mod chain_list {\n    pub(crate) struct ChainList { items: SmallDecls }\n\
         impl ChainList { pub(crate) fn contains(&self, d: DeclId) -> bool { self.items.as_ref().contains(&d) } }\n}\n",
    );
}
