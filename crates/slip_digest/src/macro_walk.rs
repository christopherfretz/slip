//! The influence of owned macros through read-only directives
//! (`spec/verify.md` §2.1 rule (2), WP-180 fix round 3, WA-C1 and WA-C2) and
//! command-line macro reads of skipped read-only groups (WP-180 limit (iii)).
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
//! - For WP-180 limit (iii) option (c), the same pass also tracks whether
//!   a skipped conditional (or an earlier branch of the same conditional)
//!   read a command-line `-D` definition (`PpDef::cmdline`) or a name
//!   left undefined by a command-line `-U` (`cmdline_undef`, cleared by
//!   any `#define` or non-command-line `#undef` and restored by a faithful
//!   `pop_macro`), recording the distinct macro name indices in
//!   [`WalkResult::cmdline_macros`]; and, for limit (iii)'s predefine
//!   channel (WP-216 round 3), whether it or an earlier branch read a
//!   compiler predefine (`PpDef::predefined`, Kiln's
//!   `DefSource::Predefined`).
//!
//! The result is, for every skipped conditional (`NotTaken`,
//! `NotEvaluated`), whether it or an earlier branch of its conditional
//! read an owned or influenced macro: once over every read, and once
//! with the definitions of the conditional's own file exempt (WP-180
//! fix round 2's `reads_earlier_self` exemption), plus [`CMDLINE`] when
//! it or an earlier branch read a command-line `-D` or `-U` macro, and
//! [`PREDEF`] when it or an earlier branch read a compiler predefine.

use std::collections::HashMap;

use slip_kiln::inclusions::{PpCtx, PpEventKind, PpStream};
use slip_kiln::kiln::pp::{CondKind, CondOutcome};
use slip_kiln::kiln::source::FileId;

/// The walk's answer for one skipped conditional.
pub(crate) const EVALUATED: u8 = 1;
/// It, or an earlier branch, read an owned or influenced macro.
pub(crate) const HIT: u8 = 2;
/// The same, with definitions of the conditional's own file exempt.
pub(crate) const HIT_EXEMPT: u8 = 4;
/// It, or an earlier branch, read a command-line `-D` definition or `-U`
/// undefine (`spec/verify.md` §2.1 limit (iii); WP-180 limit (iii)).
pub(crate) const CMDLINE: u8 = 8;
/// It, or an earlier branch, read a compiler predefine (a definition Kiln
/// records as `DefSource::Predefined`; `spec/verify.md` §2.1 limit (iii),
/// WP-216 round 3). A name no definition binds is not a predefine read.
pub(crate) const PREDEF: u8 = 16;

/// The result of [`run`]: per-conditional bit flags plus, for skipped
/// conditionals with [`CMDLINE`] set, the sorted distinct name indices in
/// [`PpStream::name_strs`] of the command-line macros read.
pub(crate) struct WalkResult {
    pub bits: Vec<u8>,
    pub cmdline_macros: HashMap<u32, Vec<u32>>,
}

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
        /// Distinct command-line macro name indices read by any branch so far.
        acc_cmdline: Vec<u32>,
        /// Some branch so far read a compiler predefine.
        acc_predef: bool,
    },
}

/// The state of a name saved by `push_macro`.
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent per-name preprocessor flags saved on push_macro"
)]
#[derive(Clone, Copy)]
struct Saved {
    nonro: bool,
    cleared: bool,
    tainted: bool,
    cmdline_undef: bool,
    epoch: u32,
}

/// Per-name state.
#[derive(Clone, Default)]
struct Name {
    cleared: bool,
    tainted: bool,
    /// The name was last undefined by a command-line `-U` (and not since
    /// `#define`d or `#undef`d by a file).
    cmdline_undef: bool,
    /// Index of the last clean read-only directive of the name (+1).
    epoch: u32,
    pushed: Vec<Saved>,
    /// Clean read-only pushes popped by a non-read-only `pop_macro`.
    stolen: u32,
}

/// Runs the walk; the answer for skipped conditional `c` is
/// `result.bits[c]` ([`EVALUATED`], [`HIT`], [`HIT_EXEMPT`], [`CMDLINE`],
/// [`PREDEF`]).
#[allow(clippy::too_many_lines, reason = "single-pass preprocessor event dispatch")]
pub(crate) fn run(stream: &PpStream, classes: &mut Classes<'_>) -> WalkResult {
    let mut bits: Vec<u8> = vec![0; stream.conds as usize];
    let mut cmdline_macros: HashMap<u32, Vec<u32>> = HashMap::new();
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
                let reads = read_hits(stream, &names, &def_nonro, reads_lo..reads_hi, ev.file);
                let ro_ctx = match ev.ctx {
                    PpCtx::Main => classes.main_ro,
                    PpCtx::Row(i) => classes.row_ro.get(i as usize).copied().unwrap_or(true),
                    PpCtx::Image(_) => !file_nonro,
                    PpCtx::Builtin | PpCtx::Unknown => false,
                };
                let taken = outcome == CondOutcome::Taken;
                let skipped = matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated);
                let Reads { own: acc, own_exempt: acc_exempt, cmdline: acc_cmdline, predef } =
                    step_group(&mut stack, kind, here, taken, ro_ctx, reads);
                if skipped && let Some(slot) = bits.get_mut(cond as usize) {
                    let has_cmd = !acc_cmdline.is_empty();
                    *slot = EVALUATED
                        | if acc { HIT } else { 0 }
                        | if acc_exempt { HIT_EXEMPT } else { 0 }
                        | if has_cmd { CMDLINE } else { 0 }
                        | if predef { PREDEF } else { 0 };
                    if has_cmd {
                        let mut sorted = acc_cmdline;
                        sorted.sort_unstable();
                        sorted.dedup();
                        cmdline_macros.insert(cond, sorted);
                    }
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
                    n.cmdline_undef = false;
                    if !nonro {
                        n.cleared = false;
                        n.epoch = seq;
                    }
                }
            }
            PpEventKind::Undef { name, ended, cmdline } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                if nonro
                    && let Some(e) = ended
                    && (chain_ro.get(e as usize).copied().unwrap_or(true) || n.tainted)
                {
                    n.cleared = true;
                }
                n.tainted = false;
                n.cmdline_undef = cmdline;
                if !nonro {
                    n.epoch = seq;
                }
            }
            PpEventKind::Push { name } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                let saved = Saved {
                    nonro,
                    cleared: n.cleared,
                    tainted: n.tainted,
                    cmdline_undef: n.cmdline_undef,
                    epoch: n.epoch,
                };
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
    WalkResult { bits, cmdline_macros }
}

/// What the reads of a conditional (and, accumulated, of its earlier
/// branches) touched.
struct Reads {
    /// An owned or influenced definition, or a cleared name, was read.
    own: bool,
    /// The same, with the definitions of the conditional's own file exempt.
    own_exempt: bool,
    /// The distinct command-line macro name indices read (empty when none).
    cmdline: Vec<u32>,
    /// A compiler predefine was read.
    predef: bool,
}

/// Whether the reads `range` of a conditional in `file` hit: once over
/// every read, once with the definitions of `file` exempt, the distinct
/// command-line macro name indices read (empty when none), and whether
/// one bound a compiler predefine.
fn read_hits(
    stream: &PpStream,
    names: &[Name],
    def_nonro: &[bool],
    range: std::ops::Range<u32>,
    file: Option<FileId>,
) -> Reads {
    let mut own = false;
    let mut own_exempt = false;
    let mut cmdline = Vec::new();
    let mut predef = false;
    let reads = stream.reads.get(range.start as usize..range.end as usize).unwrap_or(&[]);
    for r in reads {
        let Some(n) = names.get(r.name as usize) else { continue };
        let (hit, exempt_hit, is_cmdline) = match r.def {
            Some(d) => {
                let d = d as usize;
                let owned_def = def_nonro.get(d).copied().unwrap_or(true);
                let def = stream.defs.get(d);
                let own_file = def.is_some_and(|x| x.file.is_some() && x.file == file);
                let is_cmd = def.is_some_and(|x| x.cmdline);
                predef |= def.is_some_and(|x| x.predefined);
                (owned_def || n.tainted, n.tainted || (owned_def && !own_file), is_cmd)
            }
            None => (n.cleared, n.cleared, n.cmdline_undef),
        };
        own |= hit;
        own_exempt |= exempt_hit;
        if is_cmdline && !cmdline.contains(&r.name) {
            cmdline.push(r.name);
        }
    }
    Reads { own, own_exempt, cmdline, predef }
}

/// Steps the conditional stack for a conditional of `kind` (its group
/// `taken`, in a read-only context `ro_ctx`) whose own `reads` are given;
/// `here` is the influence before it. Returns what the conditional and its
/// earlier branches read.
fn step_group(
    stack: &mut Vec<Frame>,
    kind: CondKind,
    here: bool,
    taken: bool,
    ro_ctx: bool,
    reads: Reads,
) -> Reads {
    let Reads { own, own_exempt, cmdline, predef } = reads;
    if kind.is_opener() {
        let ret_cmd = cmdline.clone();
        stack.push(Frame::Group {
            outer: here,
            infl: here || (taken && ro_ctx && own),
            ro: ro_ctx,
            acc: own,
            acc_exempt: own_exempt,
            acc_cmdline: cmdline,
            acc_predef: predef,
        });
        Reads { own, own_exempt, cmdline: ret_cmd, predef }
    } else if kind == CondKind::Endif {
        if matches!(stack.last(), Some(Frame::Group { .. })) {
            stack.pop();
        }
        Reads { own, own_exempt, cmdline, predef }
    } else if let Some(Frame::Group { outer, infl, ro, acc, acc_exempt, acc_cmdline, acc_predef }) =
        stack.last_mut()
    {
        *acc |= own;
        *acc_exempt |= own_exempt;
        *acc_predef |= predef;
        for m in cmdline {
            if !acc_cmdline.contains(&m) {
                acc_cmdline.push(m);
            }
        }
        *infl = *outer || (taken && *ro && *acc);
        Reads {
            own: *acc,
            own_exempt: *acc_exempt,
            cmdline: acc_cmdline.clone(),
            predef: *acc_predef,
        }
    } else {
        Reads { own, own_exempt, cmdline, predef }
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
                self.cmdline_undef = false;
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
            self.cmdline_undef = s.cmdline_undef;
        } else {
            self.cleared = true;
            self.tainted = restored;
            self.cmdline_undef = false;
        }
        if !nonro {
            self.epoch = seq;
        }
    }
}
