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
//! - One that met an abort makes what it logged into a [`Node`]: the
//!   entities it checked itself, sorted and without repeats, and the
//!   nodes of the aborted computations inside it. Its filter is that node
//!   in each set, and the node is logged for the computation around it.
//!
//! A nested abort hit logs its entry's filter ([`Walk::pure_hit`]): the
//! computation around depends on every check the entry's computation
//! made. So a filter is a DAG that shares the filters inside it. Copied
//! instead (this round's first version), an entry deep in a DAG of types
//! held every entity under it, and memory grew with the square of the
//! depth.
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
//! cost the abort memos remove would come back. The exact check misses
//! only where the cold walk differs. It costs a look-up for each entity
//! of each node the filter reaches, and nothing in a set that is empty.

use std::cell::Cell;
use std::rc::Rc;

use slip_kiln::kiln::ast::DeclId;

use crate::walk::{FastSet, Walk};

/// One in-progress set, the entities it has answered "absent" for since
/// the oldest memoised computation open over it started, and the nodes
/// ([`Node`]) of the aborted computations that ended or were served in
/// that time.
#[derive(Default, Debug)]
pub(crate) struct InProgress {
    set: FastSet<DeclId>,
    log: Vec<DeclId>,
    kids: Vec<Rc<Node>>,
}

thread_local! {
    /// The checks made on this thread ([`InProgress::none_of`]): a node
    /// whose `seen` is the current one was visited in this check. One
    /// count for every set (a set put aside is another instance, and a
    /// node may be checked against more than one); nodes never leave the
    /// thread.
    static CHECKS: Cell<u64> = const { Cell::new(0) };
}

impl InProgress {
    pub(crate) fn insert(&mut self, d: DeclId) -> bool {
        self.set.insert(d)
    }

    pub(crate) fn remove(&mut self, d: DeclId) -> bool {
        self.set.remove(&d)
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
        self.kids.clear();
    }

    /// The computation that logged from `(at, kids_at)` ends. Clean: what
    /// it logged is dropped. Otherwise it becomes one node (or none, or
    /// the single node it holds), logged in its place.
    fn end(&mut self, (at, kids_at): (usize, usize), clean: bool) -> Option<Rc<Node>> {
        debug_assert!(
            self.log.len() >= at && self.kids.len() >= kids_at,
            "a log shorter than its mark"
        );
        let at = at.min(self.log.len());
        let kids_at = kids_at.min(self.kids.len());
        if clean {
            self.log.truncate(at);
            self.kids.truncate(kids_at);
            return None;
        }
        let mut own = self.log.split_off(at);
        own.sort_unstable_by_key(|d| d.index());
        own.dedup();
        let mut kids = self.kids.split_off(kids_at);
        kids.sort_unstable_by_key(|k| Rc::as_ptr(k) as usize);
        kids.dedup_by(|a, b| Rc::ptr_eq(a, b));
        let node = match (own.is_empty(), kids.len()) {
            (true, 0) => return None,
            (true, 1) => kids.pop()?,
            _ => Rc::new(Node {
                own: own.into_boxed_slice(),
                kids: kids.into_boxed_slice(),
                seen: Cell::new(0),
            }),
        };
        self.kids.push(Rc::clone(&node));
        Some(node)
    }

    /// Whether no entity `n` reaches is in the set.
    fn none_of(&self, n: &Rc<Node>) -> bool {
        if self.set.is_empty() {
            return true;
        }
        // Each node once: a DAG's paths may be many more than its nodes.
        let check = CHECKS.with(|c| {
            c.set(c.get() + 1);
            c.get()
        });
        n.seen.set(check);
        let mut todo: Vec<&Node> = vec![n];
        while let Some(n) = todo.pop() {
            if n.own.iter().any(|d| self.set.contains(d)) {
                return false;
            }
            for k in &n.kids {
                if k.seen.get() != check {
                    k.seen.set(check);
                    todo.push(k);
                }
            }
        }
        true
    }
}

/// One aborted computation's part of a filter in one set: the entities it
/// checked itself, and the nodes of the aborted computations inside it,
/// computed or served. The filter holds every entity a node reaches.
#[derive(Debug)]
pub(crate) struct Node {
    own: Box<[DeclId]>,
    kids: Box<[Rc<Node>]>,
    /// The last check that visited it.
    seen: Cell<u64>,
}

/// The entities a pure abort's computation checked, in each of the four
/// sets (keys, content, listed, existing): a node, or none.
#[derive(Clone, Default, Debug)]
pub(crate) struct Filter([Option<Rc<Node>>; 4]);

/// Where a computation's logging began in each of the four sets: its log
/// and its nodes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark([(usize, usize); 4]);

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
        Mark(self.pure_sets().map(|s| (s.log.len(), s.kids.len())))
    }

    /// The computation started at `m` ends; `clean` if it met no abort.
    /// Its filter: empty if clean (what it logged is dropped), otherwise
    /// a node of what it logged in each set, which is logged for the
    /// computation around it.
    pub(crate) fn pure_end(&mut self, m: Mark, clean: bool) -> Filter {
        self.pure_open -= 1;
        let mut out: [Option<Rc<Node>>; 4] = Default::default();
        for ((s, at), o) in self.pure_sets_mut().into_iter().zip(m.0).zip(&mut out) {
            *o = s.end(at, clean);
        }
        if self.pure_open == 0 {
            for s in self.pure_sets_mut() {
                s.clear_log();
            }
        }
        Filter(out)
    }

    /// An abort entry with filter `f` may be served here: none of the
    /// entities its computation checked is in progress.
    pub(crate) fn pure_serves(&self, f: &Filter) -> bool {
        self.pure_sets().iter().zip(&f.0).all(|(s, n)| n.as_ref().is_none_or(|n| s.none_of(n)))
    }

    /// An abort entry with filter `f` is served: the computations open
    /// depend on every check its computation made.
    pub(crate) fn pure_hit(&mut self, f: &Filter) {
        if self.pure_open == 0 {
            return;
        }
        for (s, n) in self.pure_sets_mut().into_iter().zip(&f.0) {
            if let Some(n) = n {
                s.kids.push(Rc::clone(n));
            }
        }
    }
}
