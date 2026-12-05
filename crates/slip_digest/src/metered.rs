//! Kernel A of the step meter (`spec/harness.md` §3.3, design 265r): the
//! digest walk's metered work lists.
//!
//! The guarded data is the elements of a [`WorkStack`] and of a
//! [`ChainList`]. It sits in private fields, so Rust's privacy rules refuse
//! a read written anywhere outside this file; the functions here hand an
//! element out only by counting it ([`WorkStack::pop`], each element a
//! [`WorkIter`] yields), or end the metering ([`WorkStack::into_vec`],
//! [`ChainList::finish`]). A rescan of a list inside a walk's loop therefore
//! shows up in the walk's exact counters (WP-235 MF-1, MF-2) instead of
//! hiding from every cost guard.
//!
//! This file is pinned by its BLAKE3 digest (`cargo xtask lint`, `metered`):
//! a change is reviewed against the kernel rules of §3.3 (private fields
//! only, no bang macro, no derive, no `cfg`, std named through `::std::`)
//! and re-pinned. Std only; it names nothing of its crate.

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

/// A metered work stack (WP-235 MF-1): counts every `pop` and every element
/// visited by `.iter()` (including `.iter().any(...)`, `.find(...)` and
/// `for x in &stack`).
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

    /// Ends the metering: for a list whose walk is over (the numbering's
    /// final tables).
    #[inline]
    pub(crate) fn into_vec(self) -> Vec<T> {
        self.buf
    }
}

impl<T> Default for WorkStack<T> {
    #[inline]
    fn default() -> Self {
        Self::empty()
    }
}

/// The metered iterator of a [`WorkStack`] or a [`ChainList`]: it implements
/// only `next`, so every combinator counts every element it visits.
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

/// The list `Walk::chain` builds (WP-235 FR2 MF-2). Every element
/// [`ChainList::iter`] visits is counted, so a rescan of the list inside
/// `chain`'s loop (say a `contains` check per redeclaration) shows up in
/// `chain_steps`: `chain` adds [`ChainList::take_visits`] to its counters.
/// [`ChainList::finish`] ends the metering with the loop.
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

    /// `chain`'s loop reads no element today; its tests rescan through this.
    #[allow(dead_code, reason = "only the WP-235 MF-2 tests read the chain list")]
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
