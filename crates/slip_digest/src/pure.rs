//! When a pure-abort memo entry may be served (`spec/digest.md` §12.1,
//! WP-208 fix round 3).
//!
//! A pure `DEPTH_LIMIT` abort met no cycle: every in-progress check its
//! computation made answered "absent" (a "present" answer is a cycle, or
//! for a content-keyed owner a `self_rooted` unit, and nothing above one
//! is memoised). The entry stands for that computation only where each of
//! those checks would answer "absent" again. A key its computation
//! entered may be in progress where it is asked for later (an ancestor of
//! the later point), and a cold walk then stops there with a cycle; the
//! entry would not. So each entry carries its [`Filter`]: exactly the
//! entities its computation checked, by in-progress set, and is served
//! only where none of them is in progress ([`Walk::pure_serves`]). Then
//! every check the cold walk makes answers as the stored computation's
//! did, and the cold walk is that computation.
//!
//! How a filter is gathered. Each of the four in-progress sets a
//! computation checks ([`InProgress`]: keys, content, listed namespaces,
//! existing entities) logs the entities it answers "absent" for while a
//! memoised computation is open. A computation takes a [`Mark`] of the
//! four logs when it starts ([`Walk::pure_start`]) and closes it when it
//! ends ([`Walk::pure_end`]):
//!
//! - One that met no abort drops what it logged. Clean memos need no
//!   filter, nor do the computations around a clean one: a complete
//!   computation that reached an entity in progress where it is asked for
//!   later would reach that entity's computation, which reaches it, a
//!   cycle, which is an abort; and a clean hit comes before the
//!   in-progress check, so it answers the same anywhere.
//! - One that met an abort keeps what it logged, sorted and without
//!   repeats, for the computation around it; that is its filter.
//!
//! A nested abort hit logs its entry's filter ([`Walk::pure_hit`]): the
//! computation around depends on every check the entry's computation
//! made.
//!
//! A set put aside (the keys in `content_hash`, both sets in probe
//! writing) is replaced by another instance with its own log, which
//! starts empty: what is checked against it does not depend on the
//! context, and it is not in the filter of a computation around.
//!
//! Exact, not a Bloom filter (the fix round's ruling allowed either): on
//! a deep DAG about a hundred keys are in progress where an entry that
//! checked tens of others is asked for again, and a 256-bit filter
//! collides almost always, so almost every hit would walk cold, and the
//! cost the abort memos remove would come back. An exact set misses only
//! where the cold walk differs.

use slip_kiln::kiln::ast::DeclId;

use crate::walk::{FastSet, Walk};

/// The tags of the four sets in a [`Filter`]'s entries.
const KEYS: u64 = 0;
const CONTENT: u64 = 1;
const LISTED: u64 = 2;
const EXISTING: u64 = 3;

/// One in-progress set and the entities it has answered "absent" for
/// since the oldest memoised computation open over it started.
#[derive(Default, Debug)]
pub(crate) struct InProgress {
    set: FastSet<DeclId>,
    log: Vec<DeclId>,
}

impl InProgress {
    pub(crate) fn insert(&mut self, d: DeclId) -> bool {
        self.set.insert(d)
    }

    pub(crate) fn remove(&mut self, d: &DeclId) -> bool {
        self.set.remove(d)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// The in-progress check of a computation: whether `d` is in the set;
    /// if not, the answer is logged (a filter holds it).
    pub(crate) fn check(&mut self, d: DeclId) -> bool {
        if self.set.contains(&d) {
            return true;
        }
        self.log.push(d);
        false
    }

    /// [`InProgress::check`], and `d` inserted if absent: whether it was
    /// absent.
    pub(crate) fn check_insert(&mut self, d: DeclId) -> bool {
        let fresh = self.set.insert(d);
        if fresh {
            self.log.push(d);
        }
        fresh
    }

    /// Forgets the log (no computation is open over the set).
    pub(crate) fn clear_log(&mut self) {
        self.log.clear();
    }
}

/// The entities a pure abort's computation checked in each in-progress
/// set: `tag << 32 | index`, sorted, without repeats; `None` when empty.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Filter(Option<Box<[u64]>>);

impl Filter {
    /// How many entities it holds.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |f| f.len())
    }

    fn entries(&self) -> impl Iterator<Item = (u64, DeclId)> + '_ {
        self.0.iter().flat_map(|f| f.iter()).map(|&x| {
            let index = u32::try_from(x & u64::from(u32::MAX)).unwrap_or(u32::MAX);
            (x >> 32, DeclId::new(index))
        })
    }
}

/// Where a computation's logging began in each of the four sets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark([usize; 4]);

impl Walk<'_> {
    fn pure_sets(&self) -> [&InProgress; 4] {
        [
            &self.keys_in_progress,
            &self.content_in_progress,
            &self.existing_state.listed_in_progress,
            &self.existing_state.in_progress,
        ]
    }

    fn pure_sets_mut(&mut self) -> [&mut InProgress; 4] {
        [
            &mut self.keys_in_progress,
            &mut self.content_in_progress,
            &mut self.existing_state.listed_in_progress,
            &mut self.existing_state.in_progress,
        ]
    }

    /// A memoised computation starts: what the sets log from here is its.
    pub(crate) fn pure_start(&mut self) -> Mark {
        // No ownership decision and no numbering is under way: their own
        // in-progress sets are never part of an entry's context.
        debug_assert!(self.owned_state_idle(), "a memoised computation inside `owned`");
        debug_assert!(!crate::local::numbering_mode(self), "a memoised computation numbering");
        self.pure_open += 1;
        let [k, c, l, e] = self.pure_sets().map(|s| s.log.len());
        Mark([k, c, l, e])
    }

    /// The computation started at `m` ends; `clean` if it met no abort.
    /// Its filter: empty if clean (what it logged is dropped), otherwise
    /// what it logged, which stays logged for the computation around it.
    pub(crate) fn pure_end(&mut self, m: Mark, clean: bool) -> Filter {
        self.pure_open -= 1;
        let mut out = Vec::new();
        for ((tag, s), at) in (0u64..).zip(self.pure_sets_mut()).zip(m.0) {
            debug_assert!(s.log.len() >= at, "a log shorter than its mark");
            let at = at.min(s.log.len());
            if clean {
                s.log.truncate(at);
                continue;
            }
            let mut seg = s.log.split_off(at);
            seg.sort_unstable_by_key(|d| d.index());
            seg.dedup();
            out.extend(seg.iter().map(|d| tag << 32 | u64::from(d.index())));
            s.log.extend(seg);
        }
        if self.pure_open == 0 {
            for s in self.pure_sets_mut() {
                s.clear_log();
            }
        }
        Filter((!out.is_empty()).then(|| out.into_boxed_slice()))
    }

    /// An abort entry with filter `f` may be served here: none of the
    /// entities its computation checked is in progress.
    pub(crate) fn pure_serves(&self, f: &Filter) -> bool {
        let sets = self.pure_sets();
        f.entries().all(|(tag, d)| {
            let s = match tag {
                KEYS => sets[0],
                CONTENT => sets[1],
                LISTED => sets[2],
                EXISTING => sets[3],
                _ => return false,
            };
            !s.set.contains(&d)
        })
    }

    /// An abort entry with filter `f` is served: the computations open
    /// depend on every check its computation made.
    pub(crate) fn pure_hit(&mut self, f: &Filter) {
        if self.pure_open == 0 {
            return;
        }
        let mut sets = self.pure_sets_mut();
        for (tag, d) in f.entries() {
            if let Some(s) = usize::try_from(tag).ok().and_then(|t| sets.get_mut(t)) {
                s.log.push(d);
            }
        }
    }
}
