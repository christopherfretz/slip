//! The influence of owned macros through read-only directives
//! (`spec/verify.md` §2.1 rule (2), WP-180 fix round 3, WA-C1 and WA-C2;
//! designs 180r and 180r3) and command-line macro reads of skipped
//! read-only groups (WP-180 limit (iii)).
//!
//! **The walk holds no model of the macro stack or of the counter**
//! (design 180r3, P1c). Against the class *an event only the dependency's
//! build runs, which changes a judged decision in read-only text*, it
//! refuses on the presence of an ingredient, never on a reconstruction of
//! what that build does: it keeps no stack contents, pairing, depth or
//! order of `push_macro`/`pop_macro`, and no count of `__COUNTER__`.
//! - (d) G1: a name is **evented** when the translation unit has any
//!   `push_macro` or `pop_macro` of it (any file, `#pragma` or `_Pragma`,
//!   matched or not; one pre-pass over [`PpEventKind::Stack`]). Every read
//!   of an evented name by a condition (tested, expanded or left) is a
//!   hit, never exempt for the condition's own file.
//! - (f) G2: a condition's read of Kiln's builtin `__COUNTER__`, `__LINE__`,
//!   `__FILE__`, `__FILE_NAME__`, `__BASE_FILE__` or `__INCLUDE_LEVEL__`
//!   ([`slip_kiln::inclusions::PpRead::state`]) is a hit.
//! - (g) G3: an inclusion directive (not `#embed`) in a read-only context
//!   whose operand was macro-expanded or which is malformed:
//!   [`WalkResult::computed_include`]. Under a declared closed world
//!   ([`Classes::closed_world`]) not one whose operand read only clean
//!   definitions: it is judged as a written one (WP-901,
//!   [`operand_is_clean`]). The record names the definitions the operand
//!   expanded, not the identifiers it left, and no `#define` of a skipped
//!   group: two limits of the closed world (`spec/landed/verify/WP-901.md`).
//! - (h) G4: an inclusion of a read-only file, in any context (owned
//!   included, WP-247), skipped by its guard, whose guard macro is
//!   **disturbed** (`ever`: evented, or ever defined or undefined by an
//!   owned or influenced directive; never cleared):
//!   [`WalkResult::disturbed_guard`]. And (P1c fix round, WA-1; WP-247) an
//!   inclusion of a read-only file, in any context, skipped by
//!   `#pragma once` or an earlier `#import`, when the file is **marked**:
//!   some inclusion of it in the translation unit entered it under
//!   influence (set at the row, [`PpEventKind::Inc`]), or a `#pragma once`
//!   of it took effect under influence (Kiln's `PpRecord::onces()`,
//!   [`PpEventKind::Once`]); a presence bit per file:
//!   [`WalkResult::once_skip`].
//!
//! A hit of (d) or (f) is a hit of rule (2) like any other: it refuses a
//! judged skipped group and makes a taken group in a read-only context
//! influenced. (g) and (h) are decided without positions: (h) reads no
//! context of the skipping directive, since a skip's effect is decided by
//! the file's state, which read-only text set (ledger row 89, narrowed by
//! WP-247 to a `_Pragma("once")` Kiln records at its expansion location).
//!
//! One pass over [`PpStream`] (the translation unit's conditionals and the
//! `#define`s, `#undef`s and stack events of every name a condition reads
//! or a guard skip names, the inclusion rows and the `#pragma once`s that
//! took effect, in preprocessing order) with one conditional
//! stack. Inclusions nest inside groups, so one stack covers the include
//! chain.
//!
//! - Every directive has a **class** (design 180r §1): **owned** (its file
//!   is not read-only by path), **influenced** (not owned, and made while
//!   an open taken group whose conditional lies in a read-only context
//!   read an owned or influenced definition, or read anything that is a
//!   hit; every directive inside an inclusion entered under such a group
//!   is influenced), or **clean**. A clean directive also has `cmd`, the
//!   command-line provenance of the open groups.
//! - Per name, `cleared` (the ruling's `cleared_by_owned`) is set when an
//!   owned or influenced `#undef` ends a read-only, command-line or
//!   predefined definition (or one in the chain of redefinitions it
//!   ended), and cleared only when a clean `#define` re-establishes the
//!   name. A read-only `#undef` does not clear it. A test of an undefined
//!   name is a hit iff it is set.
//! - For WP-180 limit (iii) option (c), the same pass also tracks whether
//!   a skipped conditional (or an earlier branch of the same conditional)
//!   read a command-line `-D` definition (`PpDef::cmdline`), a name left
//!   undefined by a command-line `-U` that ended a definition (N-F1), or a
//!   derived `#define`/`#undef` made inside an open taken group in a
//!   read-only context whose `acc_cmdline` is non-empty (SF-F1;
//!   propagating like `infl`, including through entered inclusions),
//!   recording the distinct root command-line macro name indices in
//!   [`WalkResult::cmdline_macros`]. A group that
//!   reads an evented name or a state builtin is a hit, so it is refused
//!   before it is counted.
//!
//! The result is, for every skipped conditional (`NotTaken`,
//! `NotEvaluated`), whether it or an earlier branch of its conditional
//! read an owned or influenced macro: once over every read, and once
//! with the definitions of the conditional's own file exempt (WP-180
//! fix round 2's `reads_earlier_self` exemption), plus [`CMDLINE`] when
//! it or an earlier branch read a command-line `-D` or `-U` macro; and
//! the first inclusion row of (g) and of (h).

use std::collections::HashMap;

use slip_kiln::inclusions::{PpCtx, PpEventKind, PpInc, PpIncOutcome, PpStream};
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
/// [`PpStream::name_strs`] of the command-line macros read; and the
/// inclusion rows that refuse the translation unit whatever it judges
/// (design 180r3 G3, G4).
pub(crate) struct WalkResult {
    pub bits: Vec<u8>,
    /// Root owned definitions by skipped conditional, including earlier
    /// branches and influence through a taken group.
    pub owned_defs: HashMap<u32, Vec<u32>>,
    /// All refusing inclusion rows and their root owned definitions.
    pub inclusions: Vec<(u32, Vec<u32>)>,
    pub cmdline_macros: HashMap<u32, Vec<u32>>,
    /// Rule (2)(g), G3: the first inclusion row ([`PpStream::incs`]) in a
    /// read-only context whose operand was computed (or is malformed); under
    /// a closed world, one that is not clean ([`operand_is_clean`]).
    pub computed_include: Option<u32>,
    /// Rule (2)(h), G4: the first inclusion row of a read-only file, in any
    /// context, skipped by its guard, whose guard macro is disturbed or not
    /// known.
    pub disturbed_guard: Option<u32>,
    /// Rule (2)(h), extended (P1c fix round, WA-1; WP-247): the first
    /// inclusion row of a read-only file, in any context, skipped by
    /// `#pragma once` or an earlier `#import` (`IncOutcome::SkippedOnce`),
    /// when an inclusion of that file entered it under influence or a
    /// `#pragma once` of it took effect under influence (or the stream
    /// could not be ordered).
    pub once_skip: Option<u32>,
    /// Exact work steps recorded during `macro_walk::run` (WP-235).
    pub work_steps: u64,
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
    /// The run sees every compile of its databases: (g) judges the operand of a computed
    /// inclusion. Otherwise every such inclusion is a hit.
    pub closed_world: bool,
}

/// Root inputs to a directive. Command-line indices name macros, owned
/// indices name exact definitions. Both follow the same taken groups.
#[derive(Clone, Default)]
struct Roots {
    cmdline: Vec<u32>,
    owned: Vec<u32>,
}

impl Roots {
    fn extend(&mut self, other: &Self, work_steps: &mut u64) {
        merge_sorted(&mut self.cmdline, &other.cmdline, work_steps);
        merge_sorted(&mut self.owned, &other.owned, work_steps);
    }
}

/// One frame of the conditional stack.
enum Frame {
    /// An instance entered; `infl` is the influence and `cmd` is the
    /// command-line provenance it was entered under.
    Inst { infl: bool, cmd: Roots },
    /// An open conditional.
    Group {
        /// The influence outside it.
        outer: bool,
        /// The influence inside its current group.
        infl: bool,
        /// The command-line provenance outside it (sorted distinct name ids).
        outer_cmd: Roots,
        /// The command-line provenance inside its current group (sorted distinct name ids).
        cmd: Roots,
        /// Its conditional lies in a read-only context.
        ro: bool,
        /// Some branch so far read an owned or influenced macro.
        acc: bool,
        /// The same, with the own file's definitions exempt.
        acc_exempt: bool,
        /// Distinct command-line macro name indices read by any branch so far.
        acc_cmdline: Roots,
    },
}

/// Per-name state.
#[derive(Clone, Default)]
struct Name {
    /// The name has a `push_macro` or `pop_macro` in the translation unit
    /// (G1; from the pre-pass, before the walk).
    evented: bool,
    cleared: bool,
    /// G4's `ever`: evented, or some `#define` or `#undef` of it was owned
    /// or influenced. Never cleared.
    ever: bool,
    /// Root command-line macro names that caused this name to be undefined
    /// here (from `-U` ending a definition, or `#undef` under command-line
    /// provenance; sorted distinct).
    cmdline_undef: Vec<u32>,
    /// Owned definitions controlling a clearing directive.
    owned_undef: Vec<u32>,
    /// All owned definitions that disturbed this guard.
    disturbed_by: Vec<u32>,
}

/// Inserts every element of `src` into sorted, deduplicated `dst`.
fn merge_sorted(dst: &mut Vec<u32>, src: &[u32], work_steps: &mut u64) {
    for &x in src {
        *work_steps += 1;
        if let Err(pos) = dst.binary_search(&x) {
            dst.insert(pos, x);
        }
    }
}

/// Command-line provenance active at the top of the conditional stack.
fn cur_cmd(stack: &[Frame]) -> &Roots {
    static EMPTY: Roots = Roots { cmdline: Vec::new(), owned: Vec::new() };
    match stack.last() {
        Some(Frame::Inst { cmd, .. } | Frame::Group { cmd, .. }) => cmd,
        None => &EMPTY,
    }
}

/// Whether a directive in instance `ctx`, in file `file` (not read-only by
/// path: `file_nonro`), lies in a read-only context.
fn ro_ctx(classes: &Classes<'_>, ctx: PpCtx, file_nonro: bool) -> bool {
    match ctx {
        PpCtx::Main => classes.main_ro,
        PpCtx::Row(i) => classes.row_ro.get(i as usize).copied().unwrap_or(true),
        PpCtx::Image(_) => !file_nonro,
        PpCtx::Builtin | PpCtx::Unknown => false,
    }
}

/// Runs the walk; the answer for skipped conditional `c` is
/// `result.bits[c]` ([`EVALUATED`], [`HIT`], [`HIT_EXEMPT`], [`CMDLINE`]).
#[allow(clippy::too_many_lines, reason = "single-pass preprocessor event dispatch")]
pub(crate) fn run(stream: &PpStream, classes: &mut Classes<'_>, detail: bool) -> WalkResult {
    let mut owned_defs = HashMap::new();
    let mut bits: Vec<u8> = vec![0; stream.conds as usize];
    let mut cmdline_macros: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut def_nonro: Vec<bool> = vec![false; stream.defs.len()];
    // Command-line provenance per definition: a `-D` definition starts with
    // its own name; a `#define` inside a cmdline-influenced taken group
    // records those inherited names (SF-F1).
    let mut def_cmdline: Vec<Roots> = stream
        .defs
        .iter()
        .map(|d| Roots {
            cmdline: if d.cmdline { vec![d.name] } else { Vec::new() },
            owned: Vec::new(),
        })
        .collect();
    // A definition never seen made (command line, predefines, builtin,
    // restored) is read-only: its chain holds a read-only definition.
    let mut chain_ro: Vec<bool> = vec![true; stream.defs.len()];
    let mut names: Vec<Name> = vec![Name::default(); stream.names as usize];
    let mut work_steps = 0u64;
    // G1's pre-pass: the evented names. Only the name of a stack event is
    // read; never its kind, pairing, order or depth.
    for ev in &stream.events {
        work_steps += 1;
        if let PpEventKind::Stack { name } = ev.kind
            && let Some(n) = names.get_mut(name as usize)
        {
            n.evented = true;
            n.ever = true;
        }
    }
    // WA-1, WP-247: the marked read-only files, which some inclusion
    // entered, or whose `#pragma once` took effect, under influence (a
    // presence bit per file; never cleared, never ordered).
    let mut entered_infl: HashMap<FileId, Vec<u32>> = HashMap::new();
    // Rule (2)(g), WP-901: whether each inclusion directive is influenced. One
    // the stream does not place is taken as influenced.
    let mut inc_infl: Vec<bool> = vec![true; stream.incs.len()];
    let mut stack: Vec<Frame> = Vec::new();
    let infl = |stack: &[Frame]| match stack.last() {
        Some(Frame::Inst { infl, .. } | Frame::Group { infl, .. }) => *infl,
        None => false,
    };

    for ev in &stream.events {
        work_steps += 1;
        let file_nonro = ev.file.is_some_and(|f| (classes.file_nonro)(f));
        let here = infl(&stack);
        let nonro = file_nonro || here;
        let ro_ctx = ro_ctx(classes, ev.ctx, file_nonro);
        match ev.kind {
            PpEventKind::Inc { row } => {
                if let Some(x) = inc_infl.get_mut(row as usize) {
                    *x = here;
                }
                if here
                    && let Some(inc) = stream.incs.get(row as usize)
                    && inc.outcome == PpIncOutcome::Entered
                    && let Some(f) = inc.file
                    && !(classes.file_nonro)(f)
                {
                    merge_sorted(
                        entered_infl.entry(f).or_default(),
                        &cur_cmd(&stack).owned,
                        &mut work_steps,
                    );
                }
            }
            // WP-247 (ledger row 89): a `#pragma once` under influence
            // marks its file, as an influenced entry does.
            PpEventKind::Once => {
                if here
                    && let Some(f) = ev.file
                    && !file_nonro
                {
                    merge_sorted(
                        entered_infl.entry(f).or_default(),
                        &cur_cmd(&stack).owned,
                        &mut work_steps,
                    );
                }
            }
            PpEventKind::Enter => {
                let cmd = cur_cmd(&stack).clone();
                stack.push(Frame::Inst { infl: here, cmd });
            }
            PpEventKind::Leave => {
                while let Some(f) = stack.pop() {
                    work_steps += 1;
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
                    reads_lo..reads_hi,
                    ev.file,
                    &mut work_steps,
                );
                let taken = outcome == CondOutcome::Taken;
                let skipped = matches!(outcome, CondOutcome::NotTaken | CondOutcome::NotEvaluated);
                let here_cmd = cur_cmd(&stack).clone();
                let Reads { own: acc, own_exempt: acc_exempt, cmdline: acc_cmdline } = step_group(
                    &mut stack,
                    kind,
                    here,
                    &here_cmd,
                    taken,
                    ro_ctx,
                    reads,
                    &mut work_steps,
                );
                if skipped && let Some(slot) = bits.get_mut(cond as usize) {
                    let has_cmd = !acc_cmdline.cmdline.is_empty();
                    *slot = EVALUATED
                        | if acc { HIT } else { 0 }
                        | if acc_exempt { HIT_EXEMPT } else { 0 }
                        | if has_cmd { CMDLINE } else { 0 };
                    if has_cmd {
                        cmdline_macros.insert(cond, acc_cmdline.cmdline);
                    }
                    if !acc_cmdline.owned.is_empty() {
                        owned_defs.insert(cond, acc_cmdline.owned);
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
                if let Some(x) = def_cmdline.get_mut(d) {
                    x.extend(here_cmd, &mut work_steps);
                    if detail && file_nonro {
                        merge_sorted(&mut x.owned, &[def], &mut work_steps);
                    }
                }
                let prev_ro =
                    pd.prev.is_some_and(|p| chain_ro.get(p as usize).copied().unwrap_or(true));
                if let Some(x) = chain_ro.get_mut(d) {
                    *x = !nonro || prev_ro;
                }
                if let Some(n) = names.get_mut(pd.name as usize) {
                    n.cmdline_undef.clear();
                    if nonro {
                        n.ever = true;
                        merge_sorted(&mut n.disturbed_by, &def_cmdline[d].owned, &mut work_steps);
                    } else {
                        n.owned_undef.clear();
                        n.cleared = false;
                    }
                }
            }
            PpEventKind::Undef { name, ended, cmdline } => {
                let Some(n) = names.get_mut(name as usize) else { continue };
                if nonro {
                    n.ever = true;
                    let roots = &cur_cmd(&stack).owned;
                    merge_sorted(&mut n.disturbed_by, roots, &mut work_steps);
                    if let Some(e) = ended
                        && chain_ro.get(e as usize).copied().unwrap_or(true)
                    {
                        n.cleared = true;
                        merge_sorted(&mut n.owned_undef, roots, &mut work_steps);
                    }
                }
                let here_cmd = cur_cmd(&stack);
                if cmdline {
                    // N-F1 (f11): `-U` sets cmdline_undef only when it ended a
                    // definition (e.g. a predefine or an earlier `-D`).
                    if ended.is_some() {
                        n.cmdline_undef.clear();
                        n.cmdline_undef.push(name);
                    }
                } else if !here_cmd.cmdline.is_empty() {
                    // SF-F1: `#undef` inside a cmdline-influenced taken group.
                    if let Some(e) = ended {
                        merge_sorted(&mut n.cmdline_undef, &here_cmd.cmdline, &mut work_steps);
                        if let Some(ec) = def_cmdline.get(e as usize) {
                            merge_sorted(&mut n.cmdline_undef, &ec.cmdline, &mut work_steps);
                        }
                    }
                } else {
                    n.cmdline_undef.clear();
                }
            }
            // G1: no model of the stack; the pre-pass read the name.
            PpEventKind::Stack { .. } => {}
        }
    }
    let mut result = WalkResult {
        bits,
        cmdline_macros,
        owned_defs,
        inclusions: Vec::new(),
        computed_include: None,
        disturbed_guard: None,
        once_skip: None,
        work_steps,
    };
    inclusion_hits(
        stream,
        classes,
        &Walked {
            names: &names,
            def_nonro: &def_nonro,
            inc_infl: &inc_infl,
            entered_infl: &entered_infl,
        },
        detail.then_some(&def_cmdline),
        &mut result,
    );
    result
}

/// What the walk knows at its end, as [`inclusion_hits`] reads it.
struct Walked<'a> {
    names: &'a [Name],
    /// Per definition: made by an owned or influenced directive.
    def_nonro: &'a [bool],
    /// Per inclusion row: the directive is influenced.
    inc_infl: &'a [bool],
    entered_infl: &'a HashMap<FileId, Vec<u32>>,
}

/// Rule (2)(g) under a closed world, WP-901: whether the computed inclusion
/// `row` is judged as a written one, because every definition its operand read
/// is the read-only text's own:
/// - the stream is ordered, and the directive is not influenced;
/// - it names a file. A malformed directive names none; nor does one whose
///   file was not found, which the stream does not tell from it;
/// - the record says what the operand read;
/// - each definition read is clean, of a name that is not disturbed, and has
///   a directive. A builtin has none (`__FILE__`, `__LINE__` and the others
///   whose value is state), nor has a definition restored from a snapshot,
///   whose class is not known.
///
/// A command-line or predefined definition is clean, as for a condition.
fn operand_is_clean(
    stream: &PpStream,
    walked: &Walked<'_>,
    row: usize,
    inc: &PpInc,
    work_steps: &mut u64,
) -> bool {
    if stream.unordered || inc.file.is_none() || walked.inc_infl.get(row).copied().unwrap_or(true) {
        return false;
    }
    let Some(reads) = stream.inc_defs.get(&(row as u32)) else { return false };
    !reads.is_empty()
        && reads.iter().all(|&d| {
            *work_steps += 1;
            !walked.def_nonro.get(d as usize).copied().unwrap_or(true)
                && stream.defs.get(d as usize).is_some_and(|def| {
                    def.directive.0.is_valid()
                        && walked.names.get(def.name as usize).is_some_and(|n| !n.ever)
                })
        })
}

/// Rule (2)(g) and (h), G3 and G4 of design 180r3: the first inclusion row
/// in a read-only context whose operand was computed or which is malformed
/// (under a closed world, unless [`operand_is_clean`]), and the first, in any
/// context, that the guard of a read-only file skipped while its guard macro
/// is disturbed (`ever`, or not a name the walk knows). Neither reads a
/// position. A row whose
/// directive lies where the record saw nothing entered counts as in a
/// read-only context. When the stream could not be ordered, influence is
/// not known, so every guard counts as disturbed. Likewise (P1c fix round,
/// WA-1; WP-247) the first `#pragma once` or `#import` skip, in any
/// context, of a read-only file in `entered_infl` (an inclusion entered
/// it, or its `#pragma once` took effect, under influence), or any such
/// skip of an unordered stream. A skip is judged whatever the skipping
/// directive's context (WP-247, ledger row 89): owned code that includes
/// a read-only file after read-only text entered it under influence is
/// skipped here and may enter it in the dependency's build.
fn inclusion_hits(
    stream: &PpStream,
    classes: &mut Classes<'_>,
    walked: &Walked<'_>,
    defs: Option<&[Roots]>,
    result: &mut WalkResult,
) {
    let &Walked { names, entered_infl, .. } = walked;
    for (i, inc) in stream.incs.iter().enumerate() {
        result.work_steps += 1;
        if defs.is_none()
            && result.computed_include.is_some()
            && result.disturbed_guard.is_some()
            && result.once_skip.is_some()
        {
            break;
        }
        if !inc.computed && !inc.outcome.is_skip() {
            continue;
        }
        let mut hit = false;
        let mut roots = Vec::new();
        if inc.computed {
            let at_nonro = inc.at.is_some_and(|f| (classes.file_nonro)(f));
            if (inc.ctx == PpCtx::Unknown || ro_ctx(classes, inc.ctx, at_nonro))
                && !(classes.closed_world
                    && operand_is_clean(stream, walked, i, inc, &mut result.work_steps))
            {
                result.computed_include.get_or_insert(i as u32);
                hit = true;
            }
        }
        if let PpIncOutcome::SkippedGuard(g) = inc.outcome
            && !inc.file.is_some_and(|f| (classes.file_nonro)(f))
            && (stream.unordered || g.is_none_or(|g| names.get(g as usize).is_none_or(|n| n.ever)))
        {
            result.disturbed_guard.get_or_insert(i as u32);
            hit = true;
            if let Some(n) = g.and_then(|g| names.get(g as usize)) {
                merge_sorted(&mut roots, &n.disturbed_by, &mut result.work_steps);
            }
        }
        if inc.outcome == PpIncOutcome::SkippedOnce
            && let Some(f) = inc.file
            && !(classes.file_nonro)(f)
            && (stream.unordered || entered_infl.contains_key(&f))
        {
            result.once_skip.get_or_insert(i as u32);
            hit = true;
            if let Some(ids) = entered_infl.get(&f) {
                merge_sorted(&mut roots, ids, &mut result.work_steps);
            }
        }
        if hit && let Some(defs) = defs {
            if let Some(reads) = stream.inc_defs.get(&(i as u32)) {
                for &d in reads {
                    result.work_steps += 1;
                    merge_sorted(&mut roots, &defs[d as usize].owned, &mut result.work_steps);
                }
            }
            result.inclusions.push((i as u32, roots));
        }
    }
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
    cmdline: Roots,
}

/// Whether the reads `range` of a conditional in `file` hit: once over
/// every read, once with the definitions of `file` exempt, the sorted
/// distinct root command-line macro name indices read (empty when none). A
/// read of an evented name
/// (G1) or of a state builtin (G2) is a hit, and never exempt.
#[allow(clippy::too_many_arguments, reason = "internal read-hit helper with loop work counter")]
fn read_hits(
    stream: &PpStream,
    names: &[Name],
    def_nonro: &[bool],
    def_cmdline: &[Roots],
    range: std::ops::Range<u32>,
    file: Option<FileId>,
    work_steps: &mut u64,
) -> Reads {
    let mut own = false;
    let mut own_exempt = false;
    let mut cmdline = Roots::default();
    let reads = stream.reads.get(range.start as usize..range.end as usize).unwrap_or(&[]);
    for r in reads {
        *work_steps += 1;
        let Some(n) = names.get(r.name as usize) else { continue };
        if n.evented || r.state {
            own = true;
            own_exempt = true;
        }
        let (hit, exempt_hit) = if let Some(d) = r.def {
            let d = d as usize;
            let owned_def = def_nonro.get(d).copied().unwrap_or(true);
            let def = stream.defs.get(d);
            let own_file = def.is_some_and(|x| x.file.is_some() && x.file == file);
            if let Some(dc) = def_cmdline.get(d) {
                cmdline.extend(dc, work_steps);
            }
            (owned_def, owned_def && !own_file)
        } else {
            if !n.cmdline_undef.is_empty() {
                merge_sorted(&mut cmdline.cmdline, &n.cmdline_undef, work_steps);
            }
            merge_sorted(&mut cmdline.owned, &n.owned_undef, work_steps);
            (n.cleared, n.cleared)
        };
        own |= hit;
        own_exempt |= exempt_hit;
    }
    Reads { own, own_exempt, cmdline }
}

/// Steps the conditional stack for a conditional of `kind` (its group
/// `taken`, in a read-only context `ro_ctx`) whose own `reads` are given;
/// `here` and `here_cmd` are the influence and command-line provenance
/// before it. Returns what the conditional and its earlier branches read.
#[allow(clippy::too_many_arguments, reason = "internal group-step helper with loop work counter")]
fn step_group(
    stack: &mut Vec<Frame>,
    kind: CondKind,
    here: bool,
    here_cmd: &Roots,
    taken: bool,
    ro_ctx: bool,
    reads: Reads,
    work_steps: &mut u64,
) -> Reads {
    let Reads { own, own_exempt, cmdline } = reads;
    if kind.is_opener() {
        let ret_cmd = cmdline.clone();
        let mut inner_cmd = here_cmd.clone();
        if taken && ro_ctx {
            inner_cmd.extend(&cmdline, work_steps);
        }
        stack.push(Frame::Group {
            outer: here,
            infl: here || (taken && ro_ctx && own),
            outer_cmd: here_cmd.clone(),
            cmd: inner_cmd,
            ro: ro_ctx,
            acc: own,
            acc_exempt: own_exempt,
            acc_cmdline: cmdline,
        });
        Reads { own, own_exempt, cmdline: ret_cmd }
    } else if kind == CondKind::Endif {
        if matches!(stack.last(), Some(Frame::Group { .. })) {
            stack.pop();
        }
        Reads { own, own_exempt, cmdline }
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
        acc_cmdline.extend(&cmdline, work_steps);
        *infl = *outer || (taken && *ro && *acc);
        cmd.clone_from(outer_cmd);
        if taken && *ro {
            cmd.extend(acc_cmdline, work_steps);
        }
        Reads { own: *acc, own_exempt: *acc_exempt, cmdline: acc_cmdline.clone() }
    } else {
        Reads { own, own_exempt, cmdline }
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::inclusions::{
        PpCtx, PpDef, PpEvent, PpEventKind, PpInc, PpIncOutcome, PpRead, PpStream,
    };
    use slip_kiln::kiln::pp::{CondKind, CondOutcome};
    use slip_kiln::kiln::source::FileId;

    use super::{Classes, run};

    /// Rule (2)(g) under a closed world (WP-901): a computed row is a hit when
    /// it names no file, when the record does not say what its operand read, and
    /// when it has no event, so no influence is known. No source program reaches
    /// these: the front end reports an error, or always makes the record.
    #[test]
    fn wp901_computed_row_with_a_gap_in_its_record_is_a_hit() {
        let sm = slip_kiln::kiln::source::SourceManager::new();
        let f = sm.add_virtual("ro.h", String::new()).expect("virtual file");
        let row = |file| PpInc {
            ctx: PpCtx::Main,
            at: Some(f),
            file,
            computed: true,
            outcome: PpIncOutcome::Entered,
            cmdline: false,
        };
        let at = slip_kiln::kiln::source::Loc::from_raw(1);
        let def = PpDef { directive: (at, at), name: 0, file: Some(f), prev: None, cmdline: false };
        let hit = |file: Option<FileId>, reads: Option<Vec<u32>>, placed: bool| {
            let stream = PpStream {
                incs: vec![row(file)],
                inc_defs: reads.map(|r| (0, r)).into_iter().collect(),
                defs: vec![def],
                names: 1,
                events: placed
                    .then_some(PpEvent {
                        ctx: PpCtx::Main,
                        file: Some(f),
                        kind: PpEventKind::Inc { row: 0 },
                    })
                    .into_iter()
                    .collect(),
                ..PpStream::default()
            };
            let mut nonro = |_: FileId| false;
            let mut classes =
                Classes { file_nonro: &mut nonro, row_ro: &[], main_ro: true, closed_world: true };
            run(&stream, &mut classes, false).computed_include.is_some()
        };
        assert!(!hit(Some(f), Some(vec![0]), true), "the whole record");
        assert!(hit(None, Some(vec![0]), true), "names no file");
        assert!(hit(Some(f), None, true), "no record of the reads");
        assert!(hit(Some(f), Some(vec![]), true), "an empty record of the reads");
        assert!(hit(Some(f), Some(vec![1]), true), "a read of no definition");
        assert!(hit(Some(f), Some(vec![0]), false), "no event");
    }

    /// WP-235 MF-2 permanent regression test: `macro_walk::run` counts inside
    /// `inclusion_hits` and `read_hits` (never adding `stream.incs.len()` in
    /// bulk). When `inclusion_hits` breaks early after finding all three hit
    /// classes, `work_steps` reflects the loop iterations executed rather than
    /// the full `incs.len()`; conversely, `read_hits` counts every read inside
    /// each conditional.
    #[test]
    fn wp235_mf2_macro_walk_counts_inside_inclusion_and_read_loops() {
        let sm = slip_kiln::kiln::source::SourceManager::new();
        let f_ro = sm.add_virtual("ro.h", String::new()).expect("virtual file");
        let mk_inc = |computed: bool, outcome: PpIncOutcome| PpInc {
            ctx: PpCtx::Main,
            at: Some(f_ro),
            file: Some(f_ro),
            computed,
            outcome,
            cmdline: false,
        };
        // 1,000 inclusions where the first 3 already saturate computed, guard,
        // and once hits (on an unordered stream).
        let mut incs = Vec::with_capacity(1_000);
        incs.push(mk_inc(true, PpIncOutcome::Other));
        incs.push(mk_inc(false, PpIncOutcome::SkippedGuard(None)));
        incs.push(mk_inc(false, PpIncOutcome::SkippedOnce));
        for _ in 3..1_000 {
            incs.push(mk_inc(false, PpIncOutcome::Entered));
        }
        let early_stream = PpStream { incs: incs.clone(), unordered: true, ..PpStream::default() };
        let mut nonro = |_: FileId| false;
        let mut cls =
            Classes { file_nonro: &mut nonro, row_ro: &[], main_ro: true, closed_world: false };
        let early_res = run(&early_stream, &mut cls, false);
        assert!(early_res.computed_include.is_some());
        assert!(early_res.disturbed_guard.is_some());
        assert!(early_res.once_skip.is_some());
        // Early break at index 3: loop runs 4 iterations, far below incs.len() = 1000.
        assert_eq!(
            early_res.work_steps, 4,
            "inclusion_hits must count loop iterations (4), not bulk stream.incs.len() (1000)"
        );

        // Pending evidence must keep late hits even after all three classes
        // have a first example. Each inclusion is still visited just once.
        let mut detailed = early_stream;
        detailed.incs[999] = mk_inc(true, PpIncOutcome::Other);
        let all = run(&detailed, &mut cls, true);
        assert_eq!(all.work_steps, 1_000);
        assert_eq!(all.inclusions.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2, 999]);

        // Without early break (all Entered), loop scans all 1,000 entries.
        let full_incs = vec![mk_inc(false, PpIncOutcome::Entered); 1_000];
        let full_stream = PpStream { incs: full_incs, ..PpStream::default() };
        let mut nonro2 = |_: FileId| false;
        let mut cls2 =
            Classes { file_nonro: &mut nonro2, row_ro: &[], main_ro: true, closed_world: false };
        let full_res = run(&full_stream, &mut cls2, false);
        assert_eq!(full_res.work_steps, 1_000);

        // Conditional reads are counted inside `read_hits` per read (not just
        // per event): a conditional reading 500 macros counts >= 500 extra steps
        // compared to one reading 1 macro.
        let run_reads = |n_reads: u32| -> u64 {
            let stream = PpStream {
                events: vec![PpEvent {
                    ctx: PpCtx::Main,
                    file: Some(f_ro),
                    kind: PpEventKind::Cond {
                        cond: 0,
                        kind: CondKind::If,
                        outcome: CondOutcome::NotTaken,
                        reads_lo: 0,
                        reads_hi: n_reads,
                    },
                }],
                reads: vec![PpRead { name: 0, def: None, state: false }; n_reads as usize],
                names: 1,
                conds: 1,
                ..PpStream::default()
            };
            let mut f = |_: FileId| false;
            let mut c =
                Classes { file_nonro: &mut f, row_ro: &[], main_ro: true, closed_world: false };
            run(&stream, &mut c, false).work_steps
        };
        let r1 = run_reads(1);
        let r500 = run_reads(500);
        assert_eq!(r500 - r1, 499, "read_hits must count every read visited inside the loop");
    }
}
