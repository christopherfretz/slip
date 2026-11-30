//! The influence of owned macros through read-only directives
//! (`spec/verify.md` §2.1 rule (2), WP-180 fix round 3, WA-C1 and WA-C2).
//!
//! One pass over [`PpStream`] (the translation unit's conditionals and
//! the macro events of every name a condition reads, in preprocessing
//! order) with one conditional stack. Inclusions nest inside groups, so
//! one stack covers the include chain.
//!
//! - A directive is **non-read-only** if its file is not read-only (owned
//!   or rebuilt), or if it is **influenced**: made while an open taken
//!   group whose conditional lies in a read-only context (a read-only
//!   file, an instance on a read-only chain, a tainted file) read an
//!   owned or influenced definition, or read an undefined name that is a
//!   hit (below). Every directive inside an inclusion entered under such
//!   a group is influenced (the group stays open on the stack).
//! - Per name, `cleared` (the ruling's `cleared_by_owned`) is set when a
//!   non-read-only `#undef` or `pop_macro` ends a read-only, command-line
//!   or predefined definition (or one in the chain of redefinitions it
//!   ended), and cleared only when a clean read-only `#define`, or a
//!   `pop_macro` restoring a faithful state, re-establishes the name. A
//!   read-only `#undef` does not clear it. A test of an undefined name is
//!   a hit iff it is set.
//! - A `pop_macro` restores faithfully only when it and its `push_macro`
//!   are on one side (both clean read-only, or both non-read-only with no
//!   clean read-only directive of the name between them); otherwise the
//!   dependency's build saw a different stack, and the name's binding is
//!   marked `tainted` (a read of it is a hit) and `cleared` set.
//!
//! The result is, for every skipped conditional (`NotTaken`,
//! `NotEvaluated`), whether it or an earlier branch of its conditional
//! read an owned or influenced macro: once over every read, and once
//! with the definitions of the conditional's own file exempt (WP-180
//! fix round 2's `reads_earlier_self` exemption).

use slip_kiln::inclusions::{PpCtx, PpEventKind, PpStream};
use slip_kiln::kiln::pp::{CondKind, CondOutcome};
use slip_kiln::kiln::source::FileId;

/// The walk's answer for one skipped conditional.
pub(crate) const EVALUATED: u8 = 1;
/// It, or an earlier branch, read an owned or influenced macro.
pub(crate) const HIT: u8 = 2;
/// The same, with definitions of the conditional's own file exempt.
pub(crate) const HIT_EXEMPT: u8 = 4;

/// What the walk is told of the translation unit's files and instances.
pub(crate) struct Classes<'a> {
    /// Whether a file is not read-only by its own path (owned or rebuilt).
    pub file_nonro: &'a mut dyn FnMut(FileId) -> bool,
    /// Whether row `i`'s instance is in a read-only context (a read-only
    /// file, an instance whose site is on a read-only chain, or a
    /// tainted file).
    pub row_ro: &'a [bool],
    /// Whether the main file is in a read-only context.
    pub main_ro: bool,
}

/// One frame of the conditional stack.
#[derive(Clone, Copy)]
enum Frame {
    /// An instance entered; `infl` is the influence it was entered under.
    Inst { infl: bool },
    /// An open conditional.
    Group {
        /// The influence outside it.
        outer: bool,
        /// The influence inside its current group.
        infl: bool,
        /// Its conditional lies in a read-only context.
        ro: bool,
        /// Some branch so far read an owned or influenced macro.
        acc: bool,
        /// The same, with the own file's definitions exempt.
        acc_exempt: bool,
    },
}

/// The state of a name saved by `push_macro`.
#[derive(Clone, Copy)]
struct Saved {
    nonro: bool,
    cleared: bool,
    tainted: bool,
    epoch: u32,
}

/// Per-name state.
#[derive(Clone, Default)]
struct Name {
    cleared: bool,
    tainted: bool,
    /// Index of the last clean read-only directive of the name (+1).
    epoch: u32,
    pushed: Vec<Saved>,
    /// Clean read-only pushes popped by a non-read-only `pop_macro`.
    stolen: u32,
}

/// Runs the walk; the answer for skipped conditional `c` is
/// `result[c]` ([`EVALUATED`], [`HIT`], [`HIT_EXEMPT`]).
pub(crate) fn run(stream: &PpStream, classes: &mut Classes<'_>) -> Vec<u8> {
    let mut result: Vec<u8> = vec![0; stream.conds as usize];
    let mut def_nonro: Vec<bool> = vec![false; stream.defs.len()];
    // A definition never seen made (command line, predefines, builtin,
    // restored) is read-only: its chain holds a read-only definition.
    let mut chain_ro: Vec<bool> = vec![true; stream.defs.len()];
    let mut names: Vec<Name> = vec![Name::default(); stream.names as usize];
    let mut stack: Vec<Frame> = Vec::new();
    let infl = |stack: &[Frame]| match stack.last() {
        Some(Frame::Inst { infl } | Frame::Group { infl, .. }) => *infl,
        None => false,
    };

    for (seq, ev) in stream.events.iter().enumerate() {
        let seq = seq as u32 + 1;
        let file_nonro = ev.file.is_some_and(|f| (classes.file_nonro)(f));
        let here = infl(&stack);
        let nonro = file_nonro || here;
        match ev.kind {
            PpEventKind::Enter => stack.push(Frame::Inst { infl: here }),
            PpEventKind::Leave => {
                while let Some(f) = stack.pop() {
                    if matches!(f, Frame::Inst { .. }) {
                        break;
                    }
                }
            }
            PpEventKind::Cond { cond, kind, outcome, reads_lo, reads_hi } => {
                let (own, own_exempt) =
                    read_hits(stream, &names, &def_nonro, reads_lo..reads_hi, ev.file);
                let ro_ctx = match ev.ctx {
                    PpCtx::Main => classes.main_ro,
                    PpCtx::Row(i) => classes.row_ro.get(i as usize).copied().unwrap_or(true),
                    PpCtx::Image(_) => !file_nonro,
                    PpCtx::Builtin | PpCtx::Unknown => false,
                };
                let taken = outcome == CondOutcome::Taken;
                let skipped = matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated);
                let (acc, acc_exempt) =
                    step_group(&mut stack, kind, here, taken, ro_ctx, (own, own_exempt));
                if skipped && let Some(slot) = result.get_mut(cond as usize) {
                    *slot = EVALUATED
                        | if acc { HIT } else { 0 }
                        | if acc_exempt { HIT_EXEMPT } else { 0 };
                }
            }
            PpEventKind::Define { def } => {
                let d = def as usize;
                let Some(pd) = stream.defs.get(d) else { continue };
                if let Some(x) = def_nonro.get_mut(d) {
                    *x = nonro;
                }
                let prev_ro =
                    pd.prev.is_some_and(|p| chain_ro.get(p as usize).copied().unwrap_or(true));
                if let Some(x) = chain_ro.get_mut(d) {
                    *x = !nonro || prev_ro;
                }
                if let Some(n) = names.get_mut(pd.name as usize) {
                    n.tainted = false;
                    if !nonro {
                        n.cleared = false;
                        n.epoch = seq;
                    }
                }
            }
            PpEventKind::Undef { name, ended } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                if nonro
                    && let Some(e) = ended
                    && (chain_ro.get(e as usize).copied().unwrap_or(true) || n.tainted)
                {
                    n.cleared = true;
                }
                n.tainted = false;
                if !nonro {
                    n.epoch = seq;
                }
            }
            PpEventKind::Push { name } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                let saved = Saved { nonro, cleared: n.cleared, tainted: n.tainted, epoch: n.epoch };
                n.pushed.push(saved);
                if !nonro {
                    n.epoch = seq;
                }
            }
            PpEventKind::Pop { name, restored, matched } => {
                if let Some(n) = names.get_mut(name as usize) {
                    n.pop(nonro, restored.is_some(), matched, seq);
                }
            }
        }
    }
    result
}

/// Whether the reads `range` of a conditional in `file` hit: once over
/// every read, and once with the definitions of `file` exempt.
fn read_hits(
    stream: &PpStream,
    names: &[Name],
    def_nonro: &[bool],
    range: std::ops::Range<u32>,
    file: Option<FileId>,
) -> (bool, bool) {
    let mut own = false;
    let mut own_exempt = false;
    let reads = stream.reads.get(range.start as usize..range.end as usize).unwrap_or(&[]);
    for r in reads {
        let Some(n) = names.get(r.name as usize) else { continue };
        let (hit, exempt_hit) = match r.def {
            Some(d) => {
                let d = d as usize;
                let owned_def = def_nonro.get(d).copied().unwrap_or(true);
                let own_file =
                    stream.defs.get(d).is_some_and(|x| x.file.is_some() && x.file == file);
                (owned_def || n.tainted, n.tainted || (owned_def && !own_file))
            }
            None => (n.cleared, n.cleared),
        };
        own |= hit;
        own_exempt |= exempt_hit;
    }
    (own, own_exempt)
}

/// Steps the conditional stack for a conditional of `kind` (its group
/// `taken`, in a read-only context `ro_ctx`) whose reads hit `own` (and
/// with the own file exempt); `here` is the influence before it. Returns
/// the hits of the conditional and its earlier branches.
fn step_group(
    stack: &mut Vec<Frame>,
    kind: CondKind,
    here: bool,
    taken: bool,
    ro_ctx: bool,
    (own, own_exempt): (bool, bool),
) -> (bool, bool) {
    if kind.is_opener() {
        stack.push(Frame::Group {
            outer: here,
            infl: here || (taken && ro_ctx && own),
            ro: ro_ctx,
            acc: own,
            acc_exempt: own_exempt,
        });
        (own, own_exempt)
    } else if kind == CondKind::Endif {
        if matches!(stack.last(), Some(Frame::Group { .. })) {
            stack.pop();
        }
        (own, own_exempt)
    } else if let Some(Frame::Group { outer, infl, ro, acc, acc_exempt }) = stack.last_mut() {
        *acc |= own;
        *acc_exempt |= own_exempt;
        *infl = *outer || (taken && *ro && *acc);
        (*acc, *acc_exempt)
    } else {
        (own, own_exempt)
    }
}

impl Name {
    /// A `pop_macro` of the name (`restored`: it restored a definition;
    /// `matched`: something was pushed), made non-read-only or not, at
    /// stream position `seq`.
    fn pop(&mut self, nonro: bool, restored: bool, matched: bool, seq: u32) {
        if !matched {
            // Nothing was pushed here; the dependency's build may still
            // hold a read-only push an owned pop took.
            if !nonro && self.stolen > 0 {
                self.stolen -= 1;
                self.tainted = true;
                self.cleared = true;
            }
            return;
        }
        let faithful = match self.pushed.pop() {
            Some(s) if s.nonro == nonro && (!nonro || s.epoch == self.epoch) => Some(s),
            Some(s) => {
                if nonro && !s.nonro {
                    self.stolen += 1;
                }
                None
            }
            None => None,
        };
        if let Some(s) = faithful {
            self.cleared = s.cleared;
            self.tainted = s.tainted;
        } else {
            self.cleared = true;
            self.tainted = restored;
        }
        if !nonro {
            self.epoch = seq;
        }
    }
}
