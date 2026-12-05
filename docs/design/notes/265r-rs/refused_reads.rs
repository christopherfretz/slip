// Every spelling found so far of an uncounted read from OUTSIDE the kernels.
// Each marked line must be an error with exactly the code after `//~`.
#![forbid(unsafe_code)]
#![allow(dead_code, unused)]
include!("stubs.rs");
#[path = "kernel_digest.rs"]
mod metered;
#[path = "kernel_record.rs"]
mod metered_record;

mod inclusions {
    use crate::kiln::lex::Interner;
    use crate::kiln::pp::{PpRecord, Undef};
    use crate::kiln::source::{FileId, SourceManager};
    use crate::metered_record::{MeteredIter, MeteredRecord, MeteredSlice};
    pub struct Inclusions(pub usize);
    pub(crate) fn build(
        record: MeteredRecord<'_>,
        _sm: &SourceManager,
        _interner: &Interner,
        _main_file: Option<FileId>,
    ) -> Inclusions {
        Inclusions(0)
    }

    // Y5, Z1 (WP-235): the field.
    fn y5(record: MeteredRecord<'_>) -> usize {
        record.inner.undefs().len() //~ E0616
    }
    // N12, C12, v14 (raw identifier).
    fn n12(record: MeteredRecord<'_>) -> usize {
        record.r#inner.undefs().len() //~ E0616
    }
    // E5b, C13: a field-name macro outside the kernel.
    macro_rules! raw { ($s:expr) => { $s.inner }; } //~ E0616
    fn e5b(record: MeteredRecord<'_>) -> usize {
        raw!(record).undefs().len()
    }
    // The slice behind a metered slice.
    fn slice_field<'a>(s: MeteredSlice<'a, Undef>) -> &'a [Undef] {
        s.slice //~ E0616
    }
    // E6, v6a, v6b, v6c, C4, C11: a borrowing trait written outside.
    impl<'a> std::ops::Deref for MeteredSlice<'a, Undef> {
        type Target = [Undef];
        fn deref(&self) -> &[Undef] {
            self.slice //~ E0616
        }
    }
    impl<'a> std::borrow::Borrow<PpRecord> for MeteredRecord<'a> {
        fn borrow(&self) -> &PpRecord {
            self.inner //~ E0616
        }
    }
    // WA-c: a local trait method (on the view: the record is not in reach).
    trait ZzRescan {
        fn zz_rescanned(&self) -> usize;
    }
    impl ZzRescan for MeteredRecord<'_> {
        fn zz_rescanned(&self) -> usize {
            self.inner.undefs().len() //~ E0616
        }
    }
    // v13a: an inherent impl outside the kernel.
    impl<'a> MeteredRecord<'a> {
        fn raw(&self) -> &'a PpRecord {
            self.inner //~ E0616
        }
    }
    // v7b: the iterator's slice.
    fn iter_slice<'a>(it: MeteredIter<'a, Undef>) -> &'a [Undef] {
        it.inner.as_slice() //~ E0616
    }
    fn iter_as_slice<'a>(it: MeteredIter<'a, Undef>) -> &'a [Undef] {
        it.as_slice() //~ E0599
    }
    // N4, v6c: ranges and slices by index.
    fn index_range<'a>(s: MeteredSlice<'a, Undef>) -> &'a Undef {
        &s[..] //~ E0308
    }
    // N7: formatting or comparing a view reads it whole.
    fn debug(s: MeteredSlice<'_, Undef>) -> String {
        format!("{s:?}") //~ E0277
    }
}

mod walk {
    use crate::metered::{ChainList, ListStore, WorkIter, WorkStack};
    // Y1 (WP-235): as_slice written outside.
    impl<T> WorkStack<T> {
        fn as_slice(&self) -> &[T] {
            &self.buf //~ E0616
        }
    }
    // Z5, R1, E1b: Deref, under any alias of the trait.
    use std::ops::Deref as Dr;
    impl<T> Dr for WorkStack<T> {
        type Target = [T];
        fn deref(&self) -> &[T] {
            &self.buf //~ E0616
        }
    }
    // E7: the field from another module.
    fn e7(s: &WorkStack<u32>) -> usize {
        s.buf.len() //~ E0616
    }
    // E3: IntoIterator by value, yielding the vector's own iterator.
    impl<T> IntoIterator for WorkStack<T> {
        type Item = T;
        type IntoIter = std::vec::IntoIter<T>;
        fn into_iter(self) -> Self::IntoIter {
            self.buf.into_iter() //~ E0616
        }
    }
    // N6: mem::take on the buffer.
    fn n6(s: &mut WorkStack<u32>) -> Vec<u32> {
        std::mem::take(&mut s.buf) //~ E0616
    }
    // N7: derive-like reads.
    fn n7(a: &WorkStack<u32>, b: &WorkStack<u32>) -> bool {
        a == b //~ E0369
    }
    fn n7_debug(a: &WorkStack<u32>) -> String {
        format!("{a:?}") //~ E0277
    }
    fn iter_slice<'a>(a: &'a WorkStack<u32>) -> &'a [u32] {
        a.iter().as_slice() //~ E0599
    }
    fn iter_inner<'a>(it: WorkIter<'a, u32>) -> &'a [u32] {
        it.inner.as_slice() //~ E0616
    }
    // R2: an unmetered `contains` written outside.
    fn r2<L: ListStore<u32>>(c: &ChainList<L>) -> bool {
        c.items.as_slice().contains(&1) //~ E0616
    }
}
fn main() {}
