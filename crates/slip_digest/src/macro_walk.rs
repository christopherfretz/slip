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
//!   read a command-line `-D` definition (`PpDef::cmdline`), a name left
//!   undefined by a command-line `-U` that ended a definition (N-F1), or a
//!   derived `#define`/`#undef`/`push_macro`/`pop_macro` made inside an
//!   open taken group in a read-only context whose `acc_cmdline` is
//!   non-empty (SF-F1; propagating like `infl`, including through entered
//!   inclusions; plus per-name `shift_cmd` stack-shift provenance for
//!   `push_macro`/`pop_macro`, WA-g1), recording the distinct root
//!   command-line macro name indices in [`WalkResult::cmdline_macros`].
//!
//! The result is, for every skipped conditional (`NotTaken`,
//! `NotEvaluated`), whether it or an earlier branch of its conditional
//! read an owned or influenced macro: once over every read, and once
//! with the definitions of the conditional's own file exempt (WP-180
//! fix round 2's `reads_earlier_self` exemption), plus [`CMDLINE`] when
//! it or an earlier branch read a command-line `-D` or `-U` macro.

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
    /// An instance entered; `infl` is the influence and `cmd` is the
    /// command-line provenance it was entered under.
    Inst { infl: bool, cmd: Vec<u32> },
    /// An open conditional.
    Group {
        /// The influence outside it.
        outer: bool,
        /// The influence inside its current group.
        infl: bool,
        /// The command-line provenance outside it (sorted distinct name ids).
        outer_cmd: Vec<u32>,
        /// The command-line provenance inside its current group (sorted distinct name ids).
        cmd: Vec<u32>,
        /// Its conditional lies in a read-only context.
        ro: bool,
        /// Some branch so far read an owned or influenced macro.
        acc: bool,
        /// The same, with the own file's definitions exempt.
        acc_exempt: bool,
        /// Distinct command-line macro name indices read by any branch so far.
        acc_cmdline: Vec<u32>,
    },
}

/// The state of a name saved by `push_macro`.
#[derive(Clone)]
struct Saved {
    nonro: bool,
    cleared: bool,
    tainted: bool,
    cmdline_undef: Vec<u32>,
    cmdline_tainted: Vec<u32>,
    /// Command-line provenance active when this `push_macro` ran.
    push_cmd: Vec<u32>,
    epoch: u32,
}

/// Per-name state.
#[derive(Clone, Default)]
struct Name {
    cleared: bool,
    tainted: bool,
    /// Root command-line macro names that caused this name to be undefined
    /// here (from `-U` ending a definition, or `#undef`/`pop_macro` under
    /// command-line provenance; sorted distinct).
    cmdline_undef: Vec<u32>,
    /// Root command-line macro names that caused this name's current binding
    /// to depend on command-line flags via `push_macro`/`pop_macro` under
    /// command-line provenance (sorted distinct).
    cmdline_tainted: Vec<u32>,
    /// Index of the last clean read-only directive of the name (+1).
    epoch: u32,
    pushed: Vec<Saved>,
    /// Clean read-only pushes popped by a non-read-only `pop_macro`.
    stolen: u32,
    /// Root command-line macro names that shifted this name's `push_macro`/
    /// `pop_macro` stack (`push_macro` or `pop_macro` made under command-line
    /// provenance; sorted distinct; WP-180 limit (iii) WA-g1). Merged into
    /// every later `pop_macro` of this name.
    shift_cmd: Vec<u32>,
}

/// Inserts every element of `src` into sorted, deduplicated `dst`.
fn merge_sorted(dst: &mut Vec<u32>, src: &[u32]) {
    for &x in src {
        if let Err(pos) = dst.binary_search(&x) {
            dst.insert(pos, x);
        }
    }
}

/// Command-line provenance active at the top of the conditional stack.
fn cur_cmd(stack: &[Frame]) -> &[u32] {
    match stack.last() {
        Some(Frame::Inst { cmd, .. } | Frame::Group { cmd, .. }) => cmd.as_slice(),
        None => &[],
    }
}

/// Runs the walk; the answer for skipped conditional `c` is
/// `result.bits[c]` ([`EVALUATED`], [`HIT`], [`HIT_EXEMPT`], [`CMDLINE`]).
#[allow(clippy::too_many_lines, reason = "single-pass preprocessor event dispatch")]
pub(crate) fn run(stream: &PpStream, classes: &mut Classes<'_>) -> WalkResult {
    let mut bits: Vec<u8> = vec![0; stream.conds as usize];
    let mut cmdline_macros: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut def_nonro: Vec<bool> = vec![false; stream.defs.len()];
    // Command-line provenance per definition: a `-D` definition starts with
    // its own name; a `#define` inside a cmdline-influenced taken group
    // records those inherited names (SF-F1).
    let mut def_cmdline: Vec<Vec<u32>> =
        stream.defs.iter().map(|d| if d.cmdline { vec![d.name] } else { Vec::new() }).collect();
    // A definition never seen made (command line, predefines, builtin,
    // restored) is read-only: its chain holds a read-only definition.
    let mut chain_ro: Vec<bool> = vec![true; stream.defs.len()];
    let mut names: Vec<Name> = vec![Name::default(); stream.names as usize];
    let mut stack: Vec<Frame> = Vec::new();
    let infl = |stack: &[Frame]| match stack.last() {
        Some(Frame::Inst { infl, .. } | Frame::Group { infl, .. }) => *infl,
        None => false,
    };

    for (seq, ev) in stream.events.iter().enumerate() {
        let seq = seq as u32 + 1;
        let file_nonro = ev.file.is_some_and(|f| (classes.file_nonro)(f));
        let here = infl(&stack);
        let nonro = file_nonro || here;
        match ev.kind {
            PpEventKind::Enter => {
                let cmd = cur_cmd(&stack).to_vec();
                stack.push(Frame::Inst { infl: here, cmd });
            }
            PpEventKind::Leave => {
                while let Some(f) = stack.pop() {
                    if matches!(f, Frame::Inst { .. }) {
                        break;
                    }
                }
            }
            PpEventKind::Cond { cond, kind, outcome, reads_lo, reads_hi } => {
                let (own, own_exempt, cmdline) = read_hits(
                    stream,
                    &names,
                    &def_nonro,
                    &def_cmdline,
                    reads_lo..reads_hi,
                    ev.file,
                );
                let ro_ctx = match ev.ctx {
                    PpCtx::Main => classes.main_ro,
                    PpCtx::Row(i) => classes.row_ro.get(i as usize).copied().unwrap_or(true),
                    PpCtx::Image(_) => !file_nonro,
                    PpCtx::Builtin | PpCtx::Unknown => false,
                };
                let taken = outcome == CondOutcome::Taken;
                let skipped = matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated);
                let here_cmd = cur_cmd(&stack).to_vec();
                let (acc, acc_exempt, acc_cmdline) = step_group(
                    &mut stack,
                    kind,
                    here,
                    &here_cmd,
                    taken,
                    ro_ctx,
                    (own, own_exempt),
                    cmdline,
                );
                if skipped && let Some(slot) = bits.get_mut(cond as usize) {
                    let has_cmd = !acc_cmdline.is_empty();
                    *slot = EVALUATED
                        | if acc { HIT } else { 0 }
                        | if acc_exempt { HIT_EXEMPT } else { 0 }
                        | if has_cmd { CMDLINE } else { 0 };
                    if has_cmd {
                        cmdline_macros.insert(cond, acc_cmdline);
                    }
                }
            }
            PpEventKind::Define { def } => {
                let d = def as usize;
                let Some(pd) = stream.defs.get(d) else { continue };
                if let Some(x) = def_nonro.get_mut(d) {
                    *x = nonro;
                }
                let here_cmd = cur_cmd(&stack);
                if !here_cmd.is_empty()
                    && let Some(x) = def_cmdline.get_mut(d)
                {
                    merge_sorted(x, here_cmd);
                }
                let prev_ro =
                    pd.prev.is_some_and(|p| chain_ro.get(p as usize).copied().unwrap_or(true));
                if let Some(x) = chain_ro.get_mut(d) {
                    *x = !nonro || prev_ro;
                }
                if let Some(n) = names.get_mut(pd.name as usize) {
                    n.tainted = false;
                    n.cmdline_tainted.clear();
                    n.cmdline_undef.clear();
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
                n.cmdline_tainted.clear();
                let here_cmd = cur_cmd(&stack);
                if cmdline {
                    // N-F1 (f11): `-U` sets cmdline_undef only when it ended a
                    // definition (e.g. a predefine or an earlier `-D`).
                    if ended.is_some() {
                        n.cmdline_undef.clear();
                        n.cmdline_undef.push(name);
                    }
                } else if !here_cmd.is_empty() {
                    // SF-F1: `#undef` inside a cmdline-influenced taken group.
                    if let Some(e) = ended {
                        merge_sorted(&mut n.cmdline_undef, here_cmd);
                        if let Some(ec) = def_cmdline.get(e as usize) {
                            merge_sorted(&mut n.cmdline_undef, ec);
                        }
                    }
                } else {
                    n.cmdline_undef.clear();
                }
                if !nonro {
                    n.epoch = seq;
                }
            }
            PpEventKind::Push { name } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                let push_cmd = cur_cmd(&stack);
                if !push_cmd.is_empty() {
                    merge_sorted(&mut n.shift_cmd, push_cmd);
                }
                let saved = Saved {
                    nonro,
                    cleared: n.cleared,
                    tainted: n.tainted,
                    cmdline_undef: n.cmdline_undef.clone(),
                    cmdline_tainted: n.cmdline_tainted.clone(),
                    push_cmd: push_cmd.to_vec(),
                    epoch: n.epoch,
                };
                n.pushed.push(saved);
                if !nonro {
                    n.epoch = seq;
                }
            }
            PpEventKind::Pop { name, restored, matched } => {
                if let Some(n) = names.get_mut(name as usize) {
                    let here_cmd = cur_cmd(&stack);
                    n.pop(nonro, restored.is_some(), matched, seq, here_cmd);
                }
            }
        }
    }
    WalkResult { bits, cmdline_macros }
}

/// Whether the reads `range` of a conditional in `file` hit: once over
/// every read, once with the definitions of `file` exempt, and the sorted
/// distinct root command-line macro name indices read (empty when none).
fn read_hits(
    stream: &PpStream,
    names: &[Name],
    def_nonro: &[bool],
    def_cmdline: &[Vec<u32>],
    range: std::ops::Range<u32>,
    file: Option<FileId>,
) -> (bool, bool, Vec<u32>) {
    let mut own = false;
    let mut own_exempt = false;
    let mut cmdline = Vec::new();
    let reads = stream.reads.get(range.start as usize..range.end as usize).unwrap_or(&[]);
    for r in reads {
        let Some(n) = names.get(r.name as usize) else { continue };
        let (hit, exempt_hit) = if let Some(d) = r.def {
            let d = d as usize;
            let owned_def = def_nonro.get(d).copied().unwrap_or(true);
            let def = stream.defs.get(d);
            let own_file = def.is_some_and(|x| x.file.is_some() && x.file == file);
            if let Some(dc) = def_cmdline.get(d) {
                merge_sorted(&mut cmdline, dc);
            }
            if !n.cmdline_tainted.is_empty() {
                merge_sorted(&mut cmdline, &n.cmdline_tainted);
            }
            (owned_def || n.tainted, n.tainted || (owned_def && !own_file))
        } else {
            if !n.cmdline_undef.is_empty() {
                merge_sorted(&mut cmdline, &n.cmdline_undef);
            }
            (n.cleared, n.cleared)
        };
        own |= hit;
        own_exempt |= exempt_hit;
    }
    (own, own_exempt, cmdline)
}

/// Steps the conditional stack for a conditional of `kind` (its group
/// `taken`, in a read-only context `ro_ctx`) whose reads hit `own` (and
/// with the own file exempt) and read `cmdline` command-line macros;
/// `here` and `here_cmd` are the influence and command-line provenance
/// before it. Returns the hits and sorted distinct command-line macro
/// names of the conditional and its earlier branches.
#[allow(clippy::too_many_arguments, reason = "conditional stack transition inputs")]
fn step_group(
    stack: &mut Vec<Frame>,
    kind: CondKind,
    here: bool,
    here_cmd: &[u32],
    taken: bool,
    ro_ctx: bool,
    (own, own_exempt): (bool, bool),
    cmdline: Vec<u32>,
) -> (bool, bool, Vec<u32>) {
    if kind.is_opener() {
        let ret_cmd = cmdline.clone();
        let mut inner_cmd = here_cmd.to_vec();
        if taken && ro_ctx && !cmdline.is_empty() {
            merge_sorted(&mut inner_cmd, &cmdline);
        }
        stack.push(Frame::Group {
            outer: here,
            infl: here || (taken && ro_ctx && own),
            outer_cmd: here_cmd.to_vec(),
            cmd: inner_cmd,
            ro: ro_ctx,
            acc: own,
            acc_exempt: own_exempt,
            acc_cmdline: cmdline,
        });
        (own, own_exempt, ret_cmd)
    } else if kind == CondKind::Endif {
        if matches!(stack.last(), Some(Frame::Group { .. })) {
            stack.pop();
        }
        (own, own_exempt, cmdline)
    } else if let Some(Frame::Group {
        outer,
        infl,
        outer_cmd,
        cmd,
        ro,
        acc,
        acc_exempt,
        acc_cmdline,
    }) = stack.last_mut()
    {
        *acc |= own;
        *acc_exempt |= own_exempt;
        merge_sorted(acc_cmdline, &cmdline);
        *infl = *outer || (taken && *ro && *acc);
        cmd.clear();
        cmd.extend_from_slice(outer_cmd);
        if taken && *ro && !acc_cmdline.is_empty() {
            merge_sorted(cmd, acc_cmdline);
        }
        (*acc, *acc_exempt, acc_cmdline.clone())
    } else {
        (own, own_exempt, cmdline)
    }
}

impl Name {
    /// A `pop_macro` of the name (`restored`: it restored a definition;
    /// `matched`: something was pushed), made non-read-only or not, at
    /// stream position `seq`, under command-line provenance `here_cmd`.
    fn pop(&mut self, nonro: bool, restored: bool, matched: bool, seq: u32, here_cmd: &[u32]) {
        if !here_cmd.is_empty() {
            merge_sorted(&mut self.shift_cmd, here_cmd);
        }
        if !matched {
            // Nothing was pushed here; the dependency's build may still
            // hold a read-only push an owned pop took, or a push shifted
            // by an earlier command-line-dependent push/pop.
            if !nonro && self.stolen > 0 {
                self.stolen -= 1;
                self.tainted = true;
                self.cleared = true;
                self.cmdline_undef.clear();
                self.cmdline_tainted.clear();
            } else if !self.shift_cmd.is_empty() {
                merge_sorted(&mut self.cmdline_tainted, &self.shift_cmd);
                merge_sorted(&mut self.cmdline_undef, &self.shift_cmd);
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
            if s.push_cmd.is_empty() && here_cmd.is_empty() && self.shift_cmd.is_empty() {
                self.cmdline_undef = s.cmdline_undef;
                self.cmdline_tainted = s.cmdline_tainted;
            } else if restored {
                self.cmdline_undef.clear();
                self.cmdline_tainted = s.cmdline_tainted;
                merge_sorted(&mut self.cmdline_tainted, &s.push_cmd);
                merge_sorted(&mut self.cmdline_tainted, here_cmd);
                merge_sorted(&mut self.cmdline_tainted, &self.shift_cmd);
            } else {
                self.cmdline_tainted.clear();
                self.cmdline_undef = s.cmdline_undef;
                merge_sorted(&mut self.cmdline_undef, &s.push_cmd);
                merge_sorted(&mut self.cmdline_undef, here_cmd);
                merge_sorted(&mut self.cmdline_undef, &self.shift_cmd);
            }
        } else {
            self.cleared = true;
            self.tainted = restored;
            self.cmdline_undef.clear();
            self.cmdline_tainted.clear();
        }
        if !nonro {
            self.epoch = seq;
        }
    }
}
