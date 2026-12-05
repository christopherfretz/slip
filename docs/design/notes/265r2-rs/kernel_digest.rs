//! Kernel A of the step meter (`spec/harness.md` §3.3, designs 265r and
//! 265r2): the digest walk's metered work lists and the counters they
//! count into.
//!
//! The guarded data is the elements of a [`WorkStack`] and of a
//! [`ChainList`]. Both keep them in a `Vec` in a private field, so Rust's
//! privacy rules refuse a read written anywhere outside this file. The
//! functions here hand an element out only by counting it
//! ([`WorkStack::pop`], each element a [`WorkIter`] yields), or end the
//! metering ([`WorkStack::into_vec`], [`ChainList::finish`]).
//!
//! A count goes into a [`Steps`] counter, which only grows. A list is
//! bound to one counter, once: a `ChainList` when it is made, a `WorkStack`
//! by its first [`WorkStack::bind`]. From then on each counted read is in
//! that counter at once; no function hands the count to the caller to
//! forward, and none resets it.
//!
//! This file is pinned by its BLAKE3 digest (`cargo xtask lint`, `metered`):
//! a change is reviewed against the kernel rules of §3.3 and re-pinned. Std
//! only; it names nothing of its crate, defines no trait, and calls nothing
//! on its elements.

use ::std::cell::{Cell, OnceCell};
use ::std::rc::Rc;
use ::std::slice::Iter;

/// A step counter. It only grows: there is no reset, no subtraction and no
/// way to set it. Two handles made by this file's `share` are one counter.
pub(crate) struct Steps {
    n: Rc<Cell<u64>>,
}

impl Steps {
    #[inline]
    pub(crate) fn new() -> Self {
        Self { n: Rc::new(Cell::new(0)) }
    }

    #[inline]
    pub(crate) fn add(&self, n: u64) {
        self.n.set(self.n.get().saturating_add(n));
    }

    #[inline]
    pub(crate) fn get(&self) -> u64 {
        self.n.get()
    }

    #[inline]
    fn share(&self) -> Self {
        Self { n: Rc::clone(&self.n) }
    }
}

impl Default for Steps {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

/// What a list counts with: its own total, and the counter it is bound to.
struct Meter {
    total: Cell<u64>,
    sink: OnceCell<Steps>,
}

impl Meter {
    #[inline]
    fn unbound() -> Self {
        Self { total: Cell::new(0), sink: OnceCell::new() }
    }

    /// One counted read.
    #[inline]
    fn count(&self) {
        self.total.set(self.total.get().saturating_add(1));
        if let Some(sink) = self.sink.get() {
            sink.add(1);
        }
    }

    /// Binds to `steps` unless already bound; the reads counted so far go
    /// into it. A later call, whatever its counter, changes nothing.
    #[inline]
    fn bind(&self, steps: &Steps) {
        if self.sink.get().is_none() && self.sink.set(steps.share()).is_ok() {
            steps.add(self.total.get());
        }
    }
}

/// A metered work stack (WP-235 MF-1): counts every `pop` and every element
/// visited by `.iter()` (including `.iter().any(...)`, `.find(...)` and
/// `for x in &stack`).
pub(crate) struct WorkStack<T> {
    buf: Vec<T>,
    meter: Meter,
}

impl<T> WorkStack<T> {
    #[inline]
    pub(crate) fn empty() -> Self {
        Self { buf: Vec::new(), meter: Meter::unbound() }
    }

    #[inline]
    pub(crate) fn with_capacity(cap: usize) -> Self {
        Self { buf: Vec::with_capacity(cap), meter: Meter::unbound() }
    }

    #[inline]
    pub(crate) fn new(first: T) -> Self {
        Self { buf: Vec::from([first]), meter: Meter::unbound() }
    }

    /// Binds the stack to the counter its reads go into. The first call
    /// decides; the reads counted before it are added then.
    #[inline]
    pub(crate) fn bind(&self, steps: &Steps) {
        self.meter.bind(steps);
    }

    #[inline]
    pub(crate) fn push(&mut self, item: T) {
        self.buf.push(item);
    }

    #[inline]
    pub(crate) fn pop(&mut self) -> Option<T> {
        let item = self.buf.pop()?;
        self.meter.count();
        Some(item)
    }

    #[inline]
    pub(crate) fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.buf.extend(iter);
    }

    /// Empties the stack. Its binding and its counts stay.
    #[inline]
    pub(crate) fn clear(&mut self) {
        self.buf.clear();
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
        WorkIter { inner: self.buf.iter(), meter: &self.meter }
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
    meter: &'a Meter,
}

impl<'a, T> Iterator for WorkIter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<&'a T> {
        let item = self.inner.next()?;
        self.meter.count();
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
/// [`ChainList::iter`] visits is counted into the counter the list was made
/// with, so a rescan of the list inside `chain`'s loop (say a `contains`
/// check per redeclaration) shows up in `chain_steps`.
/// [`ChainList::finish`] ends the metering with the loop.
pub(crate) struct ChainList<T> {
    items: Vec<T>,
    meter: Meter,
}

impl<T> ChainList<T> {
    /// An empty list that keeps its elements in `buffer` (emptied first; a
    /// caller passes one it reuses, for its capacity) and counts into
    /// `steps`.
    #[inline]
    pub(crate) fn with_buffer(mut buffer: Vec<T>, steps: &Steps) -> Self {
        buffer.clear();
        let meter = Meter::unbound();
        meter.bind(steps);
        Self { items: buffer, meter }
    }

    #[inline]
    pub(crate) fn push(&mut self, item: T) {
        self.items.push(item);
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// `chain`'s loop reads no element today; its tests rescan through this.
    #[allow(dead_code, reason = "only the WP-235 MF-2 tests read the chain list")]
    #[inline]
    pub(crate) fn iter(&self) -> WorkIter<'_, T> {
        WorkIter { inner: self.items.iter(), meter: &self.meter }
    }

    /// How many reads this list has counted: a copy of what its counter
    /// already holds, for a second total the caller keeps.
    #[inline]
    pub(crate) fn visits(&self) -> u64 {
        self.meter.total.get()
    }

    /// Ends the metering.
    #[inline]
    pub(crate) fn finish(self) -> Vec<T> {
        self.items
    }
}
