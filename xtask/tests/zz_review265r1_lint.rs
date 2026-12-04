//! Re-check 1 of WP-265 FR1 (probe, not for merge): new "meter that can be
//! bypassed" shapes against the `metered` lint. Each `evades` entry passes
//! the lint while the entry function reads the raw `PpRecord` uncounted; each
//! `refused` entry is a control.

mod common;

use common::Fixture;

fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

const INC_RS: &str = "crates/slip_kiln/src/inclusions.rs";
const WALK_RS: &str = "crates/slip_digest/src/walk.rs";

const CLEAN_INC: &str = "\
mod metered {
    #[derive(Clone, Copy)]
    pub(super) struct MeteredSlice<'a, T> { slice: &'a [T], steps: &'a Cell<u64> }
    impl<'a, T> MeteredSlice<'a, T> {
        fn bump(&self, n: u64) { self.steps.set(self.steps.get() + n); }
        pub(super) fn len(&self) -> usize { self.slice.len() }
        pub(super) fn is_empty(&self) -> bool { self.slice.is_empty() }
        pub(super) fn get(&self, index: usize) -> Option<&'a T> { self.bump(1); self.slice.get(index) }
        pub(super) fn iter(&self) -> MeteredIter<'a, T> { MeteredIter { inner: self.slice.iter(), steps: self.steps } }
    }
    impl<T> Index<usize> for MeteredSlice<'_, T> {
        type Output = T;
        fn index(&self, index: usize) -> &Self::Output { self.bump(1); &self.slice[index] }
    }
    pub(super) struct MeteredIter<'a, T> { inner: std::slice::Iter<'a, T>, steps: &'a Cell<u64> }
    impl<'a, T> Iterator for MeteredIter<'a, T> {
        type Item = &'a T;
        fn next(&mut self) -> Option<Self::Item> { self.inner.next() }
    }
    impl<'a, T> IntoIterator for MeteredSlice<'a, T> {
        type Item = &'a T;
        type IntoIter = MeteredIter<'a, T>;
        fn into_iter(self) -> Self::IntoIter { self.iter() }
    }
    impl<'a, T> IntoIterator for &MeteredSlice<'a, T> {
        type Item = &'a T;
        type IntoIter = MeteredIter<'a, T>;
        fn into_iter(self) -> Self::IntoIter { self.iter() }
    }
    #[derive(Clone, Copy)]
    pub(super) struct MeteredRecord<'a> { inner: &'a PpRecord, steps: &'a Cell<u64> }
    impl<'a> MeteredRecord<'a> {
        pub(super) fn new(inner: &'a PpRecord, steps: &'a Cell<u64>) -> Self { Self { inner, steps } }
        pub(super) fn bump(&self, n: u64) { self.steps.set(self.steps.get() + n); }
        fn slice<T>(&self, slice: &'a [T]) -> MeteredSlice<'a, T> { MeteredSlice { slice, steps: self.steps } }
        pub(super) fn gaps(&self) -> RecordFlags { self.bump(1); self.inner.gaps() }
        pub(super) fn scope(&self) -> PpRecordScope { self.bump(1); self.inner.scope() }
        pub(super) fn incs(&self) -> MeteredSlice<'a, Inclusion> { self.slice(self.inner.incs()) }
        pub(super) fn conds(&self) -> MeteredSlice<'a, Conditional> { self.slice(self.inner.conds()) }
        pub(super) fn defs(&self) -> MeteredSlice<'a, Definition> { self.slice(self.inner.defs()) }
        pub(super) fn undefs(&self) -> MeteredSlice<'a, Undef> { self.slice(self.inner.undefs()) }
        pub(super) fn stack_events(&self) -> MeteredSlice<'a, StackEvent> { self.slice(self.inner.stack_events()) }
        pub(super) fn onces(&self) -> MeteredSlice<'a, Loc> { self.slice(self.inner.onces()) }
        pub(super) fn images(&self) -> MeteredSlice<'a, ImageUnit> { self.slice(self.inner.images()) }
        pub(super) fn skipped_inclusions(&self) -> MeteredSlice<'a, SkippedInclusion> { self.slice(self.inner.skipped_inclusions()) }
        pub(super) fn reads(&self, owner: impl Into<ReadOwner>) -> MeteredSlice<'a, Read> { self.slice(self.inner.reads(owner)) }
        pub(super) fn def(&self, d: DefIx) -> &'a Definition { self.bump(1); self.inner.def(d) }
        pub(super) fn cond(&self, c: CondIx) -> &'a Conditional { self.bump(1); self.inner.cond(c) }
        pub(super) fn inclusion_of(&self, sm: &SourceManager, loc: Loc) -> IncContext { self.bump(1); self.inner.inclusion_of(sm, loc) }
        pub(super) fn enclosing(&self, c: CondIx) -> Option<CondIx> { self.bump(1); self.inner.enclosing(c) }
    }
}
";

const CLEAN_WALK: &str = "\
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T>, visits: std::cell::Cell<u64> }
    impl<T> std::fmt::Debug for WorkStack<T> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
    }
    impl<T> Default for WorkStack<T> { fn default() -> Self { Self::empty() } }
    impl<T> WorkStack<T> {
        pub(crate) fn empty() -> Self { Self { buf: Vec::new(), visits: std::cell::Cell::new(0) } }
        pub(crate) fn with_capacity(cap: usize) -> Self { Self { buf: Vec::with_capacity(cap), visits: std::cell::Cell::new(0) } }
        pub(crate) fn new(first: T) -> Self { Self { buf: Vec::from([first]), visits: std::cell::Cell::new(0) } }
        pub(crate) fn push(&mut self, item: T) { self.buf.push(item); }
        pub(crate) fn pop(&mut self) -> Option<T> { self.buf.pop() }
        pub(crate) fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) { self.buf.extend(iter); }
        pub(crate) fn clear(&mut self) { self.buf.clear(); self.visits.set(0); }
        pub(crate) fn len(&self) -> usize { self.buf.len() }
        #[cfg(test)]
        pub(crate) fn is_empty(&self) -> bool { self.buf.is_empty() }
        pub(crate) fn capacity(&self) -> usize { self.buf.capacity() }
        pub(crate) fn iter(&self) -> WorkIter<'_, T> { WorkIter { inner: self.buf.iter(), visits: &self.visits } }
        pub(crate) fn take_visits(&self) -> u64 { self.visits.replace(0) }
        pub(crate) fn into_vec(self) -> Vec<T> { self.buf }
    }
    pub(crate) struct WorkIter<'a, T> { inner: std::slice::Iter<'a, T>, visits: &'a std::cell::Cell<u64> }
    impl<'a, T> Iterator for WorkIter<'a, T> {
        type Item = &'a T;
        fn next(&mut self) -> Option<Self::Item> { self.inner.next() }
    }
    impl<'a, T> IntoIterator for &'a WorkStack<T> {
        type Item = &'a T;
        type IntoIter = WorkIter<'a, T>;
        fn into_iter(self) -> Self::IntoIter { self.iter() }
    }
    pub(crate) fn metered_iter<'a, T>(slice: &'a [T], visits: &'a std::cell::Cell<u64>) -> WorkIter<'a, T> {
        WorkIter { inner: slice.iter(), visits }
    }
}
";

fn metered_only(name: &str, files: &[(&str, String)]) -> Vec<String> {
    let f = Fixture::new(name);
    for (p, t) in files {
        f.write(p, t);
    }
    lint(&f).into_iter().filter(|l| l.contains("metered:")).collect()
}

fn assert_one_metered(name: &str, path: &str, text: String, expected_substr: &str) {
    let got = metered_only(name, &[(path, text)]);
    assert_eq!(
        got.len(),
        1,
        "{name}: expected 1 metered violation containing {expected_substr:?}, got {got:?}"
    );
    assert!(
        got[0].contains(expected_substr),
        "{name}: expected {expected_substr:?} in {:?}",
        got[0]
    );
}


const RESCAN: &str = "for u in R.undefs() { for v in R.undefs() { let _ = (u, v); } }";

fn entry(sig: &str, pre: &str) -> String {
    format!(
        "{CLEAN_INC}\nimpl Inclusions {{\n\
         pub fn from_record(record: &PpRecord) -> Inclusions {{ Self::from_record_counted(record).0 }}\n\
         pub fn from_record_counted{sig} -> (Inclusions, u64) {{\n\
         let steps = Cell::new(0u64);\n{pre}\n\
         let record = MeteredRecord::new(record, &steps);\n\
         (build(&record), steps.get())\n}}\n}}\n"
    )
}

#[test]
fn zz_review265r1_shapes() {
    let mut report = Vec::new();
    let mut run = |name: &str, path: &str, text: String| {
        let got = metered_only(name, &[(path, text)]);
        report.push(format!("{name}: {}", if got.is_empty() { "EVADES (0 violations)".to_string() } else { format!("refused {got:?}") }));
    };
    // Baseline: the real shape is clean.
    run("base", INC_RS, entry("(record: &PpRecord)", ""));
    // Controls.
    run("c-before-shadow", INC_RS, entry("(record: &PpRecord)", &RESCAN.replace('R', "record")));
    run("c-closure-before-shadow", INC_RS, entry("(record: &PpRecord)", "let f = || record.undefs().len();"));
    run("c-type-alias", INC_RS, format!("type ZzRec = PpRecord;\n{}", entry("(record: &ZzRec)", &RESCAN.replace('R', "record"))));
    run("c-in-new-arg", INC_RS, format!(
        "{CLEAN_INC}\nimpl Inclusions {{\npub fn from_record_counted(record: &PpRecord) -> (Inclusions, u64) {{\n\
         let steps = Cell::new(0u64);\n let record = MeteredRecord::new(record, {{ {} &steps }});\n (build(&record), steps.get())\n}}\n}}\n",
        RESCAN.replace('R', "record")));
    run("c-impl-trait-iter", WALK_RS, CLEAN_WALK.replace(
        "pub(crate) fn iter(&self) -> WorkIter<'_, T> { WorkIter { inner: self.buf.iter(), visits: &self.visits } }",
        "pub(crate) fn iter(&self) -> impl Iterator<Item = &T> { self.buf.iter() }"));
    // WA-a: `use … as` alias outside the module.
    run("wa-use-as", INC_RS, format!("use crate::kiln::pp::PpRecord as ZzRec;\n{}",
        entry("(record: &ZzRec)", &RESCAN.replace('R', "record"))));
    // WA-a': alias declared in another (unscanned) file.
    run("wa-alias-other-file", INC_RS, entry("(record: &crate::ranges::ZzRec)", &RESCAN.replace('R', "record")));
    // WA-b: generic parameter bounded by `Borrow<PpRecord>` (and the `where` form).
    run("wa-generic", INC_RS, entry("<R: std::borrow::Borrow<PpRecord>>(record: &R)",
        &format!("let raw: &PpRecord = std::borrow::Borrow::borrow(record); {}", RESCAN.replace('R', "raw"))));
    run("wa-generic-where", INC_RS, entry("<R>(record: &R) where R: std::borrow::Borrow<PpRecord>",
        &format!("let raw: &PpRecord = std::borrow::Borrow::borrow(record); {}", RESCAN.replace('R', "raw"))));
    run("wa-impl-trait-param", INC_RS, entry("(record: &impl ZzRecordLike)", "record.zz_rescan();"));
    // WA-c: `from_record`'s pure-forward check admits a method call on the raw record.
    run("wa-forward-method", INC_RS, format!(
        "{CLEAN_INC}\ntrait ZzRescan {{ fn zz_rescanned(&self) -> &Self; }}\n\
         impl ZzRescan for PpRecord {{ fn zz_rescanned(&self) -> &Self {{ {} self }} }}\n\
         impl Inclusions {{\n\
         pub fn from_record(record: &PpRecord) -> Inclusions {{ Self::from_record_counted(record.zz_rescanned()).0 }}\n\
         pub fn from_record_counted(record: &PpRecord) -> (Inclusions, u64) {{\n\
         let steps = Cell::new(0u64); let record = MeteredRecord::new(record, &steps); (build(&record), steps.get())\n}}\n}}\n",
        RESCAN.replace('R', "self")));
    // N: `cfg_attr` with a second attribute behind an allowed first one.
    run("n-cfg-attr-second-attr", WALK_RS, CLEAN_WALK.replace(
        "pub(crate) fn len(&self) -> usize { self.buf.len() }",
        "#[cfg_attr(all(), allow(dead_code), cfg(any()))]\n        pub(crate) fn len(&self) -> usize { self.buf.len() }"));
    // N: `::std::vec!` in a no-field method (std can be redirected by `extern crate … as std`).
    run("n-std-vec-in-fmt", WALK_RS, CLEAN_WALK.replace(
        "fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }",
        "fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { let raw = ::std::vec!(@raw self); f.write_str(&raw.len().to_string()) }"));
    // N: module AND types renamed together: the file is skipped whole.
    run("n-rename-module-and-types", WALK_RS,
        "mod meter {\n    pub(crate) struct Stack<T> { buf: Vec<T> }\n\
         impl<T> std::ops::Deref for Stack<T> { type Target = [T]; fn deref(&self) -> &[T] { &self.buf } }\n}\n".to_owned());
    for l in &report {
        eprintln!("ZZ {l}");
    }
}
