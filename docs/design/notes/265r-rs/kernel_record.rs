//! PROTOTYPE of `crates/slip_kiln/src/metered_record.rs` (kernel B, design
//! 265r). No bang macro, no derive. Guarded data: `MeteredRecord::inner`,
//! `MeteredSlice::slice`, `MeteredIter::inner`.
//!
//! The only constructor of a `MeteredRecord` is in this file, and the only
//! functions that hold a `&PpRecord` beside one are the two entries below.

use ::std::cell::Cell;
use ::std::ops::Index;
use ::std::slice::Iter;

use crate::inclusions::Inclusions;
use crate::kiln::lex::Interner;
use crate::kiln::pp::{
    CondIx, Conditional, DefIx, Definition, IncContext, Inclusion, PpRecord, PpRecordScope, Read,
    ReadOwner, RecordFlags, Undef,
};
use crate::kiln::source::{FileId, Loc, SourceManager};

impl Inclusions {
    pub fn from_record(
        record: &PpRecord,
        sm: &SourceManager,
        interner: &Interner,
        main_file: Option<FileId>,
    ) -> Inclusions {
        Self::from_record_counted(record, sm, interner, main_file).0
    }

    #[doc(hidden)]
    pub fn from_record_counted(
        record: &PpRecord,
        sm: &SourceManager,
        interner: &Interner,
        main_file: Option<FileId>,
    ) -> (Inclusions, u64) {
        let steps = Cell::new(0u64);
        let view = MeteredRecord { inner: record, steps: &steps };
        let inc = crate::inclusions::build(view, sm, interner, main_file);
        (inc, steps.get())
    }
}

/// Test-only: a view for the exactness tests of this file's accessors.
#[cfg(test)]
pub(crate) fn with_view<R>(record: &PpRecord, f: impl FnOnce(MeteredRecord<'_>) -> R) -> (R, u64) {
    let steps = Cell::new(0u64);
    let r = f(MeteredRecord { inner: record, steps: &steps });
    (r, steps.get())
}

pub(crate) struct MeteredRecord<'a> {
    inner: &'a PpRecord,
    steps: &'a Cell<u64>,
}

impl Clone for MeteredRecord<'_> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for MeteredRecord<'_> {}

impl<'a> MeteredRecord<'a> {
    /// Adds `n` steps (work on data the caller derived).
    #[inline]
    pub(crate) fn bump(&self, n: u64) {
        self.steps.set(self.steps.get().saturating_add(n));
    }
    #[inline]
    fn slice<T>(&self, slice: &'a [T]) -> MeteredSlice<'a, T> {
        MeteredSlice { slice, steps: self.steps }
    }
    #[inline]
    pub(crate) fn gaps(&self) -> RecordFlags {
        self.bump(1);
        self.inner.gaps()
    }
    #[inline]
    pub(crate) fn scope(&self) -> PpRecordScope {
        self.bump(1);
        self.inner.scope()
    }
    #[inline]
    pub(crate) fn incs(&self) -> MeteredSlice<'a, Inclusion> {
        self.slice(self.inner.incs())
    }
    #[inline]
    pub(crate) fn conds(&self) -> MeteredSlice<'a, Conditional> {
        self.slice(self.inner.conds())
    }
    #[inline]
    pub(crate) fn defs(&self) -> MeteredSlice<'a, Definition> {
        self.slice(self.inner.defs())
    }
    #[inline]
    pub(crate) fn undefs(&self) -> MeteredSlice<'a, Undef> {
        self.slice(self.inner.undefs())
    }
    #[inline]
    pub(crate) fn reads(&self, owner: impl Into<ReadOwner>) -> MeteredSlice<'a, Read> {
        self.slice(self.inner.reads(owner))
    }
    #[inline]
    pub(crate) fn def(&self, d: DefIx) -> &'a Definition {
        self.bump(1);
        self.inner.def(d)
    }
    #[inline]
    pub(crate) fn cond(&self, c: CondIx) -> &'a Conditional {
        self.bump(1);
        self.inner.cond(c)
    }
    #[inline]
    pub(crate) fn inclusion_of(&self, sm: &SourceManager, loc: Loc) -> IncContext {
        self.bump(1);
        self.inner.inclusion_of(sm, loc)
    }
    #[inline]
    pub(crate) fn enclosing(&self, c: CondIx) -> Option<CondIx> {
        self.bump(1);
        self.inner.enclosing(c)
    }
}

pub(crate) struct MeteredSlice<'a, T> {
    slice: &'a [T],
    steps: &'a Cell<u64>,
}

impl<T> Clone for MeteredSlice<'_, T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for MeteredSlice<'_, T> {}

impl<'a, T> MeteredSlice<'a, T> {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.slice.len()
    }
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.slice.is_empty()
    }
    #[inline]
    pub(crate) fn get(&self, index: usize) -> Option<&'a T> {
        self.steps.set(self.steps.get().saturating_add(1));
        self.slice.get(index)
    }
    #[inline]
    pub(crate) fn iter(&self) -> MeteredIter<'a, T> {
        MeteredIter { inner: self.slice.iter(), steps: self.steps }
    }
}

impl<T> Index<usize> for MeteredSlice<'_, T> {
    type Output = T;
    #[inline]
    fn index(&self, index: usize) -> &T {
        self.steps.set(self.steps.get().saturating_add(1));
        &self.slice[index]
    }
}

pub(crate) struct MeteredIter<'a, T> {
    inner: Iter<'a, T>,
    steps: &'a Cell<u64>,
}

impl<'a, T> Iterator for MeteredIter<'a, T> {
    type Item = &'a T;
    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        let item = self.inner.next()?;
        self.steps.set(self.steps.get().saturating_add(1));
        Some(item)
    }
}

impl<'a, T> IntoIterator for MeteredSlice<'a, T> {
    type Item = &'a T;
    type IntoIter = MeteredIter<'a, T>;
    #[inline]
    fn into_iter(self) -> MeteredIter<'a, T> {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &MeteredSlice<'a, T> {
    type Item = &'a T;
    type IntoIter = MeteredIter<'a, T>;
    #[inline]
    fn into_iter(self) -> MeteredIter<'a, T> {
        self.iter()
    }
}
