//! The influence of owned macros through read-only directives
//! (`spec/verify.md` §2.1 rule (2), WP-180 fix round 3, WA-C1 and WA-C2;
//! design 180r) and command-line macro reads of skipped read-only groups
//! (WP-180 limit (iii)).
//!
//! One pass over [`PpStream`] (the translation unit's conditionals, the
//! macro events of every name a condition reads and, when a condition
//! expands it, every `__COUNTER__` expansion, in preprocessing order) with
//! one conditional stack. Inclusions nest inside groups, so one stack
//! covers the include chain.
//!
//! - Every directive has a **class** (design 180r §1): **owned** (its file
//!   is not read-only by path), **influenced** (not owned, and made while
//!   an open taken group whose conditional lies in a read-only context
//!   read an owned or influenced definition, or read an undefined name
//!   that is a hit; every directive inside an inclusion entered under such
//!   a group is influenced), or **clean**. A clean directive also has
//!   `cmd`, the command-line provenance of the open groups. Until Kiln
//!   records the reads of `push_macro`/`pop_macro` (WP-3894), one run by
//!   `_Pragma` (interim (A)) or whose `#pragma` operand was
//!   macro-expanded (interim (B)) in a read-only context is influenced.
//! - Per name, `cleared` (the ruling's `cleared_by_owned`) is set when an
//!   owned or influenced `#undef` ends a read-only, command-line or
//!   predefined definition (or one in the chain of redefinitions it
//!   ended), or when a `pop_macro` is unfaithful, and cleared only when a
//!   clean `#define` re-establishes the name or a faithful `pop_macro`
//!   restores a state where it was clear. A read-only `#undef` does not
//!   clear it. A test of an undefined name is a hit iff it is set.
//! - Rule (d′) for a `pop_macro` `p` and the `push_macro` `q` Kiln says it
//!   undid ([`PpEventKind::Pop::push`]; the walk never pairs them itself):
//!   (1) an *owned bracket* (`q` and `p` owned, and every directive of the
//!   name between them owned) restores what `q` saved; (2) a *clean pair*
//!   (`q` and `p` clean, and no unfaithful `pop_macro` of the name after
//!   `q`) restores it, joined with the command-line provenance of `q`, `p`
//!   and every clean stack event of the name between them; (3) anything
//!   else is unfaithful: the dependency's build may have matched another
//!   push, so the binding is `tainted` (a read of it is a hit), `cleared`
//!   is set, and the pop is the name's latest unfaithful pop. A
//!   `pop_macro` with nothing pushed, not owned, after an unfaithful pop
//!   of the name is unfaithful too.
//! - A `__COUNTER__` read by a condition is a hit when an earlier
//!   `__COUNTER__` expansion was owned or influenced (one produced by an
//!   owned or influenced definition included), and takes the command-line
//!   provenance of every earlier one (design 180r §1).
//! - For WP-180 limit (iii) option (c), the same pass also tracks whether
//!   a skipped conditional (or an earlier branch of the same conditional)
//!   read a command-line `-D` definition (`PpDef::cmdline`), a name left
//!   undefined by a command-line `-U` that ended a definition (N-F1), or a
//!   derived `#define`/`#undef`/`push_macro`/`pop_macro` made inside an
//!   open taken group in a read-only context whose `acc_cmdline` is
//!   non-empty (SF-F1; propagating like `infl`, including through entered
//!   inclusions; and through rule (d′)'s joins for the stack), recording
//!   the distinct root command-line macro name indices in
//!   [`WalkResult::cmdline_macros`]; and, for limit (iii)'s predefine
//!   channel (WP-216 round 3), whether it or an earlier branch read a
//!   compiler predefine (`PpDef::predefined`, Kiln's
//!   `DefSource::Predefined`; a direct read only: a definition derived
//!   from a predefine in a taken group does not carry it).
//!
//! The result is, for every skipped conditional (`NotTaken`,
//! `NotEvaluated`), whether it or an earlier branch of its conditional
//! read an owned or influenced macro: once over every read, and once
//! with the definitions of the conditional's own file exempt (WP-180
//! fix round 2's `reads_earlier_self` exemption), plus [`CMDLINE`] when
//! it or an earlier branch read a command-line `-D` or `-U` macro, and
//! [`PREDEF`] when it or an earlier branch read a compiler predefine.

use std::collections::HashMap;

use slip_kiln::inclusions::{PpCtx, PpEventKind, PpStream, StackVia};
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
        /// Some branch so far read a compiler predefine.
        acc_predef: bool,
    },
}

/// The class of a directive (design 180r §1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// Its file is not read-only by path.
    Owned,
    /// Not owned, and made under an influenced group (or, for a stack
    /// event in a read-only context, run by `_Pragma` or with a
    /// macro-expanded operand: interims (A) and (B)).
    Influenced,
    /// Neither: present in the dependency's build as it is here.
    Clean,
}

/// What a `push_macro` saved, keyed by its index in Kiln's
/// `stack_events()`.
struct Saved {
    class: Class,
    /// Its stream position.
    seq: u32,
    cleared: bool,
    tainted: bool,
    cmdline_undef: Vec<u32>,
    cmdline_tainted: Vec<u32>,
    /// Its command-line provenance (`cmd(q)`; clean pushes only).
    cmd: Vec<u32>,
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
    /// The stream position of the latest directive of the name that is not
    /// owned (0: none).
    last_not_owned: u32,
    /// `L(N)`: the `stack_events()` index of the latest unfaithful
    /// `pop_macro` of the name.
    unfaithful: Option<u32>,
    /// `marks(N)`: the `stack_events()` index and command-line provenance
    /// of every clean stack event of the name made under some.
    marks: Vec<(u32, Vec<u32>)>,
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

/// The `__COUNTER__` state: whether an owned or influenced expansion came
/// before, and the command-line provenance of the clean ones.
#[derive(Default)]
struct Counter {
    hit: bool,
    cmd: Vec<u32>,
}

/// Runs the walk; the answer for skipped conditional `c` is
/// `result.bits[c]` ([`EVALUATED`], [`HIT`], [`HIT_EXEMPT`], [`CMDLINE`],
/// [`PREDEF`]).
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
    let mut saved: HashMap<u32, Saved> = HashMap::new();
    let mut counter = Counter::default();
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
        let ro_ctx = match ev.ctx {
            PpCtx::Main => classes.main_ro,
            PpCtx::Row(i) => classes.row_ro.get(i as usize).copied().unwrap_or(true),
            PpCtx::Image(_) => !file_nonro,
            PpCtx::Builtin | PpCtx::Unknown => false,
        };
        let class = if file_nonro {
            Class::Owned
        } else if here {
            Class::Influenced
        } else {
            Class::Clean
        };
        // Interims (A) and (B) of design 180r §4: the reads of a stack
        // event are not recorded yet (Kiln WP-3894).
        let stack_class = |via: StackVia| {
            if class == Class::Clean && ro_ctx && (via.pragma || via.operand_macro) {
                Class::Influenced
            } else {
                class
            }
        };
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
                let reads = read_hits(
                    stream,
                    &names,
                    &def_nonro,
                    &def_cmdline,
                    &counter,
                    reads_lo..reads_hi,
                    ev.file,
                );
                let taken = outcome == CondOutcome::Taken;
                let skipped = matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated);
                let here_cmd = cur_cmd(&stack).to_vec();
                let Reads { own: acc, own_exempt: acc_exempt, cmdline: acc_cmdline, predef } =
                    step_group(&mut stack, kind, here, &here_cmd, taken, ro_ctx, reads);
                if skipped && let Some(slot) = bits.get_mut(cond as usize) {
                    let has_cmd = !acc_cmdline.is_empty();
                    *slot = EVALUATED
                        | if acc { HIT } else { 0 }
                        | if acc_exempt { HIT_EXEMPT } else { 0 }
                        | if has_cmd { CMDLINE } else { 0 }
                        | if predef { PREDEF } else { 0 };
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
                    if class == Class::Clean {
                        n.cleared = false;
                    }
                    if class != Class::Owned {
                        n.last_not_owned = seq;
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
                if class != Class::Owned {
                    n.last_not_owned = seq;
                }
            }
            PpEventKind::Push { name, ix, via } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                let class = stack_class(via);
                let cmd = if class == Class::Clean { cur_cmd(&stack).to_vec() } else { Vec::new() };
                if !cmd.is_empty() {
                    n.marks.push((ix, cmd.clone()));
                }
                saved.insert(
                    ix,
                    Saved {
                        class,
                        seq,
                        cleared: n.cleared,
                        tainted: n.tainted,
                        cmdline_undef: n.cmdline_undef.clone(),
                        cmdline_tainted: n.cmdline_tainted.clone(),
                        cmd,
                    },
                );
                if class != Class::Owned {
                    n.last_not_owned = seq;
                }
            }
            PpEventKind::Pop { name, ix, restored, push, via } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                let class = stack_class(via);
                let cmd = if class == Class::Clean { cur_cmd(&stack) } else { &[] };
                let q = push.and_then(|q| saved.remove(&q).map(|s| (q, s)));
                n.pop(class, ix, q, restored.is_some(), cmd);
                if !cmd.is_empty() {
                    n.marks.push((ix, cmd.to_vec()));
                }
                if class != Class::Owned {
                    n.last_not_owned = seq;
                }
            }
            PpEventKind::PopUnmatched { name, ix, via } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                let class = stack_class(via);
                if class == Class::Owned {
                    // Absent from the dependency's build, and nothing here.
                    continue;
                }
                let cmd = if class == Class::Clean { cur_cmd(&stack) } else { &[] };
                n.pop_unmatched(ix, cmd);
                if !cmd.is_empty() {
                    n.marks.push((ix, cmd.to_vec()));
                }
                n.last_not_owned = seq;
            }
            PpEventKind::Counter { defs_lo, defs_hi } => {
                let made =
                    stream.counter_defs.get(defs_lo as usize..defs_hi as usize).unwrap_or(&[]);
                let by_owned =
                    made.iter().any(|&d| def_nonro.get(d as usize).copied().unwrap_or(false));
                if class != Class::Clean || by_owned {
                    counter.hit = true;
                } else {
                    merge_sorted(&mut counter.cmd, cur_cmd(&stack));
                    for &d in made {
                        if let Some(dc) = def_cmdline.get(d as usize) {
                            merge_sorted(&mut counter.cmd, dc);
                        }
                    }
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
    /// The sorted distinct root command-line macro name indices read
    /// (empty when none).
    cmdline: Vec<u32>,
    /// A compiler predefine was read.
    predef: bool,
}

/// Whether the reads `range` of a conditional in `file` hit: once over
/// every read, once with the definitions of `file` exempt, the sorted
/// distinct root command-line macro name indices read (empty when none),
/// and whether one bound a compiler predefine.
/// A `__COUNTER__` read hits iff `counter` says an earlier expansion was
/// owned or influenced, and takes its command-line provenance.
fn read_hits(
    stream: &PpStream,
    names: &[Name],
    def_nonro: &[bool],
    def_cmdline: &[Vec<u32>],
    counter: &Counter,
    range: std::ops::Range<u32>,
    file: Option<FileId>,
) -> Reads {
    let mut own = false;
    let mut own_exempt = false;
    let mut cmdline = Vec::new();
    let mut predef = false;
    let reads = stream.reads.get(range.start as usize..range.end as usize).unwrap_or(&[]);
    for r in reads {
        if r.counter {
            own |= counter.hit;
            own_exempt |= counter.hit;
            merge_sorted(&mut cmdline, &counter.cmd);
        }
        let Some(n) = names.get(r.name as usize) else { continue };
        let (hit, exempt_hit) = if let Some(d) = r.def {
            let d = d as usize;
            let owned_def = def_nonro.get(d).copied().unwrap_or(true);
            let def = stream.defs.get(d);
            let own_file = def.is_some_and(|x| x.file.is_some() && x.file == file);
            predef |= def.is_some_and(|x| x.predefined);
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
    Reads { own, own_exempt, cmdline, predef }
}

/// Steps the conditional stack for a conditional of `kind` (its group
/// `taken`, in a read-only context `ro_ctx`) whose own `reads` are given;
/// `here` and `here_cmd` are the influence and command-line provenance
/// before it. Returns what the conditional and its earlier branches read.
fn step_group(
    stack: &mut Vec<Frame>,
    kind: CondKind,
    here: bool,
    here_cmd: &[u32],
    taken: bool,
    ro_ctx: bool,
    reads: Reads,
) -> Reads {
    let Reads { own, own_exempt, cmdline, predef } = reads;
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
            acc_predef: predef,
        });
        Reads { own, own_exempt, cmdline: ret_cmd, predef }
    } else if kind == CondKind::Endif {
        if matches!(stack.last(), Some(Frame::Group { .. })) {
            stack.pop();
        }
        Reads { own, own_exempt, cmdline, predef }
    } else if let Some(Frame::Group {
        outer,
        infl,
        outer_cmd,
        cmd,
        ro,
        acc,
        acc_exempt,
        acc_cmdline,
        acc_predef,
    }) = stack.last_mut()
    {
        *acc |= own;
        *acc_exempt |= own_exempt;
        *acc_predef |= predef;
        merge_sorted(acc_cmdline, &cmdline);
        *infl = *outer || (taken && *ro && *acc);
        cmd.clear();
        cmd.extend_from_slice(outer_cmd);
        if taken && *ro && !acc_cmdline.is_empty() {
            merge_sorted(cmd, acc_cmdline);
        }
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
    /// Rule (d′) of design 180r §1 for the `pop_macro` `ix` of class
    /// `class` (`restored`: it restored a definition; `cmd`: its own
    /// command-line provenance), whose `push_macro` per Kiln is `q` (its
    /// index and what it saved; `None`: pushed before recording).
    fn pop(&mut self, class: Class, ix: u32, q: Option<(u32, Saved)>, restored: bool, cmd: &[u32]) {
        match q {
            // (1) An owned bracket: the dependency's build has none of it.
            Some((_, s))
                if s.class == Class::Owned
                    && class == Class::Owned
                    && self.last_not_owned < s.seq =>
            {
                self.cleared = s.cleared;
                self.tainted = s.tainted;
                self.cmdline_undef = s.cmdline_undef;
                self.cmdline_tainted = s.cmdline_tainted;
            }
            // (2) A clean pair with no unfaithful pop inside.
            Some((qix, s))
                if s.class == Class::Clean
                    && class == Class::Clean
                    && self.unfaithful.is_none_or(|l| l < qix) =>
            {
                let mut join = s.cmd;
                merge_sorted(&mut join, cmd);
                for (mix, mcmd) in &self.marks {
                    if qix < *mix && *mix < ix {
                        merge_sorted(&mut join, mcmd);
                    }
                }
                self.cleared = s.cleared;
                self.tainted = s.tainted;
                if join.is_empty() {
                    self.cmdline_undef = s.cmdline_undef;
                    self.cmdline_tainted = s.cmdline_tainted;
                } else if restored {
                    self.cmdline_undef.clear();
                    self.cmdline_tainted = s.cmdline_tainted;
                    merge_sorted(&mut self.cmdline_tainted, &join);
                } else {
                    self.cmdline_tainted.clear();
                    self.cmdline_undef = s.cmdline_undef;
                    merge_sorted(&mut self.cmdline_undef, &join);
                }
            }
            // (3) Unfaithful: the dependency's build may have matched
            // another push.
            _ => self.mark_unfaithful(restored, ix),
        }
    }

    /// A `pop_macro` `ix` with nothing pushed, not owned, under
    /// command-line provenance `cmd`. Nothing changed here; after an
    /// unfaithful pop of the name, the dependency's build may still hold
    /// a push it pops, so it is unfaithful, and the binding kept here (if
    /// any) is tainted. Otherwise a stack shifted under command-line
    /// provenance may hold one in another build: the provenance of every
    /// such event joins the name's.
    fn pop_unmatched(&mut self, ix: u32, cmd: &[u32]) {
        if self.unfaithful.is_some() {
            self.mark_unfaithful(true, ix);
        } else if !self.marks.is_empty() {
            let mut join = cmd.to_vec();
            for (_, mcmd) in &self.marks {
                merge_sorted(&mut join, mcmd);
            }
            merge_sorted(&mut self.cmdline_tainted, &join);
            merge_sorted(&mut self.cmdline_undef, &join);
        }
    }

    /// Rule (d′) 3: a read of the binding (`tainted`, when one is current)
    /// or a test of the undefined name (`cleared`) is a hit, and `ix` is
    /// the name's latest unfaithful pop.
    fn mark_unfaithful(&mut self, tainted: bool, ix: u32) {
        self.cleared = true;
        self.tainted = tainted;
        self.cmdline_undef.clear();
        self.cmdline_tainted.clear();
        self.unfaithful = Some(ix);
    }
}
