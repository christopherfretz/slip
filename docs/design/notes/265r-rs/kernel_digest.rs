//! PROTOTYPE of `crates/slip_digest/src/metered.rs` (kernel A, design 265r).
//! Std only, no bang macro, no derive, no `use` of the enclosing crate.
//! Guarded data: `WorkStack::buf`, `ChainList::items`, `WorkIter::inner`.

use ::std::cell::Cell;
use ::std::slice::Iter;

/// What a chain list stores its elements in (`SmallDecls` in `units.rs`).
/// `as_slice` is called only by [`ChainList::iter`], on a store nothing
/// else can name.
pub(crate) trait ListStore<T> {
    fn empty() -> Self;
    fn push(&mut self, item: T);
    fn len(&self) -> usize;
    fn as_slice(&self) -> &[T];
}

pub(crate) struct WorkStack<T> {
    buf: Vec<T>,
    visits: Cell<u64>,
}

impl<T> WorkStack<T> {
    #[inline]
    pub(crate) fn empty() -> Self {
        Self { buf: Vec::new(), visits: Cell::new(0) }
    }
    #[inline]
    pub(crate) fn with_capacity(cap: usize) -> Self {
        Self { buf: Vec::with_capacity(cap), visits: Cell::new(0) }
    }
    #[inline]
    pub(crate) fn new(first: T) -> Self {
        Self { buf: Vec::from([first]), visits: Cell::new(0) }
    }
    #[inline]
    pub(crate) fn push(&mut self, item: T) {
        self.buf.push(item);
    }
    #[inline]
    pub(crate) fn pop(&mut self) -> Option<T> {
        let item = self.buf.pop()?;
        self.visits.set(self.visits.get().saturating_add(1));
        Some(item)
    }
    #[inline]
    pub(crate) fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.buf.extend(iter);
    }
    #[inline]
    pub(crate) fn clear(&mut self) {
        self.buf.clear();
        self.visits.set(0);
    }
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.buf.len()
    }
    #[inline]
    pub(crate) fn capacity(&self) -> usize {
        self.buf.capacity()
    }
    #[inline]
    pub(crate) fn iter(&self) -> WorkIter<'_, T> {
        WorkIter { inner: self.buf.iter(), visits: &self.visits }
    }
    #[inline]
    pub(crate) fn take_visits(&self) -> u64 {
        self.visits.replace(0)
    }
    /// Ends the metering.
    #[inline]
    pub(crate) fn into_vec(self) -> Vec<T> {
        self.buf
    }
}

impl<T> Default for WorkStack<T> {
    fn default() -> Self {
        Self::empty()
    }
}

pub(crate) struct WorkIter<'a, T> {
    inner: Iter<'a, T>,
    visits: &'a Cell<u64>,
}

impl<'a, T> Iterator for WorkIter<'a, T> {
    type Item = &'a T;
    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        let item = self.inner.next()?;
        self.visits.set(self.visits.get().saturating_add(1));
        Some(item)
    }
}

impl<'a, T> IntoIterator for &'a WorkStack<T> {
    type Item = &'a T;
    type IntoIter = WorkIter<'a, T>;
    #[inline]
    fn into_iter(self) -> WorkIter<'a, T> {
        self.iter()
    }
}

pub(crate) struct ChainList<L> {
    items: L,
    visits: Cell<u64>,
}

impl<L> ChainList<L> {
    #[inline]
    pub(crate) fn new<T>() -> Self
    where
        L: ListStore<T>,
    {
        Self { items: L::empty(), visits: Cell::new(0) }
    }
    #[inline]
    pub(crate) fn push<T>(&mut self, item: T)
    where
        L: ListStore<T>,
    {
        self.items.push(item);
    }
    #[inline]
    pub(crate) fn len<T>(&self) -> usize
    where
        L: ListStore<T>,
    {
        self.items.len()
    }
    #[inline]
    pub(crate) fn iter<T>(&self) -> WorkIter<'_, T>
    where
        L: ListStore<T>,
    {
        WorkIter { inner: self.items.as_slice().iter(), visits: &self.visits }
    }
    #[inline]
    pub(crate) fn take_visits(&self) -> u64 {
        self.visits.replace(0)
    }
    /// Ends the metering.
    #[inline]
    pub(crate) fn finish(self) -> L {
        self.items
    }
}
