//! The parse task: one observer through Kiln's front-end library entry
//! (`kiln_driver::front_end::run_front_end`) to its shard
//! (`spec/model.md` §8, §8.4, `spec/exec.md` §5.1). Work packages WP-010,
//! WP-025; the preprocessing record on request, WP-101; an overlay, WP-066.

pub mod diagnostics;
pub mod preprocess;
use diagnostics::Capture;
mod verify_snapshot;
pub use verify_snapshot::with_verify_snapshot;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kiln_driver::args::Args;
use kiln_driver::front_end::{
    Content, FirstError, FrontEnd, FrontEndError, FrontEndOptions, Withheld, run_front_end,
};
use slip_model::formats::clip_message;
use slip_model::hash::content_digest;
use slip_model::{
    Counter, DiagnosticPoint, Digest, FileRef, MigrationDiagnostic, Observer, Outcome, Phase,
    Shard, Status,
};

use crate::check::{
    front_end_line, kiln_switch_in_environment, not_modelled, program, utf8_command,
};
use crate::inclusions::Inclusions;
use crate::kiln::ast::Ast;
use crate::kiln::lex::{Interner, LexOptions};
use crate::kiln::oven::Oven;
use crate::kiln::pp::PpRecord;
use crate::kiln::source::fx::{FxHashMap, FxHashSet};
use crate::kiln::source::{
    DirCache, FileId, FileOrigin, Loc, Overlay, Resolved, SourceManager, Span, WorkDir,
};
use crate::linkage_deps::NameDependencies;
use crate::lookups::{Driver, Lookups};
use crate::openings::{
    A5ExternalMacroPolicy, AssumedExternalMacros, ExternalMacroNeutrality, PlacementOptions,
    PlacementRefusal,
};
use crate::spelling_query::SpellingQuery;
use kiln_driver::outcome::{OutcomeMap, UnitOutcome};
use kiln_driver::spelling::SpellingSession;
use kiln_driver::{
    AssumedObservedArms, ExternalMacroNeutralityEvidence, PlacementAssumptions, PlacementReason,
};

/// What the front end of [`parse_observer_with`] keeps beyond what the
/// parse task needs. Every option is off by default, and the shard does not
/// depend on any of them: they only change what the closure can read
/// (`docs/wp/WP-101.md`, "Nothing is turned on").
///
/// `#[non_exhaustive]`: start from `ParseOptions::default()` and set the
/// fields wanted.
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools, reason = "independent Kiln front-end recording switches")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseOptions<'a> {
    /// Keep Kiln's preprocessing record (Kiln `FrontEndOptions::pp_record`,
    /// Kiln `spec/pp.md` "Preprocessing record"), which the closure reads
    /// as [`Unit::pp_record`].
    pub pp_record: bool,
    /// Resolve literal skipped include operands in Kiln's preprocessing record.
    pub resolve_skipped_includes: bool,
    /// Record Kiln's written-reference table (Kiln `spec/ast.md` §18) and
    /// its declaration-extent table (§19), which the closure reads through
    /// [`crate::written`]. Passed to Kiln via `FrontEndOptions::written_refs`
    /// and `FrontEndOptions::decl_extents` (Kiln WP-3694); `decl_extents`
    /// stays `false` unless `written` is set, and `written_refs` unless
    /// `written` or [`ParseOptions::written_refs`] is.
    pub written: bool,
    /// Record ODR uses for migration definition facts.
    pub odr_uses: bool,
    /// Record Kiln's written-reference table (Kiln `spec/ast.md` §18) alone,
    /// without its declaration-extent table (§19). Plain `slip parse` and
    /// `slip_digest::digest` read `written_refs` only, never `decl_extents`.
    pub written_refs: bool,
    /// Record Kiln's declaration-extent table (`FrontEndOptions::decl_extents`)
    /// without turning on `written_refs` or `written_ref_keys` (WP-482).
    pub decl_extents_only: bool,
    /// Record what [`Unit::spelling_query`] needs beside the written-reference
    /// table, the declaration extents and the preprocessing record: Kiln's marks
    /// of the written references (WP-985).
    pub spelling_query: bool,
    /// Suppress Kiln's substitution-key recording (`FrontEndOptions::written_ref_keys`)
    /// even when `written` or `written_refs` is enabled (WP-482). Use only on passes
    /// that read `written_refs` but never read `subst_keys` / `subst_rows`.
    pub no_written_ref_keys: bool,
    /// Record Kiln's discarded-only marks on substitution keys (Kiln
    /// `FrontEndOptions::discard_marks`, Kiln `spec/ast.md` §18.14.14,
    /// WP-5473). Always forwarded to Kiln as `Some(self.discard_marks)` —
    /// never `None` — so a `-fkiln-discard-marks=` flag on the migrated
    /// codebase's command line cannot decide. Off by default: passes that
    /// read no discard marks leave this `false` (`Some(false)`); a pass
    /// that reads them sets `true` (`Some(true)`).
    pub discard_marks: bool,
    /// Record how each static variable starts (Kiln
    /// `FrontEndOptions::static_init_facts`, Kiln `spec/ast.md` §25). The
    /// facts lie in a table beside the declarations. Never set it on a
    /// parse whose digest is stored or compared
    /// (`spec/landed/exec/WP-651.md`).
    pub start_up: bool,
    /// Keep Kiln's table of the literals that a builtin macro made (Kiln
    /// `FrontEndOptions::builtin_literals`, Kiln `spec/ast.md` §22). With it the
    /// outcome digest tells `__LINE__` and `__FILE__` from the result of `#` and
    /// `##` ([`Unit::literal_table`]). It changes nothing else.
    pub builtin_literals: bool,
    /// Record Kiln's lookup log (Kiln `FrontEndOptions::record_lookups`,
    /// Kiln `spec/pp.md` "Lookup log"), which the closure reads as
    /// [`Unit::lookups`] (`spec/verify.md` §5.3, guard L1).
    pub lookups: bool,
    /// Replacement contents, by real path (`spec/edits.md` §7.1): the
    /// unit reads each file named here as these bytes, never as the
    /// disk's (Kiln's overlay, `kiln_source::Overlay`, given to the front
    /// end as `FrontEndOptions::overlay`). The paths must be absolute
    /// and exist. Sorted by path, no two equal. An entry is matched to
    /// the file the unit reads by file identity, not by its text: a
    /// consumer never matches an input to an entry by path, it asks
    /// [`Unit::overlaid`]. Empty (the default): the parse is the parse
    /// without one. The shard's `inputs` give an overlaid file's size and
    /// digest from these bytes; [`Unit::overlaid`] says which buffers are
    /// the overlay's.
    pub overlay: &'a [(&'a [u8], Arc<[u8]>)],
    /// Placement policy for this migration planning parse.
    pub placement: Option<&'a PlacementOptions>,
    pub placement_checks: Option<&'a crate::placement_checks::Policy<'a>>,
    /// Fixed survey policy when the same parse also plans edits for this round.
    pub fact_placement: Option<PlacementPolicy<'a>>,
    /// Run Kiln's front end, and so the closure, on the calling thread
    /// (Kiln `FrontEndOptions::own_thread` `false`), not on a thread of
    /// its own. The calling thread must have the stack the unit needs and
    /// Kiln's stack guard installed for it. The thread that loaded a
    /// programmable transform has both, and only it may run the transform
    /// (`spec/api.md` §2.5 rule 5): the worker parses there so that the
    /// transform is compiled once per process (`docs/wp/WP-092.md`
    /// rule 2).
    pub on_calling_thread: bool,
}

/// The placement options and the receipts for the answers that use them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementPolicy<'a> {
    pub options: &'a PlacementOptions,
    pub checks: Option<crate::placement_checks::Policy<'a>>,
}

/// Complete A5 sets observed during a provisional planning pass, the A8
/// answers and multi-cut edits discovered with them, and the step-7 findings
/// that admitted A8 answers of a checked plan carry as waived records.
#[derive(Debug, Default)]
pub struct PlacementDiscovery {
    pub names: BTreeSet<String>,
    pub unknown: u64,
    pub checks: crate::placement_checks::Checks,
    pub groups: BTreeSet<crate::placement_checks::Group>,
    /// Waived finding (`placement_checks::hazard_record`) -> the keys whose
    /// admitted A8 answer carries it, and this command's instances in it.
    /// Filled by [`Unit::take_placement_discovery`].
    pub hazards: crate::placement_checks::Hazards,
    /// `hazards` while the unit collects them.
    hazard_lines: crate::placement_checks::HazardLines,
    /// What a checked plan was told about direct cuts.
    answers: Answers,
    /// Keys whose findings were collected.
    pub hazard_keys: BTreeSet<Digest>,
}

#[cfg(test)]
thread_local! {
    /// The questions this thread asked Kiln about direct cuts: under the
    /// options as they are, and on the observed-unit claim (A8).
    pub(crate) static ASKED: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// Which of a unit's two placement policies a question is asked under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Asker {
    /// [`Unit::placement_options`] and the checks beside them.
    Edits,
    /// The survey's own policy ([`ParseOptions::fact_placement`]).
    Facts,
}

/// The answers of a checked plan at direct cuts, refusals too, by the policy
/// and the cut that were asked. Both policies are fixed for a unit, so an
/// answer holds as long as the unit does.
type Answers =
    FxHashMap<(Asker, FileId, u32), Result<kiln_driver::PlacementEvidence, PlacementRefusal>>;

/// The token starts of the buffers a unit lexed ([`Unit::is_token_start`]).
#[derive(Default)]
struct TokenStarts(std::sync::Mutex<std::collections::HashMap<FileId, Arc<[u32]>>>);

impl TokenStarts {
    /// The starts of `file`, made by `lex` the first time.
    fn of(&self, file: FileId, lex: impl FnOnce() -> Vec<u32>) -> Arc<[u32]> {
        let mut map = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(map.entry(file).or_insert_with(|| lex().into()))
    }
}

/// The tokens of a unit as Kiln's lexer sees them: [`Unit::token_end`] and
/// [`Unit::is_token_start`] on a value that is `Sync` ([`Unit::tokens`]).
/// It borrows the unit; the token starts it lexes are kept in the unit.
#[derive(Clone, Copy)]
pub struct Tokens<'u> {
    sm: &'u SourceManager,
    interner: &'u Interner,
    lex: LexOptions,
    split_greaters: &'u FxHashSet<Loc>,
    starts: &'u TokenStarts,
    /// The unit's recorded conditional directive lines, when its
    /// preprocessing record was kept ([`Unit::inclusions`]; WP-216).
    conds: Option<&'u crate::ranges::CondLines>,
    /// The unit's preprocessing record, when kept ([`Unit::pp_record`]):
    /// `crate::ranges` answers from its `written_range` (WP-369).
    record: Option<&'u PpRecord>,
}

impl std::fmt::Debug for Tokens<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens").finish_non_exhaustive()
    }
}

impl<'u> Tokens<'u> {
    /// The unit's source manager.
    pub fn sm(&self) -> &'u SourceManager {
        self.sm
    }

    /// The unit's identifier interner.
    pub fn interner(&self) -> &'u Interner {
        self.interner
    }

    /// The unit's recorded conditional directive lines
    /// (`crate::ranges::CondLines`), when its preprocessing record was
    /// kept; `None` otherwise.
    pub fn cond_lines(&self) -> Option<&'u crate::ranges::CondLines> {
        self.conds
    }

    /// The unit's preprocessing record ([`Unit::pp_record`]), when it was
    /// kept; `None` otherwise.
    pub fn pp_record(&self) -> Option<&'u PpRecord> {
        self.record
    }

    /// The unit's lexer options.
    pub fn lex_options(&self) -> LexOptions {
        self.lex
    }

    /// [`Unit::token_end`]: Kiln's `kiln_lex::token_end_split` with the
    /// unit's `Ast::split_greaters` (Kiln WP-2542).
    pub fn token_end(&self, at: Loc) -> Option<Loc> {
        crate::kiln::lex::token_end_split(self.sm, self.interner, at, self.lex, self.split_greaters)
    }

    /// [`Unit::is_token_start`].
    pub fn is_token_start(&self, at: Loc) -> bool {
        if !at.is_valid() {
            return false;
        }
        // A `>` split off a `>>`, `>=` or `>>=` by the parser (Kiln
        // WP-2542), or the remainder token immediately following one in
        // the same entry (`>` of `>>`, `=` of `>=`, `>=` or `=` of `>>=`).
        if self.split_greaters.contains(&at) {
            return true;
        }
        if let Some(prev) = at.to_raw().checked_sub(1).map(Loc::from_raw)
            && self.split_greaters.contains(&prev)
            && self.sm.same_entry_distance(prev, at) == Some(1)
        {
            return true;
        }
        let at = if at.is_macro() { self.sm.spelling_loc(at) } else { at };
        if !at.is_valid() || at.is_macro() {
            return false;
        }
        let Some((file, pos)) = self.sm.offset_of(at) else { return false };
        self.starts.of(file, || self.lex_starts(file)).binary_search(&pos).is_ok()
    }

    /// The last written token ending at or before `at` in this file entry.
    #[must_use]
    pub fn token_before(&self, at: Loc) -> Option<Span> {
        let (file, offset) = self.sm.offset_of(at)?;
        let starts = self.starts.of(file, || self.lex_starts(file));
        let index = starts.partition_point(|&start| start < offset).checked_sub(1)?;
        let (base, _) = self.sm.entry_bounds(at)?;
        let lo = base.with_offset(starts[index]);
        let hi = self.token_end(lo)?;
        (hi <= at).then_some(Span::new(lo, hi))
    }

    /// The kinds of the tokens around bytes `lo..hi` of `file`, as Kiln's
    /// lexer lexes the buffer from its start (comments skipped): the last
    /// token that starts before `lo`, and the first that starts at or
    /// after `hi`. `None` at either end of the buffer.
    pub fn kinds_around(
        &self,
        file: FileId,
        lo: u32,
        hi: u32,
    ) -> (Option<crate::kiln::lex::TokKind>, Option<crate::kiln::lex::TokKind>) {
        let starts = self.starts.of(file, || self.lex_starts(file));
        let before = starts.partition_point(|&s| s < lo).checked_sub(1).map(|i| starts[i]);
        let after = starts.get(starts.partition_point(|&s| s < hi)).copied();
        (before.map(|s| self.kind_at(file, s)), after.map(|s| self.kind_at(file, s)))
    }

    /// Whether replacing bytes `lo..hi` of `file` with `text` leaves every
    /// token where it was, as Kiln's lexer lexes them (with the unit's
    /// options, comments skipped): lexed as one run, the token that starts
    /// last before `lo`, `text`, and the token that starts first at or after
    /// `hi` (each with the blanks and comments between them) give exactly
    /// the tokens that each of the three gives lexed alone. So no token of
    /// `text` joins a neighbour, and no neighbour joins `text`: `:` then
    /// `::acme` lexes `::` `:` (maximal munch), `<` then `::>` the digraph
    /// `<:`. The lexer decides; no byte is read for its meaning here. `lo` is
    /// a token's first byte, as `written_range` gives it, and every token is
    /// taken from its first byte ([`first_byte`]): line splices before
    /// it stay in the file and are no part of it. False
    /// when `lo..hi` is not a range of the file on character boundaries or
    /// `text` is not UTF-8.
    pub fn splice_keeps_tokens(&self, file: FileId, lo: u32, hi: u32, text: &[u8]) -> bool {
        use crate::kiln::lex::{LexMode, Lexer, TokKind};
        let src = self.sm.text(file);
        let Ok(text) = std::str::from_utf8(text) else { return false };
        let Ok(len) = u32::try_from(src.len()) else { return false };
        if lo > hi || hi > len {
            return false;
        }
        let starts = self.starts.of(file, || self.lex_starts(file));
        let trigraphs = self.lex.trigraphs;
        let before = starts
            .partition_point(|&s| first_byte(src, s, trigraphs) < lo)
            .checked_sub(1)
            .map_or(lo, |i| starts[i]);
        // Through the start of the token after the next one: the next token
        // whole, with the blanks and comments after it.
        let after = starts.get(starts.partition_point(|&s| s < hi) + 1).copied().unwrap_or(len);
        let (Some(head), Some(tail)) =
            (src.get(before as usize..lo as usize), src.get(hi as usize..after as usize))
        else {
            return false;
        };
        let cuts = [0, head.len(), head.len() + text.len(), head.len() + text.len() + tail.len()];
        let Ok(cuts) = cuts.map(u32::try_from).into_iter().collect::<Result<Vec<u32>, _>>() else {
            return false;
        };
        let sm = SourceManager::new();
        let Ok(window) = sm.add_virtual("<splice>", format!("{head}{text}{tail}")) else {
            return false;
        };
        let syms = Interner::new();
        let base = sm.loc(window, 0);
        let mut o = self.lex;
        o.keep_comments = false;
        let lex = |from: u32, to: u32| -> Option<Vec<(TokKind, u32, u32)>> {
            let mut lx = Lexer::new_in_range(&sm, &syms, window, from..to, base, o);
            lx.set_mode(LexMode::Normal);
            let mut out = Vec::new();
            loop {
                let t = lx.next();
                if t.kind == TokKind::Eof {
                    return Some(out);
                }
                let lo = sm.same_entry_distance(base, t.span.lo)?;
                let hi = sm.same_entry_distance(base, t.span.hi)?;
                out.push((t.kind, first_byte(sm.text(window), lo, trigraphs), hi));
            }
        };
        let mut alone = Vec::new();
        for part in cuts.windows(2) {
            let Some(tokens) = lex(part[0], part[1]) else { return false };
            alone.extend(tokens);
        }
        lex(cuts[0], cuts[3]).is_some_and(|run| run == alone)
    }

    /// The kind of the token at `at`, a token's location (a macro
    /// location is lexed where it is spelled). `None` when `at` is not
    /// the start of a token Kiln's lexer finds.
    pub fn kind_of(&self, at: Loc) -> Option<crate::kiln::lex::TokKind> {
        if !self.is_token_start(at) {
            return None;
        }
        let at = if at.is_macro() { self.sm.spelling_loc(at) } else { at };
        let (file, pos) = self.sm.offset_of(at)?;
        Some(self.kind_at(file, pos))
    }

    /// The kinds of the tokens just before `first` and just after `end`
    /// (a token's location and a token's exclusive end) in the token
    /// stream the parser read, after macro expansion: Kiln's expansion
    /// entries (`SourceManager::expansion_info`) are followed outward
    /// from a location that begins (or an end that ends) its entry, as
    /// Kiln's `file_loc_at_macro_start` and `file_loc_at_macro_end` do,
    /// to the parameter an argument replaced or the invocation a body
    /// replaced; elsewhere the neighbour is the token beside the spelled
    /// token. `None` at an end where that cannot be known: a neighbour
    /// that is a macro parameter's replacement (the spelled neighbour in
    /// the body is then the parameter's name, an identifier, which no
    /// caller takes for punctuation), an argument split over several
    /// entries, an unknown location, a buffer's end.
    pub fn expanded_kinds_around(
        &self,
        first: Loc,
        end: Loc,
    ) -> (Option<crate::kiln::lex::TokKind>, Option<crate::kiln::lex::TokKind>) {
        (self.expanded_before(first), self.expanded_after(end))
    }

    /// The bound on macro nesting the two walks follow.
    const EXPANSION_DEPTH: usize = 1024;

    /// [`Tokens::expanded_kinds_around`] before `at`.
    fn expanded_before(&self, mut at: Loc) -> Option<crate::kiln::lex::TokKind> {
        use crate::kiln::source::ExpansionKind;
        for _ in 0..Self::EXPANSION_DEPTH {
            if !at.is_macro() {
                let (file, pos) = self.sm.offset_of(at)?;
                return self.kinds_around(file, pos, pos).0;
            }
            let e = self.sm.expansion_info(at)?;
            if at != e.base {
                // Inside the entry: the token spelled before it, which the
                // entry holds too (its spelling is one run).
                let (file, pos) = self.sm.offset_of(self.sm.spelling_loc(at))?;
                let lo = pos.checked_sub(at.to_raw() - e.base.to_raw())?;
                let starts = self.starts.of(file, || self.lex_starts(file));
                let i = starts.partition_point(|&s| s < pos).checked_sub(1)?;
                return (starts[i] >= lo).then(|| self.kind_at(file, starts[i]));
            }
            if e.kind == ExpansionKind::MacroArg
                && let Some(prev) = e.base.to_raw().checked_sub(1).map(Loc::from_raw)
                && self.sm.expansion_info(prev).is_some_and(|p| p.expansion.lo == e.expansion.lo)
            {
                // An argument continued from the previous entry.
                return None;
            }
            // The first token of an argument stands where its parameter
            // was; of a body, where its invocation was.
            at = e.expansion.lo;
        }
        None
    }

    /// [`Tokens::expanded_kinds_around`] after `end`.
    fn expanded_after(&self, mut end: Loc) -> Option<crate::kiln::lex::TokKind> {
        use crate::kiln::source::ExpansionKind;
        for _ in 0..Self::EXPANSION_DEPTH {
            if !end.is_macro() {
                let (file, pos) = self.sm.offset_of(end)?;
                return self.kinds_around(file, pos, pos).1;
            }
            // An exclusive end belongs to the entry of its last byte.
            let e = self.sm.expansion_info(Loc::from_raw(end.to_raw().checked_sub(1)?))?;
            let last = e.base.with_offset(e.len);
            if end != last {
                let (file, pos) = self.sm.offset_of(self.sm.spelling_loc(end))?;
                let hi = pos + (last.to_raw() - end.to_raw());
                let starts = self.starts.of(file, || self.lex_starts(file));
                let next = *starts.get(starts.partition_point(|&s| s < pos))?;
                return (next < hi).then(|| self.kind_at(file, next));
            }
            if e.kind == ExpansionKind::MacroArg
                && let Some(next) = last.to_raw().checked_add(1).map(Loc::from_raw)
                && self.sm.expansion_info(next).is_some_and(|n| n.expansion.lo == e.expansion.lo)
            {
                // An argument continued in the next entry.
                return None;
            }
            end = e.expansion.hi;
        }
        None
    }

    /// The kind of the token that starts at byte `at` of `file` (a start
    /// of [`Tokens::lex_starts`]).
    fn kind_at(&self, file: FileId, at: u32) -> crate::kiln::lex::TokKind {
        use crate::kiln::lex::{LexMode, Lexer};
        let len = u32::try_from(self.sm.text(file).len()).unwrap_or(u32::MAX);
        let mut o = self.lex;
        o.keep_comments = false;
        let mut lx =
            Lexer::new_in_range(self.sm, self.interner, file, at..len, self.sm.loc(file, 0), o);
        lx.set_mode(LexMode::Normal);
        lx.next().kind
    }

    /// The offsets of the tokens of `file`, lexed from its start.
    fn lex_starts(&self, file: FileId) -> Vec<u32> {
        use crate::kiln::lex::{LexMode, Lexer, TokKind};
        let len = u32::try_from(self.sm.text(file).len()).unwrap_or(u32::MAX);
        let base = self.sm.loc(file, 0);
        let mut o = self.lex;
        o.keep_comments = false;
        let mut lx = Lexer::new_in_range(self.sm, self.interner, file, 0..len, base, o);
        lx.set_mode(LexMode::Normal);
        let mut out = Vec::new();
        loop {
            let t = lx.next();
            if t.kind == TokKind::Eof {
                break;
            }
            if let Some(d) = self.sm.same_entry_distance(base, t.span.lo) {
                out.push(d);
            }
        }
        out
    }
}

/// The first byte of the token whose span starts at byte `lo` of `text`: a
/// span starts at the line splices directly before its token, and Kiln's
/// `skip_line_splices` steps over them (its `spec/lex.md`, "Phases 1-2").
fn first_byte(text: &str, lo: u32, trigraphs: bool) -> u32 {
    let first = crate::kiln::lex::skip_line_splices(text, lo as usize, trigraphs);
    u32::try_from(first).unwrap_or(u32::MAX)
}

/// The finished front end of one observer, as the closure of
/// [`parse_observer_with`] sees it: valid inside the call only.
///
/// Its methods name Kiln's types (through [`crate::kiln`]): only the crates
/// that may name `slip_kiln::kiln` call them (`slip_digest`,
/// `slip_script`); any crate may pass a `&Unit` on.
pub struct Unit<'r> {
    ast: &'r Ast,
    sm: &'r SourceManager,
    oven: &'r Oven,
    pp_record: Option<&'r PpRecord>,
    /// Extracted inclusion rows for units built without a live `PpRecord`
    /// (`Unit::of_snippet`, WP-180).
    inclusions: Option<&'r Inclusions>,
    lookups: Option<&'r Lookups>,
    /// The interner of the unit's identifiers and the lexer options of
    /// its preprocessor: what Kiln's lexer needs, read by
    /// [`Unit::token_end`] and [`Unit::is_token_start`] alone
    /// (`docs/wp/WP-084.md`).
    interner: &'r Interner,
    lex: LexOptions,
    /// The options the parser ran with; `None` for a parse that was kept,
    /// which has none of them.
    parse_options: Option<&'r kiln_parse::ParseOptions>,
    /// The token starts of each buffer [`Unit::is_token_start`] lexed, by
    /// offset, ascending.
    token_starts: TokenStarts,
    main_file: Option<FileId>,
    /// Why another translation unit may include or import the main file
    /// (`crate::main_file`), `None` when Kiln's facts say none can.
    main_exposure: Option<&'static str>,
    /// Each buffer that is one of `inputs`, and the index of its entry.
    buffers: &'r [(FileId, usize)],
    inputs: &'r [FileRef],
    errors: u32,
    placement: Option<&'r PlacementOptions>,
    placement_checks: Option<&'r crate::placement_checks::Policy<'r>>,
    fact_placement: Option<PlacementPolicy<'r>>,
    /// [`Unit::one_policy`].
    one_policy: std::sync::OnceLock<bool>,
    placement_discovery: std::sync::Mutex<PlacementDiscovery>,
    /// The files by name, for the lines of the waived findings.
    file_names: std::sync::Mutex<crate::placement_checks::FileNames>,
    /// The front end's digest of what the unit resolved to; `None` without a
    /// live front end (a snippet, a kept parse).
    outcome: Option<&'r OutcomeOf<'r>>,
    /// The front end's query for spellings; `None` as for `outcome`.
    spelling: Option<&'r SpellingOf<'r>>,
    /// The front end's walk for [`Unit::name_dependencies`]; `None` as for `outcome`.
    ask_name_dependencies: Option<&'r (dyn Fn() -> NameDependencies + 'r)>,
    name_dependencies: std::sync::OnceLock<NameDependencies>,
    /// [`ParseOptions::builtin_literals`], in a unit that imports nothing.
    literal_table: bool,
}

/// It gives the query to its argument, once: a type that names the session would
/// tie every borrow of the unit to it.
type SpellingOf<'r> = dyn Fn(&mut dyn FnMut(&SpellingQuery<'_>)) + 'r;
type OutcomeOf<'r> = dyn Fn(OutcomeMap<'_>) -> UnitOutcome + 'r;

impl<'r> Unit<'r> {
    /// The unit of a parsed snippet (`snippet::Parsed::unit`): no
    /// preprocessing record, no lookups, no inputs (so [`Unit::real_path`] is `None`
    /// for every buffer).
    /// `main_path` is the snippet's main path: what decides
    /// [`Unit::main_exposure`] with the module declaration (a snippet's
    /// command line cannot compile a header or a module file).
    #[allow(clippy::too_many_arguments, reason = "the snippet's parts, each once")]
    pub(crate) fn of_snippet(
        ast: &'r Ast,
        sm: &'r SourceManager,
        oven: &'r Oven,
        interner: &'r Interner,
        lex: LexOptions,
        main_file: FileId,
        main_path: &str,
        errors: u32,
    ) -> Unit<'r> {
        let main_exposure =
            crate::main_file::exposed_by(&[main_path.as_bytes()], crate::main_file::main_kind(ast));
        Unit {
            ast,
            sm,
            oven,
            pp_record: None,
            inclusions: None,
            lookups: None,
            interner,
            lex,
            parse_options: None,
            token_starts: TokenStarts::default(),
            main_file: Some(main_file),
            main_exposure,
            buffers: &[],
            inputs: &[],
            errors,
            placement: None,
            placement_checks: None,
            fact_placement: None,
            one_policy: std::sync::OnceLock::new(),
            placement_discovery: std::sync::Mutex::default(),
            file_names: std::sync::Mutex::default(),
            outcome: None,
            spelling: None,
            ask_name_dependencies: None,
            name_dependencies: std::sync::OnceLock::new(),
            literal_table: false,
        }
    }

    /// This unit with the options its parser ran with.
    pub(crate) fn with_parse_options(mut self, options: &'r kiln_parse::ParseOptions) -> Unit<'r> {
        self.parse_options = Some(options);
        self
    }

    /// Attaches extracted inclusion rows to a snippet unit.
    /// This unit with the preprocessing record `record` (a snippet's
    /// parse, which keeps it for its callback; WP-369).
    pub(crate) fn with_pp_record(mut self, record: Option<&'r PpRecord>) -> Unit<'r> {
        self.pp_record = record;
        self
    }

    pub(crate) fn with_inclusions(mut self, inclusions: &'r Inclusions) -> Unit<'r> {
        self.inclusions = Some(inclusions);
        self
    }

    /// The AST.
    pub fn ast(&self) -> &'r Ast {
        self.ast
    }

    /// The unit's source manager: every buffer read, every expansion.
    pub fn sm(&self) -> &'r SourceManager {
        self.sm
    }

    /// The unit's identifier interner.
    pub fn interner(&self) -> &'r Interner {
        self.interner
    }

    /// The options the parser ran with; `None` for a parse that was kept.
    pub(crate) fn parse_options(&self) -> Option<&'r kiln_parse::ParseOptions> {
        self.parse_options
    }

    /// The front end's digest of what the unit resolved to, under `map`
    /// (WP-953). `None` for a unit without a live front end: a snippet, or a
    /// parse that was kept.
    pub fn outcome(&self, map: OutcomeMap<'_>) -> Option<UnitOutcome> {
        self.outcome.map(|of| of(map))
    }

    /// What `ask` gives of the front end's query for the spellings of a name
    /// (WP-985). The query needs a parse with [`ParseOptions::spelling_query`], or
    /// it refuses. `None` as for [`Unit::outcome`].
    pub fn spelling_query<R>(&self, ask: impl FnOnce(&SpellingQuery<'_>) -> R) -> Option<R> {
        let (mut ask, mut said) = (Some(ask), None);
        self.spelling?(&mut |query| said = ask.take().map(|ask| ask(query)));
        said
    }

    /// The declarations in the linkage names of the unit (WP-1004), from one walk
    /// of the front end's mangler at the first call. The answers need a parse with
    /// [`ParseOptions::written`] or [`ParseOptions::written_refs`]; without it no
    /// name is answered. `None` as for [`Unit::outcome`].
    pub fn name_dependencies(&self) -> Option<&NameDependencies> {
        let ask = self.ask_name_dependencies?;
        Some(self.name_dependencies.get_or_init(ask))
    }

    /// Whether [`Self::outcome`] tells a place that a builtin macro wrote from the
    /// text that `#` or `##` made. Without the table of these literals both are its
    /// `spelled_text`, and so are those of an imported unit, which has no table (Kiln
    /// `spec/ast.md` §22.4).
    pub fn literal_table(&self) -> bool {
        self.literal_table
    }

    /// The constant evaluator's state.
    pub fn oven(&self) -> &'r Oven {
        self.oven
    }

    /// Kiln's `qualified_name_gaps` for this unit: what the text of a written
    /// qualified name holds between its components, beside the `::`.
    /// `extent` is the name's byte range in `file`, `components` has the byte
    /// range of each component in source order, and `leading_colons` says
    /// that the name starts with `::`.
    ///
    /// # Errors
    ///
    /// Kiln's; `NoRecord` also for a unit without a preprocessing record.
    pub fn name_gaps(
        &self,
        file: FileId,
        extent: (u32, u32),
        components: &[(u32, u32)],
        leading_colons: bool,
    ) -> Result<Vec<kiln_driver::NameGapInfo>, kiln_driver::NameGapError> {
        let pp = self.pp_record.ok_or(kiln_driver::NameGapError::NoRecord)?;
        kiln_driver::qualified_name_gaps(
            self.ast,
            self.sm,
            pp,
            file,
            extent,
            components,
            leading_colons,
        )
    }

    /// The preprocessing record (each macro definition, each expansion
    /// with its arguments), when [`ParseOptions::pp_record`] asked for it;
    /// `None` otherwise.
    ///
    /// It is the preprocessor's (Kiln `Preprocessor::record`), lent for the
    /// call like everything else here: the preprocessor and its record are
    /// dropped when the closure returns, and the record holds its
    /// definitions as `Rc`s, so it is neither `Send` nor `Sync`. Its
    /// locations are this unit's ([`Unit::sm`]) and its names are symbols
    /// of the AST's interner ([`Ast::symbols`]).
    pub fn pp_record(&self) -> Option<&'r PpRecord> {
        self.pp_record
    }

    /// The translation unit's inclusion rows (`spec/verify.md` §2.1, WP-180),
    /// extracted from [`Unit::pp_record`] when recorded (or from a snippet's
    /// parse); `None` when the preprocessing record was not requested.
    pub fn inclusions(&self) -> Option<&'r Inclusions> {
        self.inclusions
    }

    /// What header search looked at ([`Lookups`]), when
    /// [`ParseOptions::lookups`] asked for it; `None` otherwise. Names no
    /// Kiln type: any crate may call it.
    pub fn lookups(&self) -> Option<&'r Lookups> {
        self.lookups
    }

    /// Kiln's `kiln_lex::token_end` with this unit's interner and lexer
    /// options: the end of the token that starts at `at`, or `None`
    /// (Kiln `spec/lex.md` "End of a token": `None` when no token starts
    /// at `at`, and for a macro location whose token would end outside
    /// its own expansion entry).
    pub fn token_end(&self, at: Loc) -> Option<Loc> {
        self.tokens().token_end(at)
    }

    /// What [`Unit::token_end`] and [`Unit::is_token_start`] read, as a
    /// value that is `Sync` (a `Unit` is not: its preprocessing record
    /// holds `Rc`s), for a reader that outlives the closure's borrow of
    /// the preprocessor but not the unit (`slip_script`'s subject, work
    /// package WP-086). The same two functions; the token starts it lexes
    /// are the unit's.
    pub fn tokens(&self) -> Tokens<'_> {
        Tokens {
            sm: self.sm,
            interner: self.interner,
            lex: self.lex,
            split_greaters: &self.ast.split_greaters,
            starts: &self.token_starts,
            conds: self.inclusions.map(|i| &i.cond_lines),
            record: self.pp_record,
        }
    }

    /// Whether a token of the buffer starts at `at` as Kiln's lexer lexes
    /// the buffer: for a file location, `at`'s offset is the start of a
    /// token when the buffer is lexed from its start with this unit's
    /// lexer options in normal mode (comments skipped); for a macro
    /// location, the same of where it is spelled
    /// (`SourceManager::spelling_loc`). False for the invalid location.
    ///
    /// This is how the preprocessor lexes the buffer outside directive
    /// lines (Kiln's lexer lexes a skipped group to the same following
    /// tokens, `Lexer::skip_plain_line_rest`); inside a directive line the
    /// preprocessor lexes a header name, which normal mode does not.
    /// Each buffer is lexed once per unit, when first asked about.
    pub fn is_token_start(&self, at: Loc) -> bool {
        self.tokens().is_token_start(at)
    }

    /// The main file, once the front end entered it.
    pub fn main_file(&self) -> Option<FileId> {
        self.main_file
    }

    /// The main file when no other translation unit can include or import
    /// it, by Kiln's facts (`spec/verify.md` §8, the main-file exemption;
    /// `crate::main_file`): `None` when one can, or when that is not known
    /// (fail closed). What G-pat's `Relax::with_main` takes.
    pub fn private_main_file(&self) -> Option<FileId> {
        if self.main_exposure.is_none() { self.main_file } else { None }
    }

    /// Why another translation unit may include or import the main file
    /// (the job compiles it as a header or a module file, its module
    /// declaration, its extension); `None` when none can.
    pub fn main_exposure(&self) -> Option<&'static str> {
        self.main_exposure
    }

    /// For a buffer that is one of the shard's `inputs`: that entry's
    /// `path` (the real path). `None` for any other buffer (the
    /// predefines, the command line's macros, a lazy buffer never read).
    pub fn real_path(&self, file: FileId) -> Option<&'r [u8]> {
        self.input_for_file(file).map(|input| input.path.as_slice())
    }

    /// The real path of a file Kiln only identified
    /// (`FileOrigin::Identified`: a skipped `#include` names it, or an
    /// `#embed`, whose bytes are in the token stream; it is no input); `None`
    /// for any other buffer.
    ///
    /// # Errors
    ///
    /// The path no longer resolves.
    pub fn identified_path(&self, file: FileId) -> Option<Result<Vec<u8>, String>> {
        if self.sm.file_origin(file) != FileOrigin::Identified {
            return None;
        }
        let dir = self.sm.work_dir().dir().unwrap_or(Path::new("."));
        Some(real_path(dir, self.sm.file_name(file)).map(|(path, _)| path))
    }

    pub(crate) fn input_for_file(&self, file: FileId) -> Option<&'r FileRef> {
        let at = self.buffers.binary_search_by_key(&file, |&(f, _)| f).ok()?;
        Some(&self.inputs[self.buffers[at].1])
    }

    /// The shard's `inputs` (every file read, real path, size, digest),
    /// for the unit's lifetime, so a handler may hold them.
    pub fn inputs(&self) -> &'r [FileRef] {
        self.inputs
    }

    /// Whether the unit read `file` from the overlay of
    /// [`ParseOptions::overlay`] (Kiln's `FileOrigin::Overlay`): its bytes
    /// are the overlay's, and so are the offsets of every location in it.
    ///
    /// Kiln matches an entry to a file by its identity, and the shard's
    /// input keeps the path the unit reached the file by, which need not
    /// be the entry's text (`#include "h.h"` reaching an entry `…/H.h` on
    /// a case-insensitive volume). So this is the only test of whether an
    /// input is overlaid: a consumer never compares an input's path with
    /// an entry's (`spec/edits.md` §7.1).
    pub fn overlaid(&self, file: FileId) -> bool {
        self.sm.file_origin(file) == FileOrigin::Overlay
    }

    /// Errors reported so far by the job's engine (when the closure is
    /// called: the parse's own, without the driver's).
    pub fn errors(&self) -> u32 {
        self.errors
    }

    /// The stack left on the calling thread under Kiln's stack guard
    /// (`kiln_sema::stack_guard::StackGuard::current().remaining()`), in
    /// bytes; `None` where no guard is installed (`spec/model.md` §8.4).
    /// Inside the closure of [`parse_observer_with`] the calling thread is
    /// the front end's, which has the guard.
    pub fn stack_remaining(&self) -> Option<usize> {
        kiln_sema::stack_guard::StackGuard::current().remaining()
    }

    /// Whether text can be pasted at decoded byte `offset` of `file`
    /// ([`crate::openings::placement_admissible`], Kiln's
    /// `kiln_driver::placement_admissible`, WP-4046/WP-4063).
    ///
    /// # Errors
    /// Kiln's first violated condition; `NoRecord` when the unit was parsed
    /// without a preprocessing record ([`Unit::pp_record`] is `None`);
    /// [`PlacementRefusal::ArmsUnclosed`] when Kiln admitted it on observed
    /// arms the unit's placement policy has not closed.
    pub fn placement_admissible(
        &self,
        file: FileId,
        offset: u32,
    ) -> Result<crate::openings::Placement, PlacementRefusal> {
        self.placement_admissible_with_evidence(file, offset).map(|answer| answer.placement)
    }

    /// The paste position and the assumptions Kiln used to certify it.
    ///
    /// # Errors
    /// The same conditions as [`Self::placement_admissible`].
    pub fn placement_admissible_with_evidence(
        &self,
        file: FileId,
        offset: u32,
    ) -> Result<kiln_driver::PlacementEvidence, PlacementRefusal> {
        self.placement_at(
            Asker::Edits,
            file,
            offset,
            self.placement_options(),
            self.placement_checks,
        )
    }

    /// Survey witnesses must use identical placement policy in the fold and its recheck.
    pub fn fact_placement_at(
        &self,
        file: FileId,
        offset: u32,
    ) -> Result<kiln_driver::PlacementEvidence, PlacementRefusal> {
        match &self.fact_placement {
            Some(facts) if !self.one_policy() => {
                self.placement_at(Asker::Facts, file, offset, facts.options, facts.checks.as_ref())
            }
            _ => self.placement_admissible_with_evidence(file, offset),
        }
    }

    /// Whether the survey's policy is that of the edits, so that an answer
    /// under one is the answer under the other. Compared once: a policy can
    /// hold the closed cuts of a whole database.
    fn one_policy(&self) -> bool {
        *self.one_policy.get_or_init(|| {
            self.fact_placement.as_ref().is_none_or(|facts| {
                facts.options == self.placement_options()
                    && facts.checks.as_ref() == self.placement_checks
            })
        })
    }

    /// A session supplies one combined proof for its cuts. A cut in an
    /// excluded reader's file must be valid without placement assumptions.
    pub fn placement_withheld(&self, at: Loc) -> bool {
        matches!(self.placement_checks, Some(crate::placement_checks::Policy::Checked(closed)) if
            !closed.withheld_files.is_empty() && self.sm.offset_of(at).and_then(|(file,_)|self.real_path(file))
                .is_none_or(|p|closed.withheld_files.contains(p)))
    }

    /// The answer of `asker`'s policy, `options` and `checks`, at a direct
    /// cut. A checked plan is told once: the same question asked again gets
    /// the answer the unit kept, and Kiln is not asked. Discovery is not
    /// answered so, because it counts what each answer relied on.
    fn placement_at(
        &self,
        asker: Asker,
        file: FileId,
        offset: u32,
        options: &PlacementOptions,
        checks: Option<&crate::placement_checks::Policy<'_>>,
    ) -> Result<kiln_driver::PlacementEvidence, PlacementRefusal> {
        if !matches!(checks, Some(crate::placement_checks::Policy::Checked(_))) {
            return self.ask_placement(file, offset, options, checks);
        }
        let kept =
            || self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let question = (asker, file, offset);
        if let Some(answer) = kept().answers.get(&question) {
            return answer.clone();
        }
        let answer = self.ask_placement(file, offset, options, checks);
        kept().answers.insert(question, answer.clone());
        answer
    }

    fn ask_placement(
        &self,
        file: FileId,
        offset: u32,
        options: &PlacementOptions,
        checks: Option<&crate::placement_checks::Policy<'_>>,
    ) -> Result<kiln_driver::PlacementEvidence, PlacementRefusal> {
        let Some(pp) = self.pp_record else { return Err(PlacementReason::NoRecord.into()) };
        let off;
        let (options, checks) = if matches!(checks, Some(crate::placement_checks::Policy::Checked(closed)) if
            !closed.withheld_files.is_empty() && self.real_path(file).is_none_or(|p|closed.withheld_files.contains(p)))
        {
            off = PlacementOptions::off();
            (&off, None)
        } else {
            (options, checks)
        };
        #[cfg(test)]
        ASKED.set((ASKED.get().0 + 1, ASKED.get().1));
        let fleet = kiln_driver::placement_admissible_with_options(
            self.ast, self.sm, pp, file, offset, options,
        )
        .map_err(PlacementRefusal::Kiln)
        .and_then(|answer| {
            let key = || crate::placement_checks::direct(self, file, offset).into_iter().collect();
            if !self.check_placement(
                options,
                checks,
                key,
                &answer.assumed_external_macros,
                &answer.assumed_observed_arms,
            ) {
                // Kiln admitted it: the refusal is Slip's arm policy.
                return Err(PlacementRefusal::ArmsUnclosed);
            }
            Ok(answer)
        });
        let observed = match checks {
            // Discovery asks both claims, so the database can close a cut
            // on A8 even in a command whose fleet answer admits it.
            Some(crate::placement_checks::Policy::Discover) => true,
            Some(crate::placement_checks::Policy::Checked(closed)) => {
                fleet.is_err() && !closed.observed.is_empty()
            }
            None => false,
        };
        if !observed {
            return fleet;
        }
        match self.observed_at(pp, file, offset, options, checks) {
            Some(answer) if fleet.is_err() => Ok(answer),
            _ => fleet,
        }
    }

    /// The A8 answer at a direct cut (Kiln WP-5412), when the policy admits
    /// it: discovery records the cut and its witness; a checked plan admits
    /// only a key the database closed with this witness, and collects the
    /// waived step-7 findings of the answer once per key.
    ///
    /// A checked plan asks Kiln one question for both, the cut of the unit's
    /// hazard table: its verdict is the answer, exactly that of
    /// `placement_admissible_with_options` (Kiln WP-5294).
    fn observed_at(
        &self,
        pp: &PpRecord,
        file: FileId,
        offset: u32,
        options: &PlacementOptions,
        checks: Option<&crate::placement_checks::Policy<'_>>,
    ) -> Option<kiln_driver::PlacementEvidence> {
        use crate::placement_checks::{Cut, Policy, Witness};

        let options = options.clone().with_observed_unit_scope();
        let admissible = || {
            #[cfg(test)]
            ASKED.set((ASKED.get().0, ASKED.get().1 + 1));
            kiln_driver::placement_admissible_with_options(
                self.ast, self.sm, pp, file, offset, &options,
            )
            .ok()
        };
        let witness_of = |answer: &kiln_driver::PlacementEvidence| {
            let observed = answer.observed.as_ref()?;
            (observed.witness.offset == offset).then(|| Witness::of(observed))
        };
        if checks == Some(&Policy::Discover) {
            let answer = admissible()?;
            let cut = Cut::of(self, file, offset)?;
            let witness = witness_of(&answer)?;
            let mut evidence =
                self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            crate::placement_checks::record_observed(&mut evidence.checks, cut, witness);
            return Some(answer);
        }
        let key = Cut::of(self, file, offset)?.key();
        if !crate::placement_checks::closes_observed(checks, &key) {
            return None;
        }
        let mut evidence =
            self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut found = None;
        let answer = if evidence.hazard_keys.contains(&key) {
            admissible()?
        } else {
            #[cfg(test)]
            ASKED.set((ASKED.get().0, ASKED.get().1 + 1));
            let cut =
                kiln_driver::placement_hazard_cut(self.ast, self.sm, pp, file, offset, &options);
            found.insert(cut).verdict.clone().ok()?
        };
        if !crate::placement_checks::admit_observed(checks, &key, &witness_of(&answer)?) {
            return None;
        }
        if let Some(cut) = found {
            // Not checked, so not an answer on this claim.
            if !evidence.hazard_lines.record(self, &cut, key) {
                return None;
            }
            evidence.hazard_keys.insert(key);
        }
        Some(answer)
    }

    /// Certifies one edit made of several direct cuts of `file` (a wrap):
    /// discovery records them as one group; a checked plan admits an edit
    /// that used an A8 answer only when the database closed the group (rule
    /// C5: a command in which any cut is live admits every cut).
    pub fn certify_cut_group(&self, file: FileId, offsets: &[u32], used_observed: bool) -> bool {
        let Some(cuts) = offsets
            .iter()
            .map(|&offset| crate::placement_checks::Cut::of(self, file, offset))
            .collect::<Option<Vec<_>>>()
        else {
            return !used_observed;
        };
        let mut evidence =
            self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let PlacementDiscovery { checks, groups, .. } = &mut *evidence;
        crate::placement_checks::admit_group(
            self.placement_checks,
            checks,
            groups,
            cuts,
            used_observed,
        )
    }

    /// The options of a requalification session on Kiln's observed-unit
    /// claim (A8), when this command's placement policy can close one:
    /// discovery, or a checked plan whose database closed some A8 cut.
    /// `true` with them in discovery. A session built on them is certified
    /// only by [`Self::certify_observed_session`], never by its assumption
    /// sets, which are empty under A8.
    pub fn observed_session_options(&self) -> Option<(PlacementOptions, bool)> {
        use crate::placement_checks::Policy;
        let discover = match self.placement_checks {
            Some(Policy::Discover) => true,
            Some(Policy::Checked(closed)) if !closed.observed.is_empty() => false,
            _ => return None,
        };
        Some((self.placement_options().clone().with_observed_unit_scope(), discover))
    }

    /// Certifies a requalification session built on
    /// [`Self::observed_session_options`] by its observations
    /// (`RequalSession::observed_placements`), as one edit: discovery
    /// records every position's witness and the positions as one group; a
    /// checked plan admits the session only when the database closed every
    /// position with the session's witness and closed the group (rules C4
    /// and C5). A position whose file this command did not read from exactly
    /// one input, or a session without observations, is refused.
    pub fn certify_observed_session(&self, session: &kiln_driver::RequalSession<'_, '_>) -> bool {
        use crate::placement_checks::{Cut, Policy, Witness};
        let observed = session.observed_placements();
        let sm = self.sm;
        let mut cuts = Vec::new();
        let mut answers = Vec::new();
        for placement in &observed {
            let name = placement.witness.file.as_str();
            let mut files = sm.file_ids().filter(|&f| sm.file_name(f) == name);
            let (Some(file), None) = (files.next(), files.next()) else { return false };
            let offset = placement.witness.offset;
            let Some(cut) = Cut::of(self, file, offset) else { return false };
            answers.push((file, offset, cut.key(), Witness::of(placement)));
            cuts.push(cut);
        }
        if cuts.is_empty() {
            return false;
        }
        let policy = self.placement_checks;
        let mut evidence =
            self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if policy == Some(&Policy::Discover) {
            for (cut, (.., witness)) in cuts.iter().zip(&answers) {
                crate::placement_checks::record_observed(
                    &mut evidence.checks,
                    cut.clone(),
                    witness.clone(),
                );
            }
        } else {
            for (file, offset, key, witness) in &answers {
                if !crate::placement_checks::admit_observed(policy, key, witness) {
                    return false;
                }
                if !evidence.hazard_keys.contains(key) {
                    let cut = session.placement_hazard_cut(*file, *offset);
                    if cut.verdict.is_err() || !evidence.hazard_lines.record(self, &cut, *key) {
                        return false;
                    }
                    evidence.hazard_keys.insert(*key);
                }
            }
        }
        let PlacementDiscovery { checks, groups, .. } = &mut *evidence;
        crate::placement_checks::admit_group(policy, checks, groups, cuts, true)
    }

    /// Use the same policy for direct placement and requalification.
    pub fn placement_options(&self) -> &PlacementOptions {
        static OFF: PlacementOptions = PlacementOptions::off();
        self.placement.unwrap_or(&OFF)
    }

    /// Records the dependency names relied on by one Kiln answer.
    pub fn record_placement_macros(&self, macros: &AssumedExternalMacros) {
        self.record_placement_macros_with(self.placement_options(), macros);
    }

    fn record_placement_macros_with(
        &self,
        options: &PlacementOptions,
        macros: &AssumedExternalMacros,
    ) {
        if !matches!(options.a5, A5ExternalMacroPolicy::DiscoverAll) {
            return;
        }
        let mut evidence =
            self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match macros {
            AssumedExternalMacros::None => {}
            AssumedExternalMacros::Known(names) => evidence.names.extend(names.iter().cloned()),
            AssumedExternalMacros::Unknown => evidence.unknown += 1,
        }
    }

    /// Records the provisional certificate or checks its closed arm set.
    pub fn certify_placement(
        &self,
        keys: impl FnOnce() -> Vec<Digest>,
        macros: &AssumedExternalMacros,
        arms: &AssumedObservedArms,
    ) -> bool {
        self.check_placement(self.placement_options(), self.placement_checks, keys, macros, arms)
    }

    fn check_placement(
        &self,
        options: &PlacementOptions,
        policy: Option<&crate::placement_checks::Policy<'_>>,
        keys: impl FnOnce() -> Vec<Digest>,
        macros: &AssumedExternalMacros,
        arms: &AssumedObservedArms,
    ) -> bool {
        self.record_placement_macros_with(options, macros);
        if policy.is_none() {
            return arms.is_none();
        }
        let keys = keys();
        let mut evidence =
            self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::placement_checks::admit(self, policy, &mut evidence.checks, &keys, macros, arms)
    }

    /// Returns the A5 dependencies gathered by the provisional map.
    pub fn take_placement_discovery(&self) -> PlacementDiscovery {
        let mut evidence =
            self.placement_discovery.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut taken = std::mem::take(&mut *evidence);
        std::mem::take(&mut taken.hazard_lines).fold(&mut taken.hazards);
        taken
    }

    pub(crate) fn file_names(
        &self,
    ) -> std::sync::MutexGuard<'_, crate::placement_checks::FileNames> {
        self.file_names.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Checks one external macro in this command under the observed-configuration
    /// assumption. The caller closes the evidence over the full database.
    pub fn external_macro_neutrality_with_a6(&self, name: &str) -> ExternalMacroNeutralityEvidence {
        let Some(record) = self.pp_record else {
            return ExternalMacroNeutralityEvidence {
                verdict: ExternalMacroNeutrality::Unknown(
                    kiln_driver::UnknownNeutralityReason::IncompleteRecord,
                ),
                assumptions: PlacementAssumptions::NONE,
                assumed_observed_arms: AssumedObservedArms::None,
                assumed_paste_products: kiln_driver::AssumedPasteProducts::None,
                unknown_provenance: vec![],
            };
        };
        kiln_driver::external_macro_neutrality_with_options(
            self.ast,
            self.sm,
            record,
            name,
            &PlacementOptions::off().with_a6_observed_configurations(true),
        )
    }
}

impl std::fmt::Debug for Unit<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Unit")
            .field("main_file", &self.main_file)
            .field("main_exposure", &self.main_exposure)
            .field("pp_record", &self.pp_record.is_some())
            .field("inputs", &self.inputs.len())
            .field("errors", &self.errors)
            .finish_non_exhaustive()
    }
}

/// Parses `observer`'s command with Kiln's front end in this process and
/// returns its shard for `phase` and `round` (`spec/model.md` §8.4).
///
/// `parse_observer_with` with the default options and a closure that does
/// nothing.
///
/// # Errors
///
/// As [`parse_observer_with`].
pub fn parse_observer(observer: &Observer, phase: Phase, round: u64) -> Result<Shard, String> {
    parse_observer_with(observer, phase, round, ParseOptions::default(), |_| ())
        .map(|(shard, _)| shard)
}

/// What a parse counts besides its inputs.
#[derive(Clone, Copy, Debug)]
struct Tally {
    /// The preprocessed tokens.
    tokens: u64,
    /// The inputs reached under a spelling other than their own on disk.
    respelled: u64,
}

/// The shard of `observer`'s parse: `parsed` is its inputs and its tally,
/// when it parsed. `inputs.respelled` is there only when it is not 0, so
/// that a shard on a volume that does not fold is what it was before it
/// (`spec/model.md` §8.4).
fn new_shard(
    observer: &Observer,
    phase: Phase,
    round: u64,
    outcome: Outcome,
    parsed: Option<(Vec<FileRef>, Tally)>,
) -> Shard {
    let (inputs, counters) = match parsed {
        Some((files, tally)) => {
            let mut counters = vec![
                Counter { name: "inputs.bytes".into(), value: files.iter().map(|f| f.size).sum() },
                Counter { name: "inputs.files".into(), value: files.len() as u64 },
            ];
            if tally.respelled != 0 {
                counters.push(Counter { name: "inputs.respelled".into(), value: tally.respelled });
            }
            counters.push(Counter { name: "pp.tokens".into(), value: tally.tokens });
            (Some(files), counters)
        }
        None => (None, Vec::new()),
    };
    Shard {
        observer: observer.id,
        phase,
        round,
        outcome,
        inputs,
        counters,
        digests: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

/// Parses `observer`'s command with Kiln's front end in this process;
/// when a parse happened, calls `f` on the finished unit (with errors or
/// without) before anything is dropped. Returns the shard for `phase` and
/// `round` and `f`'s result (`None`: no parse happened).
///
/// The front end runs `argv[0] -fsyntax-only -fkiln-reproducible-time
/// argv[1..]` (`spec/cdb.md` §6.1; a scanner name
/// `clang-scan-deps…` as `kiln`) through
/// `kiln_driver::front_end::run_front_end`, on a thread of its own, with
/// nothing rendered and nothing written, keeping what `options` asks for
/// and nothing else (the shard is the same whatever they are). The inputs are the source
/// manager's buffers read from disk and the paths the unit consulted
/// without entering them (`spec/model.md` §8.4 "Inputs").
///
/// The command's `directory` is passed per run to Kiln
/// (`FrontEndOptions::working_directory`, Kiln WP-2121): the process's
/// current directory is never changed, so several parses in different
/// directories may run concurrently in one process.
///
/// # Errors
///
/// Only a failure of the worker itself: an entry of the overlay names no
/// regular file, or names the file of another entry (before the parse);
/// the directory does not exist or is not a directory, an input cannot be
/// resolved to its real path, a consulted file cannot be read, a file
/// changed during the parse, the overlay failed the run (Kiln's
/// `FrontEndReport::overlay_failures`), the front end or `f` panicked, or
/// the front end's thread could not be started. Diagnostics about the
/// subject are a shard with status `diagnosed` or `rejected`.
pub fn parse_observer_with<R: Send>(
    observer: &Observer,
    phase: Phase,
    round: u64,
    options: ParseOptions<'_>,
    f: impl FnOnce(&Unit<'_>) -> R + Send,
) -> Result<(Shard, Option<R>), String> {
    parse_observer_hooked(observer, phase, round, options, f, |_| {}, None)
}

/// As [`parse_observer_with`], with optional physical error carets and typed
/// ambiguity candidate notes from Kiln. The shard's error count also includes
/// errors whose physical locations are unavailable.
///
/// # Errors
///
/// As [`parse_observer_with`].
pub fn parse_with_migration_diagnostics<R: Send>(
    observer: &Observer,
    phase: Phase,
    round: u64,
    options: ParseOptions<'_>,
    f: impl FnOnce(&Unit<'_>) -> R + Send,
    points: Option<&mut Vec<MigrationDiagnostic>>,
) -> Result<(Shard, Option<R>), String> {
    match points {
        None => parse_observer_with(observer, phase, round, options, f),
        Some(points) => {
            let mut capture = Capture::Points(std::mem::take(points));
            let result =
                parse_with_diagnostics(observer, phase, round, options, f, Some(&mut capture));
            if let Capture::Points(collected) = capture {
                *points = collected;
            }
            result
        }
    }
}

/// As [`parse_observer_with`], with optional diagnostic capture. Ladder
/// capture removes Kiln's error limit and records full instantiation chains.
/// No cut-short syntax tree reaches the caller.
///
/// # Errors
///
/// As [`parse_observer_with`].
pub fn parse_with_diagnostics<R: Send>(
    observer: &Observer,
    phase: Phase,
    round: u64,
    options: ParseOptions<'_>,
    f: impl FnOnce(&Unit<'_>) -> R + Send,
    capture: Option<&mut Capture>,
) -> Result<(Shard, Option<R>), String> {
    parse_observer_hooked(observer, phase, round, options, f, |_| {}, capture)
}

/// Why another unit may see the main file: by the job's options (`given`
/// is `Err`, `crate::main_file::given_main`), else by its paths (the one the
/// command names and its real path, a symbolic link resolved) and its module
/// declaration (`crate::main_file::exposed_by`); a path not known is refused.
fn main_exposure_of(
    given: &Result<Vec<u8>, &'static str>,
    main_file: Option<FileId>,
    ast: &Ast,
    buffers: &[(FileId, usize)],
    inputs: &[FileRef],
) -> Option<&'static str> {
    let given = match given {
        Ok(given) => given.as_slice(),
        Err(why) => return Some(why),
    };
    let real = main_file.and_then(|m| {
        let at = buffers.binary_search_by_key(&m, |&(f, _)| f).ok()?;
        Some(inputs[buffers[at].1].path.as_slice())
    });
    let paths: Vec<&[u8]> = real.map_or_else(Vec::new, |real| vec![given, real]);
    crate::main_file::exposed_by(&paths, crate::main_file::main_kind(ast))
}

thread_local! {
    static FRONTEND_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Observer front-end invocations made by this thread. A delta includes
/// loading retries and withheld reports, but no command rejected before
/// entering Kiln. Kiln runs the callback on a separate thread, so nested
/// parses are counted on that thread. Never used to decide a verdict.
pub fn observer_frontend_runs() -> u64 {
    FRONTEND_RUNS.get()
}

/// The inclusions of the record that the front end kept, if it kept one.
fn inclusions_of(fe: &FrontEnd<'_, '_>) -> Option<Inclusions> {
    let rec = fe.pp.record()?;
    let mut inc = Inclusions::from_record(rec, fe.sm, fe.interner, fe.main_file);
    if let Some(log) = fe.lookups {
        inc.search_origins.clone_from(&log.list_origins);
    }
    Some(inc)
}

/// [`parse_observer_with`] with a hook run on the finished front end
/// immediately before [`collect_inputs`] (used by tests to mutate a file
/// between parsing and input collection).
fn parse_observer_hooked<R: Send>(
    observer: &Observer,
    phase: Phase,
    round: u64,
    options: ParseOptions<'_>,
    f: impl FnOnce(&Unit<'_>) -> R + Send,
    before_collect: impl FnOnce(&FrontEnd<'_, '_>) + Send,
    mut points: Option<&mut Capture>,
) -> Result<(Shard, Option<R>), String> {
    if let Some(out) = &mut points {
        out.clear();
    }
    let capture = points.is_some();
    let ladder = matches!(points, Some(Capture::Ladder(_)));
    let shard = |outcome, parsed| new_shard(observer, phase, round, outcome, parsed);

    let (argv0, rest) = match utf8_command(&observer.command) {
        Ok(words) => words,
        Err(arg) => {
            return Ok((shard(rejected(&format!("argument `{arg}` is not UTF-8")), None), None));
        }
    };

    let (overlay, overlaid_real) = match overlay(options.overlay)? {
        Some((ovl, real)) => (Some(ovl), real),
        None => (None, Vec::new()),
    };
    let work_dir_path = resolve_work_dir(&observer.command.directory)?;

    let line = front_end_line(&rest);
    let program = program(&argv0);
    // `fe_options` disables response-file expansion (`response_files = false`),
    // so the driver sees `line` verbatim without reading any `@file`.
    let args = Args::parse_as(&program, &line);
    if let Some(flag) = not_modelled(&args) {
        return Ok((shard(rejected(&not_modelled_message(flag)), None), None));
    }
    if let Some(var) = kiln_switch_in_environment() {
        return Ok((shard(rejected(&switch_message(var)), None), None));
    }
    let main_given = crate::main_file::given_main(&args);
    let dir: &Path = &work_dir_path;
    let (program_ref, line_ref, overlay_ref) = (&program, &line, overlay.as_deref());
    let overlaid_real_ref: &[(Vec<u8>, Arc<[u8]>)] = &overlaid_real;
    let see = move |fe: &FrontEnd<'_, '_>| -> Result<Seen<R>, String> {
        before_collect(fe);
        let effective_dir = fe.sm.work_dir().dir().unwrap_or(dir);
        let (inputs, buffers, respelled) =
            collect_inputs(fe, effective_dir, overlay_ref, overlaid_real_ref)?;
        let tally = Tally { tokens: fe.tokens, respelled };
        if !fe.unit_end.is_complete() {
            // Only the ladder requests this callback. Bind diagnostics to
            // source buffers without touching a partial AST or PP tables.
            return Ok(Seen {
                inputs,
                tally,
                value: None,
                diagnostic_inputs: DiagnosticInputs::collect(fe, buffers, false),
            });
        }
        let lookups = Lookups::of(fe, || driver(program_ref, line_ref));
        let inclusions = inclusions_of(fe);
        let main_exposure = main_exposure_of(&main_given, fe.main_file, fe.ast, &buffers, &inputs);
        let outcome = |map: OutcomeMap<'_>| kiln_driver::outcome::unit_outcome(fe, map);
        let spelling = |ask: &mut dyn FnMut(&SpellingQuery<'_>)| ask(&spelling_query_of(fe));
        let name_dependencies = || NameDependencies::of(fe);
        let unit = Unit {
            ast: fe.ast,
            sm: fe.sm,
            oven: fe.oven,
            pp_record: fe.pp.record(),
            inclusions: inclusions.as_ref(),
            lookups: lookups.as_ref(),
            interner: fe.interner,
            lex: *fe.pp.lex_options(),
            parse_options: Some(fe.parse_options),
            token_starts: TokenStarts::default(),
            main_file: fe.main_file,
            main_exposure,
            buffers: &buffers,
            inputs: &inputs,
            errors: fe.diags.error_count(),
            placement: options.placement,
            placement_checks: options.placement_checks,
            fact_placement: options.fact_placement,
            one_policy: std::sync::OnceLock::new(),
            placement_discovery: std::sync::Mutex::default(),
            file_names: std::sync::Mutex::default(),
            outcome: Some(&outcome),
            spelling: Some(&spelling),
            ask_name_dependencies: Some(&name_dependencies),
            name_dependencies: std::sync::OnceLock::new(),
            literal_table: options.builtin_literals && fe.ast.modules.units.len() <= 1,
        };
        let value = Some(f(&unit));
        let diagnostic_inputs =
            capture.then(|| DiagnosticInputs::collect(fe, buffers, ladder)).flatten();
        Ok(Seen { inputs, tally, value, diagnostic_inputs })
    };
    FRONTEND_RUNS.set(observer_frontend_runs() + 1);
    let mut front = fe_options(options, overlay.clone(), work_dir_path.clone());
    if ladder {
        front.error_limit = Some(0);
        front.drain_inst_chains = true;
        front.call_on_cut_short = true;
    }
    let report = match run_front_end(&program, &line, front, see) {
        Ok(report) => report,
        Err(e @ (FrontEndError::NotSyntaxOnly | FrontEndError::NotOneInput)) => {
            return Ok((shard(rejected(&e.to_string()), None), None));
        }
        // `Panicked`, `Thread`, and any reason Kiln adds (`FrontEndError`
        // is `#[non_exhaustive]` at Kiln `4a83f6e3c`): a failure of the
        // worker until it is classified here.
        Err(e) => return Err(e.to_string()),
    };
    finish_parse(observer, phase, round, report, points)
}

fn spelling_query_of<'u>(fe: &'u FrontEnd<'_, '_>) -> SpellingQuery<'u> {
    SpellingQuery::of(|| SpellingSession::new(fe), fe.ast.symbols())
}

fn finish_parse<R>(
    observer: &Observer,
    phase: Phase,
    round: u64,
    mut report: kiln_driver::front_end::FrontEndReport<Result<Seen<R>, String>>,
    mut points: Option<&mut Capture>,
) -> Result<(Shard, Option<R>), String> {
    let shard = |outcome, parsed| new_shard(observer, phase, round, outcome, parsed);
    // "A run with any is void" (Kiln `FrontEndReport::overlay_failures`):
    // a lazy entry's content failed to load. Slip's entries are bytes, so
    // none is expected; a run with one is never a shard.
    if let Some((path, why)) = report.overlay_failures.first() {
        return Err(format!("the overlay's {} failed to load: {why}", path.display()));
    }
    if let Some(Capture::Ladder(unit)) = &mut points {
        unit.cut_short = !report.unit_end.is_complete();
        let seen = report.value.as_ref().and_then(|v| v.as_ref().ok());
        unit.collect(
            report.errors,
            &report.diagnostics,
            seen.map_or(&[][..], |s| &s.inputs),
            seen.and_then(|s| s.diagnostic_inputs.as_ref()),
        );
    }
    // The cut callback produced only input metadata (value: None).
    let stopped =
        if matches!(points, Some(Capture::Ladder(_))) && report.unit_end.cut_short().is_some() {
            report.value.take().transpose()?
        } else {
            None
        };
    let (errors, warnings, first_error, diagnostics, parsed) = unpack_report(report)?;
    let outcome = parse_outcome(
        u64::from(errors),
        u64::from(warnings),
        first_error.as_ref(),
        parsed.is_some(),
    )?;
    match parsed.or(stopped) {
        Some(seen) => {
            if outcome.status == Status::Diagnosed
                && let (Some(Capture::Points(out)), Some(inputs)) =
                    (points, &seen.diagnostic_inputs)
            {
                inputs.append_diagnostics(errors, &diagnostics, &seen.inputs, out);
            }
            Ok((shard(outcome, Some((seen.inputs, seen.tally))), seen.value))
        }
        None => Ok((shard(outcome, None), None)),
    }
}

type UnpackedReport<R> =
    (u32, u32, Option<FirstError>, Vec<kiln_diag::DiagRecord>, Option<Seen<R>>);

/// Extracts metadata and any completed parse value under Kiln WP-5444's
/// withhold contract: `Complete` yields `Some(seen)`, while
/// `Withheld::CutShort`, `Withheld::NotParsed`, and any future `Withheld`
/// variant fail closed as `None` (not parsed).
fn unpack_report<R>(
    mut report: kiln_driver::front_end::FrontEndReport<Result<Seen<R>, String>>,
) -> Result<UnpackedReport<R>, String> {
    let errors = report.errors;
    let warnings = report.warnings;
    let first_error = report.first_error.take();
    let diagnostics = std::mem::take(&mut report.diagnostics);
    let parsed = match report.into_value() {
        Ok(seen) => Some(seen?),
        Err(Withheld::CutShort(_) | Withheld::NotParsed | _) => None,
    };
    Ok((errors, warnings, first_error, diagnostics, parsed))
}

fn parse_outcome(
    errors: u64,
    warnings: u64,
    first: Option<&FirstError>,
    parsed: bool,
) -> Result<Outcome, String> {
    Ok(if errors == 0 {
        if !parsed {
            return Err("the front end did not parse and reported no error".into());
        }
        Outcome { status: Status::Ok, errors, warnings, message: String::new() }
    } else {
        let driver = first.and_then(|e| e.id).is_some_and(|id| id.name().starts_with("drv_"));
        let message = match first {
            Some(e) => match &e.at {
                Some(at) => format!("{}:{}:{}: {}", at.file, at.line, at.column, e.message),
                None => e.message.clone(),
            },
            None => format!("the front end reported {errors} errors and kept none"),
        };
        Outcome {
            status: if driver { Status::Rejected } else { Status::Diagnosed },
            errors,
            warnings,
            message: clip_message(&message).to_owned(),
        }
    })
}

struct Seen<R> {
    inputs: Vec<FileRef>,
    tally: Tally,
    value: Option<R>,
    diagnostic_inputs: Option<DiagnosticInputs>,
}

struct DiagnosticInputs {
    errors: u32,
    expansions: diagnostics::Expansions,
    by_buffer: BTreeMap<FileId, (usize, String)>,
}

impl DiagnosticInputs {
    fn collect(fe: &FrontEnd<'_, '_>, buffers: Buffers, ladder: bool) -> Option<Self> {
        let errors = fe.diags.error_count();
        // An error that is held or captured may still be rolled back before
        // the driver adds this engine's final count to the report.
        if errors == 0 || fe.diags.held_len() != 0 || fe.diags.captured_len() != 0 {
            return None;
        }
        let by_buffer = buffers
            .into_iter()
            .filter(|&(file, _)| fe.sm.load_report(file).is_clean())
            .map(|(file, index)| (file, (index, fe.sm.file_name(file).to_owned())))
            .collect();
        let expansions = if ladder {
            diagnostics::Expansions::collect(fe)
        } else {
            diagnostics::Expansions::default()
        };
        Some(Self { errors, expansions, by_buffer })
    }

    fn append_diagnostics(
        &self,
        total: u32,
        diagnostics: &[kiln_diag::DiagRecord],
        inputs: &[FileRef],
        out: &mut Vec<MigrationDiagnostic>,
    ) {
        // FileId belongs to one SourceManager. The completed driver report
        // also contains diagnostics from its own engine and may include
        // in-process module diagnostics. Its error total is a sum of each
        // engine's counts. The finished unit's stable count binds the
        // primary errors only when it accounts for the entire total.
        if self.errors == total {
            out.extend(diagnostics.iter().filter_map(|d| {
                use kiln_diag::{DiagId, Level};
                if !matches!(d.level, Level::Error | Level::Fatal) {
                    return None;
                }
                let primary = self.point(d, inputs)?;
                let candidates = if d.id == Some(DiagId::sema_ambiguous_reference) {
                    d.notes
                        .iter()
                        .filter(|note| note.id == Some(DiagId::note_ambiguous_candidate))
                        .map(|note| self.point(note, inputs))
                        .collect::<Option<Vec<_>>>()
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                Some(MigrationDiagnostic { primary, candidates })
            }));
        }
    }

    fn point(&self, d: &kiln_diag::DiagRecord, inputs: &[FileRef]) -> Option<DiagnosticPoint> {
        let loc = d.physical.loc()?;
        // Attribute a macro caret only when Kiln also reports it as the
        // exact written spelling.
        if d.physical.macro_chain().is_some_and(|chain| chain.spelling.as_ref() != Some(loc)) {
            return None;
        }
        let (input, loaded_path) = self.by_buffer.get(&loc.file)?;
        (loc.path == *loaded_path && u64::from(loc.offset) < inputs[*input].size)
            .then_some(DiagnosticPoint { input: *input, offset: loc.offset })
    }
}

/// Verifies that `directory` exists and is a directory and resolves it to an
/// absolute path for [`FrontEndOptions::working_directory`].
fn resolve_work_dir(directory: &[u8]) -> Result<PathBuf, String> {
    let dir = bytes_path(directory)?;
    let meta =
        std::fs::metadata(&dir).map_err(|e| format!("cannot enter {}: {e}", dir.display()))?;
    if !meta.is_dir() {
        return Err(format!("cannot enter {}: not a directory", dir.display()));
    }
    let work_dir = WorkDir::at(&dir).map_err(|e| format!("cannot enter {}: {e}", dir.display()))?;
    Ok(work_dir.dir().unwrap_or(&dir).to_path_buf())
}

/// The effective Kiln front-end recording switches derived from [`ParseOptions`]
/// (WP-482). Used both by [`fe_options`] and by recording-table tests so the
/// two cannot drift.
#[allow(clippy::struct_excessive_bools, reason = "mirrors Kiln FrontEndOptions recording switches")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectiveRecording {
    pub written_refs: bool,
    pub written_ref_keys: bool,
    pub decl_extents: bool,
    pub pp_record: bool,
    pub resolve_skipped_includes: bool,
    pub odr_uses: bool,
    pub lookups: bool,
}

impl ParseOptions<'_> {
    /// Returns the exact Kiln recording flags [`fe_options`] sets for `self`.
    pub const fn effective_recording(&self) -> EffectiveRecording {
        let written_refs = self.written || self.written_refs;
        EffectiveRecording {
            written_refs,
            written_ref_keys: written_refs && !self.no_written_ref_keys,
            decl_extents: self.written || self.decl_extents_only,
            pp_record: self.pp_record,
            resolve_skipped_includes: self.resolve_skipped_includes,
            odr_uses: self.odr_uses,
            lookups: self.lookups,
        }
    }
}

/// Kiln's options for `options`, with `overlay` (that of
/// `options.overlay`) and the run's `working_directory`.
///
/// `response_files` is turned off (`false`, Kiln WP-2411) so that a parse
/// never reads an `@file` response file that would be absent from the
/// shard's `inputs` (`slip_cdb::normalise` already expands response files
/// when building a plan).
fn fe_options(
    options: ParseOptions<'_>,
    overlay: Option<Arc<Overlay>>,
    working_directory: PathBuf,
) -> FrontEndOptions {
    let rec = options.effective_recording();
    let mut fe = FrontEndOptions::default();
    fe.response_files = false;
    fe.pp_record = rec.pp_record;
    fe.pp_record_resolve_skipped = rec.resolve_skipped_includes;
    // WP-180's `macro_walk` requires macro definitions, `#undef`s, push/pop
    // events, and condition reads, which `PpRecordScope::Structure` omits
    // (Kiln #976 / WP-3729). Request `-fkiln-pp-record=full` explicitly.
    fe.pp_record_scope = kiln_pp::PpRecordScope::Full;
    fe.written_refs = rec.written_refs;
    fe.written_ref_keys = rec.written_ref_keys;
    // Only when asked, so another parse is as before.
    if options.spelling_query {
        fe.written_ref_marks = true;
    }
    // Always explicit `Some(...)`, never `None` (WP-525 / Kiln WP-5473), so
    // the migrated codebase's command line cannot flip discard marks.
    fe.discard_marks = Some(options.discard_marks);
    fe.decl_extents = rec.decl_extents;
    fe.odr_uses = rec.odr_uses;
    fe.record_lookups = rec.lookups;
    fe.static_init_facts = options.start_up;
    fe.builtin_literals = options.builtin_literals;
    fe.working_directory = Some(working_directory);
    fe.overlay = overlay;
    fe.own_thread = !options.on_calling_thread;
    fe
}

/// Kiln's overlay of `entries` (`None` when there are none: the parse is
/// the parse without one). Each path must name an existing regular file
/// (Kiln `Overlay::replace`); two entries naming one file (one identity,
/// whatever the spelling: a symbolic or a hard link) are refused here,
/// since Kiln lets the second replace the first. Entries out of order or
/// repeated are refused too (the interface asks for them sorted, no two
/// equal).
type OverlaidReal = Vec<(Vec<u8>, Arc<[u8]>)>;

fn overlay(entries: &[(&[u8], Arc<[u8]>)]) -> Result<Option<(Arc<Overlay>, OverlaidReal)>, String> {
    if entries.is_empty() {
        return Ok(None);
    }
    let mut overlay = Overlay::new();
    let mut overlaid_real = Vec::with_capacity(entries.len());
    for (i, (path, bytes)) in entries.iter().enumerate() {
        let shown = String::from_utf8_lossy(path);
        if i > 0 && entries[i - 1].0 >= *path {
            return Err(format!(
                "overlay: {shown} is not after the entry before it (sorted, no two equal)"
            ));
        }
        let at = bytes_path(path)?;
        // A relative entry would be resolved against the process's
        // directory, not the command's, and could overlay a file the unit
        // never reads under that name (second review F7).
        if !at.is_absolute() {
            return Err(format!("overlay: {shown} is not an absolute path"));
        }
        overlay
            .replace(&at, Arc::clone(bytes))
            .map_err(|e| format!("overlay: cannot replace {shown}: {e}"))?;
        if overlay.len() != i + 1 {
            return Err(format!("overlay: {shown} and an entry before it are one file"));
        }
        let on_disk = slip_spelling::real_path(&at)
            .map_err(|e| format!("overlay: cannot resolve {shown}: {}", e.detail()))?;
        overlaid_real.push((path_bytes(&on_disk), Arc::clone(bytes)));
    }
    overlaid_real.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Some((Arc::new(overlay), overlaid_real)))
}

/// What the lookup log does not name (the `--embed-dir` directories, the
/// command's own search directories), from the front end's line as Kiln's
/// driver parses it, as `run_front_end` reads it (with `response_files` off).
fn driver(program: &str, line: &[String]) -> Driver {
    Driver::of(&Args::parse_as(program, line))
}

/// The message of a unit refused by [`kiln_switch_in_environment`].
pub fn switch_message(var: &str) -> String {
    format!("{var} is set: Slip does not parse under a Kiln check it does not model")
}

/// The message of a unit refused by [`not_modelled`].
fn not_modelled_message(flag: &str) -> String {
    format!("{flag} is not supported by Slip (spec/cdb.md §6.2)")
}

fn rejected(message: &str) -> Outcome {
    Outcome {
        status: Status::Rejected,
        errors: 1,
        warnings: 0,
        message: clip_message(message).to_owned(),
    }
}

/// One candidate input: its real path, size and digest, and the buffer it
/// came from (`None` for a consulted path read here).
type Candidate = (Vec<u8>, u64, Digest, Option<FileId>);

/// Each buffer that is an input, and the index of its entry.
type Buffers = Vec<(FileId, usize)>;

/// The unit's inputs (`spec/model.md` §8.4 "Inputs"), sorted by path and
/// unique, and each buffer among them with the index of its entry, sorted
/// by buffer. Every buffer's size and digest come directly from the bytes
/// Kiln read (`SourceManager::original_bytes`). For a consulted path that
/// is not a buffer (`#embed`, `__has_embed`), Kiln retains only its
/// 128-bit FNV-1a [`Content`] (`Consulted::content`), not the raw bytes:
/// an overlaid path uses the overlay's bytes and a disk path is read once
/// here for BLAKE3, and both are verified against `c.content` so that a
/// file changed between the parse and collection is rejected (`Err`)
/// rather than recorded with bytes the parse never saw (WP-148 item 2).
fn collect_inputs(
    fe: &FrontEnd<'_, '_>,
    directory: &Path,
    overlay: Option<&Overlay>,
    overlaid_real: &[(Vec<u8>, Arc<[u8]>)],
) -> Result<(Vec<FileRef>, Buffers, u64), String> {
    collect_record_inputs(fe.sm, fe.consulted, directory, overlay, overlaid_real)
}

fn collect_record_inputs(
    sm: &SourceManager,
    consulted: &[kiln_driver::front_end::Consulted],
    directory: &Path,
    overlay: Option<&Overlay>,
    overlaid_real: &[(Vec<u8>, Arc<[u8]>)],
) -> Result<(Vec<FileRef>, Buffers, u64), String> {
    let mut found: Vec<Candidate> = Vec::new();
    let mut respelled_paths = BTreeSet::<Vec<u8>>::new();
    for file in sm.file_ids() {
        let bytes = match sm.file_origin(file) {
            FileOrigin::Virtual | FileOrigin::Identified => continue,
            FileOrigin::Disk | FileOrigin::Overlay => sm.original_bytes(file).ok_or_else(|| {
                format!("buffer {} has no bytes although read from disk", sm.file_name(file))
            })?,
            // Only from a module file or a precompiled header: listed when
            // its file was read, else nothing read it.
            FileOrigin::Lazy => match sm.original_bytes(file) {
                Some(bytes) => bytes,
                None => continue,
            },
        };
        let (real, respelled) = real_path(directory, sm.file_name(file))?;
        if respelled {
            respelled_paths.insert(real.clone());
        }
        found.push((real, bytes.len() as u64, content_digest(&bytes), Some(file)));
    }
    let buffers_end = found.len();
    for c in consulted {
        let (real, respelled) = real_path(directory, &c.path)?;
        if respelled {
            respelled_paths.insert(real.clone());
        }
        // Kiln WP-3692 reports every `#embed` read in `fe.consulted` even when
        // the preprocessor also entered the file, and emits a second entry if
        // a path's content changed between reads. Cross-check against the
        // entered buffer's bytes (`found[..buffers_end]`) so an `#include` +
        // `#embed` race fails closed.
        if let Some((_, _, _, Some(buf))) = found[..buffers_end].iter().find(|(p, ..)| *p == real) {
            if let Some(bytes) = sm.original_bytes(*buf) {
                verify_consulted_content(&real, &bytes, c.content)?;
            }
            continue;
        }
        let (size, content) = if let Some(bytes) = &c.bytes {
            verify_consulted_content(&real, bytes, c.content)?;
            (bytes.len() as u64, content_digest(bytes))
        } else {
            match overlaid_bytes(overlay, overlaid_real, &real)? {
                Some(bytes) => {
                    verify_consulted_content(&real, &bytes, c.content)?;
                    (bytes.len() as u64, content_digest(&bytes))
                }
                None => read_consulted(&real, c.content)?,
            }
        };
        found.push((real, size, content, None));
    }
    let (inputs, buffers) = merge_inputs(found)?;
    Ok((inputs, buffers, respelled_paths.len() as u64))
}

/// Checks that `bytes` collected for consulted path `real` match the
/// [`Content`] (size and 128-bit FNV-1a digest) that Kiln recorded when
/// it read the file during parsing.
fn verify_consulted_content(
    real: &[u8],
    bytes: &[u8],
    seen: Option<Content>,
) -> Result<(), String> {
    if let Some(seen) = seen {
        let got = Content::of(bytes);
        if got != seen {
            return Err(format!(
                "{} changed during the parse: the front end read {} bytes (digest {:032x}), \
                 collection read {} bytes (digest {:032x})",
                String::from_utf8_lossy(real),
                seen.size,
                seen.digest,
                got.size,
                got.digest,
            ));
        }
    }
    Ok(())
}

/// The overlay's bytes for the file at `real`, if the overlay replaces it.
/// Looks up `real` in `overlaid_real` (the canonical on-disk real paths
/// resolved when the overlay was constructed before the parse) first so
/// that an atomic replacement on disk — even one that reuses another
/// overlaid file's freed inode — still maps `real` to its own overlaid
/// bytes; falls back to Kiln's identity-based `Overlay::resolve` for
/// distinct real paths that share an inode (hard links).
fn overlaid_bytes(
    overlay: Option<&Overlay>,
    overlaid_real: &[(Vec<u8>, Arc<[u8]>)],
    real: &[u8],
) -> Result<Option<Arc<[u8]>>, String> {
    let Some(overlay) = overlay else { return Ok(None) };
    if let Ok(i) = overlaid_real.binary_search_by_key(&real, |(p, _)| p.as_slice()) {
        return Ok(Some(Arc::clone(&overlaid_real[i].1)));
    }
    match overlay.resolve(&bytes_path(real)?, &mut DirCache::default()) {
        Resolved::Disk { replaced: Some(c), .. } | Resolved::Created { content: c, .. } => {
            c.bytes().map(Some).map_err(|e| {
                format!("the overlay's {} failed to load: {e}", String::from_utf8_lossy(real))
            })
        }
        _ => Ok(None),
    }
}

/// `found` sorted by path and made unique: two candidates of one path
/// that differ are a file that changed during the parse.
fn merge_inputs(mut found: Vec<Candidate>) -> Result<(Vec<FileRef>, Buffers), String> {
    found.sort_by(|a, b| a.0.cmp(&b.0));

    let mut inputs: Vec<FileRef> = Vec::with_capacity(found.len());
    let mut buffers: Buffers = Vec::new();
    for (path, size, content, file) in found {
        match inputs.last() {
            Some(last) if last.path == path => {
                if (last.size, last.content) != (size, content) {
                    return Err(format!(
                        "{} changed during the parse: two buffers of it differ",
                        String::from_utf8_lossy(&path)
                    ));
                }
            }
            _ => inputs.push(FileRef { path, size, content }),
        }
        if let Some(file) = file {
            buffers.push((file, inputs.len() - 1));
        }
    }
    buffers.sort_unstable();
    Ok((inputs, buffers))
}

/// The size and digest of a consulted file (`real`: its real path), read
/// here once and verified against Kiln's recorded `seen` [`Content`]: Kiln
/// keeps only the 128-bit FNV-1a [`Content`] of an `#embed` resource or a
/// `__has_embed` hit, not its raw bytes. Failing to read it or a content
/// mismatch is `Err`.
fn read_consulted(real: &[u8], seen: Option<Content>) -> Result<(u64, Digest), String> {
    let bytes = std::fs::read(bytes_path(real)?)
        .map_err(|e| format!("cannot read {}: {e}", String::from_utf8_lossy(real)))?;
    verify_consulted_content(real, &bytes, seen)?;
    Ok((bytes.len() as u64, content_digest(&bytes)))
}

/// `name` resolved against `directory`, then to its real path, spelled
/// as its directories list it (`spec/model.md` §8.4 "Inputs",
/// `spec/edits.md` §2.1 "One spelling"); and whether that spelling is not
/// the one `canonicalize` kept (the name reached the file under another
/// case or normalisation: `inputs.respelled`).
fn real_path(directory: &Path, name: &str) -> Result<(Vec<u8>, bool), String> {
    let spelled = directory.join(name);
    // canonicalize: first half of real_path to count inputs.respelled (spec/edits.md §2.1)
    let real = std::fs::canonicalize(&spelled)
        .map_err(|e| format!("cannot resolve {}: {e}", spelled.display()))?;
    let real = path_bytes(&real);
    let on_disk = slip_spelling::disk()
        .on_disk(&real)
        .map_err(|e| format!("cannot resolve {}: {}", spelled.display(), e.detail()))?;
    let respelled = on_disk != real;
    Ok((on_disk, respelled))
}

#[cfg(unix)]
fn path_bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(not(unix))]
fn path_bytes(p: &Path) -> Vec<u8> {
    p.to_string_lossy().into_owned().into_bytes()
}

#[cfg(unix)]
#[allow(clippy::unnecessary_wraps, reason = "fallible on other platforms")]
fn bytes_path(b: &[u8]) -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStrExt;
    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(b)))
}

#[cfg(not(unix))]
fn bytes_path(b: &[u8]) -> Result<PathBuf, String> {
    std::str::from_utf8(b)
        .map(PathBuf::from)
        .map_err(|_| format!("path {} is not UTF-8", String::from_utf8_lossy(b)))
}

#[cfg(test)]
use crate::case_scratch;

#[cfg(test)]
mod tests {
    mod expansion;
    use std::sync::Arc;

    use slip_model::hash::content_digest;
    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

    use super::{ParseOptions, merge_inputs, parse_observer_hooked, path_bytes, read_consulted};

    // The outcome tier reads only Ok images. Kiln withholds an
    // incomplete result even if its error count happens to be zero.
    #[test]
    fn wp486_incomplete_without_errors_is_not_an_ok_image() {
        assert!(super::parse_outcome(0, 0, None, false).is_err());
    }

    #[test]
    fn wp486_complete_with_errors_is_not_an_ok_image() {
        let report = super::parse_outcome(1, 0, None, true).unwrap();
        assert_ne!(report.status, Status::Ok);
    }

    fn test_dir(name: &str) -> super::case_scratch::Scratch {
        super::case_scratch::Scratch::in_test_root_or_temp(&format!("slip-kiln-parse-unit-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap()
    }

    fn test_observer(dir: &std::path::Path, argv: &[&str]) -> Observer {
        Observer {
            id: Digest([7; 32]),
            command: Command {
                directory: path_bytes(dir),
                argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    fn ladder_parse(source: &str, name: &str) -> (super::diagnostics::UnitEvidence, bool) {
        use super::diagnostics::{Capture, UnitEvidence};
        let dir = test_dir(name);
        std::fs::write(dir.join("main.cpp"), source).unwrap();
        let obs = test_observer(&dir, &["c++", "-std=c++23", "-ferror-limit=1", "main.cpp"]);
        let mut capture = Capture::Ladder(UnitEvidence::default());
        let (shard, walked) = super::parse_with_diagnostics(
            &obs,
            Phase::Verify,
            1,
            ParseOptions::default(),
            |_| (),
            Some(&mut capture),
        )
        .unwrap();
        let Capture::Ladder(data) = capture else { unreachable!() };
        assert_eq!(shard.outcome.status, Status::Diagnosed, "{:?}", shard.outcome);
        assert_eq!(shard.outcome.errors, data.diagnostics.len() as u64);
        for site in data.diagnostics.iter().flat_map(|d| &d.sites) {
            assert_eq!(site.file.content, content_digest(source.as_bytes()));
            assert!(shard.inputs.as_ref().unwrap().contains(&site.file));
        }
        (data, walked.is_some())
    }

    #[test]
    fn wp465_records_all_errors_despite_the_command_limit() {
        use super::diagnostics::Kind;
        use std::fmt::Write;
        let mut source = String::new();
        for i in 0..25 {
            writeln!(source, "int a{i} = gone_{i};").unwrap();
        }
        let (data, walked) = ladder_parse(&source, "ladder-limit");
        assert!(walked && !data.cut_short);
        assert_eq!(data.diagnostics.len(), 25);
        for (i, diagnostic) in data.diagnostics.iter().enumerate() {
            let expected = source.find(&format!("gone_{i};")).unwrap();
            assert!(
                diagnostic.sites.iter().any(|s| s.kind == Kind::Caret && s.lo as usize == expected),
                "{diagnostic:?}"
            );
        }
    }

    #[test]
    fn wp465_full_drain_chain_and_written_subject() {
        use super::diagnostics::Kind;
        let source = "void send(int*); void send(char*);\n\
            template<class T> void inner(T t) { send(t); }\n\
            template<class T> auto outer(T t) { inner(t); return 0; }\n\
            int value = outer(1);\n";
        let (data, walked) = ladder_parse(source, "ladder-drain");
        assert!(walked && !data.cut_short);
        let sites = &data.diagnostics[0].sites;
        let at = |text| u32::try_from(source.find(text).unwrap()).unwrap();
        assert!(
            sites
                .iter()
                .any(|s| s.kind == Kind::Subject && s.lo == at("send(t)") && s.hi == s.lo + 4),
            "{sites:?}"
        );
        let frames: Vec<_> = sites.iter().filter(|s| s.kind == Kind::Frame).map(|s| s.lo).collect();
        assert_eq!(frames, [at("inner(t)"), at("outer(1)")]);
    }

    #[test]
    fn wp465_fatal_retains_evidence_without_exposing_partial_unit() {
        let source = "int a = gone;\n#include \"absent.h\"\nint b = unseen;\n";
        let (data, walked) = ladder_parse(source, "ladder-fatal");
        assert!(data.cut_short && !walked);
        assert_eq!(data.diagnostics.len(), 2, "{data:?}");
        assert!(data.diagnostics[0].sites.iter().any(|site| site.lo == 8));
    }

    #[test]
    fn wp465_foreign_engine_error_total_discards_sites_but_keeps_errors() {
        use kiln_diag::{Diag, DiagEngine, DiagId, DiagOptions, MemorySink, diag_records};
        use kiln_source::{SourceManager, Span};
        let dir = test_dir("wp465-engine");
        let path = dir.join("unit.cpp");
        std::fs::write(&path, b"a b").unwrap();
        let sm = SourceManager::new();
        let file = sm.load_file(&path).unwrap();
        let sink = MemorySink::new();
        let options = DiagOptions::default();
        let engine = DiagEngine::new(&sm, &options, sink.clone());
        engine.emit(
            Diag::new(DiagId::sema_ambiguous_reference, Span::empty(sm.loc(file, 0))).arg("a"),
        );
        let records = diag_records(&sm, &options, &sink.take());
        let source = super::DiagnosticInputs {
            errors: 1,
            expansions: super::diagnostics::Expansions::default(),
            by_buffer: [(file, (0, sm.file_name(file).to_owned()))].into(),
        };
        let inputs =
            [FileRef { path: path_bytes(&path), size: 3, content: content_digest(b"a b") }];
        let mut same = super::diagnostics::UnitEvidence::default();
        same.collect(1, &records, &inputs, Some(&source));
        assert!(!same.diagnostics[0].sites.is_empty());
        // Model an unrelated engine reusing the very same file id.
        let mut mixed = super::diagnostics::UnitEvidence::default();
        mixed.collect(2, &[records[0].clone(), records[0].clone()], &inputs, Some(&source));
        assert_eq!(mixed.diagnostics.len(), 2);
        assert!(mixed.diagnostics.iter().all(|d| d.sites.is_empty()));
    }

    #[test]
    fn verify_snapshot_keeps_miss_frames_and_preprocessing() {
        let root = test_dir("completed");
        let src = r"
            template<class T> struct Pick { using type = T; };
            template<class T> using pick_t = typename Pick<T>::type;
            template<class T> void pick(T, pick_t<T> *) {}
            void pick(...) {}
            #define ARG 1
            void use() { pick(0, ARG); }
            template<class...> using Void = void;
            template<class T> T &&dv();
            struct Agg { using X = Agg; };
            template<class T, class = void> struct P {};
            template<class T> struct P<T, Void<decltype(dv<T *>()->~X())>> {};
            P<int> probe;
            // An attempt that makes a closure commits no key; its miss is a discarded one.
            template<class T, class L = decltype([]{})> auto miss(int) -> typename T::missing;
            template<class T> long miss(...);
            inline int m = sizeof(miss<Agg>(0));
        ";
        std::fs::write(root.join("main.cpp"), src).unwrap();
        let o = test_observer(&root, &["clang++", "-std=c++20", "main.cpp"]);
        for discard_marks in [true, false] {
            let options = ParseOptions {
                pp_record: true,
                written: true,
                discard_marks,
                ..Default::default()
            };
            let (shard, value) = super::parse_observer_with(&o, Phase::Map, 0, options, |unit| {
                let refs = &unit.ast().written_refs;
                assert_eq!(refs.subst_discard_marked_len() > 0, discard_marks);
                assert!(
                    refs.spec_misses()
                        .iter()
                        .any(|m| m.frame == kiln_ast::written_refs::SpecMissFrame::DiscardedNoKey)
                );
                (
                    unit.verify_snapshot().unwrap(),
                    refs.spec_misses().to_vec(),
                    unit.private_main_file(),
                )
            })
            .unwrap();
            let (bytes, misses, main) = value.unwrap();
            let inputs = shard.inputs.unwrap();
            let loaded = super::with_verify_snapshot(&o, &inputs, &bytes, |unit| {
                assert_eq!(unit.ast().written_refs.spec_misses(), misses);
                assert_eq!(unit.private_main_file(), main);
                assert_eq!(unit.real_path(main.unwrap()), Some(inputs[0].path.as_slice()));
                assert!(unit.pp_record().is_some());
                // No comparison reads the independent discarded-only marks (§18.14.14).
            });

            assert!(loaded.is_some());
            assert!(
                super::with_verify_snapshot(&o, &inputs, &bytes[..bytes.len() - 1], |_| ())
                    .is_none()
            );
        }
    }

    #[test]
    fn wp438_uses_only_typed_candidate_notes_for_ambiguity() {
        use kiln_diag::{Diag, DiagEngine, DiagId, DiagOptions, MemorySink, diag_records};
        use kiln_source::{SourceManager, Span};
        use slip_model::DiagnosticPoint;

        let dir = test_dir("ambiguity-note");
        let path = dir.join("note.cpp");
        let source = "a b c";
        std::fs::write(&path, source).unwrap();
        let sm = SourceManager::new();
        let name = path.to_str().unwrap();
        let file = sm.load_file(&path).unwrap();
        let span = |offset| Span::empty(sm.loc(file, offset));
        let sink = MemorySink::new();
        let options = DiagOptions::default();
        let engine = DiagEngine::new(&sm, &options, sink.clone());
        engine.emit(
            Diag::new(DiagId::sema_ambiguous_reference, span(0))
                .arg("a")
                .with_note(Diag::new(DiagId::note_ambiguous_candidate, span(2)).arg("b"))
                .with_note(Diag::text_note("related context only", span(4))),
        );
        let diagnostics = diag_records(&sm, &options, &sink.take());
        assert_eq!(diagnostics[0].notes.len(), 2);
        let capture = super::DiagnosticInputs {
            errors: 1,
            expansions: super::diagnostics::Expansions::default(),
            by_buffer: [(file, (0, name.to_owned()))].into(),
        };
        let input = FileRef {
            path: path_bytes(&path),
            size: source.len() as u64,
            content: content_digest(source.as_bytes()),
        };
        let mut out = Vec::new();
        capture.append_diagnostics(1, &diagnostics, &[input], &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].primary, DiagnosticPoint { input: 0, offset: 0 });
        assert_eq!(out[0].candidates, [DiagnosticPoint { input: 0, offset: 2 }]);
    }

    // spec/model.md §8.4 "Inputs" (WP-066): two buffers of one real path
    // that differ are `Err`; the same bytes twice are one entry. A file
    // cannot be made to change between two reads of one parse from
    // outside Kiln, so the rule is checked here, on the candidates.
    #[test]
    fn s8_4_inputs_a_file_changed_during_the_parse_is_err() {
        let one = content_digest(b"one");
        let two = content_digest(b"two");
        let path = b"/t/h.h".to_vec();
        let same = vec![(path.clone(), 3, one, None), (path.clone(), 3, one, None)];
        let (inputs, _) = merge_inputs(same).expect("one file read twice");
        assert_eq!(inputs.len(), 1);
        let changed = vec![(path.clone(), 3, one, None), (path, 3, two, None)];
        let e = merge_inputs(changed).unwrap_err();
        assert!(e.contains("changed during the parse"), "{e}");
    }

    // spec/model.md §8.4 "Inputs": a consulted path that cannot be read
    // here (a directory, a file gone since Kiln read it) is `Err`.
    #[test]
    fn s8_4_inputs_unreadable_consulted_path_is_err() {
        // test-scratch: never written: this checks a read failure on the directory itself.
        let dir = std::env::temp_dir();
        let e = read_consulted(&path_bytes(&dir), None).unwrap_err();
        assert!(e.starts_with("cannot read "), "{e}");
        // test-scratch: never written: this basename is used only to test a failed read.
        let gone = dir.join(format!("slip-kiln-gone-{}", std::process::id()));
        let e = read_consulted(&path_bytes(&gone), None).unwrap_err();
        assert!(e.starts_with("cannot read "), "{e}");
    }

    // Kiln WP-4773 (272), WP-4788 (273), WP-4760 (274, `DeclExtent::order_exempt`)
    // WP-4786 (275, dependent range-for routes, rows and known divergences),
    // WP-4833 (276, `VarData::local_index`), WP-3930 (277,
    // `DeclExtent::locus`), WP-4869 (278,
    // `TemplateTables::dependent_member_found`), WP-4920 (279,
    // `DiagId::sema_using_decl_empty_pack`), WP-4929 (280,
    // `Sema::std_non_addr_warned`), WP-4832 (281), WP-4927 (282), WP-4854
    // (283), WP-4883 (284), WP-4907 (285), WP-4858 (286), WP-4901 (287),
    // WP-4931 (288), WP-4859 (289), WP-4913 (290), WP-4828 (291), WP-4899
    // (292), WP-4790 (293), WP-4967 (294), WP-4966 (295), WP-4986 (296),
    // WP-4976 (297, `SourceManager::volatile_locs`), WP-4996 (298, the
    // `VarInit` and `ConstexprBody` keys and regions), WP-4987 (299, the
    // instantiation caller events), WP-5018 (300,
    // `TemplState::fn_spec_eval_miss`), WP-5035 (301, the skipped
    // `TemplState::nttp_default_parse`, schema hash only), WP-4999 (302,
    // the linked `CallerEvent::Inst` sets), WP-5037 (303,
    // `WrittenRefs::member_default_spec_owners`), WP-5026 (304,
    // `TemplState::extent_miss`), WP-5034 (305, the skipped
    // `PpRecord::arg_pos`, schema hash only), WP-5043 (306, the
    // preprocessing record's fate logs), WP-5033 (307,
    // `TemplState::exc_spec_miss`), WP-5002 (308, the Sema scratch field
    // `delayed_diag_seq`, schema hash only), WP-5001 (309, the passed
    // `Deduction` step identities) and WP-5071 (310, the
    // `sema_using_dependent_value_is_type` diagnostic id, schema hash only),
    // WP-5087 (311, the made-by links of template-keyed rows), WP-5068
    // (312, `TemplState::sat_memo_miss`), WP-5075 (313,
    // `TemplState::body_miss`), WP-5062 (314,
    // `Sema::nns_shadowed_typedef`), WP-5114 (315, the dependent-call
    // record; 316, the transient held-region flag), WP-5118 (317, the
    // substitution keys' spelling records), WP-5127 (318,
    // `OverloadCandidateSet::dm_discarded`), and WP-5121 (319, the graph of
    // late-charge waits in `TemplState::late`), WP-5142 (320, late selection
    // bits and marks), WP-5133 (321, ODR-use driver options), WP-5134
    // (322, pattern friend identity), WP-5141 (323, ODR-use records),
    // WP-4972 (324, `_Pragma` operand fates), WP-5182 (325, conditional
    // provenance), WP-5183 (326, skipped include guard proofs), and
    // WP-5013 (327, selected-constructor rows), WP-4977 (328, immediate
    // escalation diagnostic), WP-5197 (329, converted dependent alias arguments),
    // WP-5196 (330, skipped probes in the include lookup log), WP-5249
    // (331, ADL reach on dependent patterns), WP-5243 (332, template-id
    // recognition), WP-5217 (333, conditional placement checks), and
    // WP-5271 (334, skipped includes and guard re-entry evidence), WP-5165
    // (335, selection coverage), WP-5232 (336, deduction input provenance),
    // WP-5094/WP-5084/WP-5301/WP-5380 (337..345, satisfaction/constexpr
    // evidence and transitive skipped-include closure), WP-5417 (346,
    // recorded using-directive call and operator candidates),
    // WP-5437 (347..349, compiler-run operator lookup rows and named gaps),
    // WP-5447 (350, written-site diagnostics), WP-5450 (351, formed type of
    // class/alias template-id rows), WP-5479 (352, substitution-account
    // delegation roles and attempt-evidence policy "6"), WP-5530 (353,
    // the check of `template` after `.` or `->`), WP-5764 (362, the
    // definition-only routes of member-access qualifiers), WP-5596
    // (363, the lexical lists), WP-6214, WP-5689, WP-5560 and WP-6249
    // (up to 401: checks judged before, elaborated tag names, the operands
    // of `^^`, and the requirement that a skipped place stands behind),
    // WP-5770 (402, what an instantiation finds in the object's class for the
    // first name of a qualifier), WP-6254 (403, where a key's counted
    // misses stand), WP-5599 (404, the skipped stack of evaluation
    // contexts, schema hash only), WP-6279 (405, three diagnostic ids),
    // WP-5941 (409, where a private module fragment begins), WP-6441 (410,
    // the kept braces of a list), WP-5584 (411, the evaluator's memo key),
    // WP-6865 (413, the places an argument-dependent lookup left unsearched),
    // WP-5787 (414, the attributes that were dropped and what pragmas and
    // file-scope `asm` can do), WP-6895 (415, a pragma that names a symbol
    // and changed no declaration), WP-6909 (416, the classes that a
    // recording notes, schema hash only), WP-6958 (417, the warning for
    // a macro right after a literal, schema hash only), WP-6967 (418, the
    // completeness checks that wait for the end of the unit), and WP-6973
    // (419, the functions that refer to such a check).
    fn pch_load_note(base: &std::path::Path, pch_path: &std::path::Path) -> String {
        use std::io;
        use std::sync::{Arc, Mutex};

        use kiln_driver::{Io, SharedWriter};

        struct Capture(Arc<Mutex<Vec<u8>>>);
        impl io::Write for Capture {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let buf = Arc::new(Mutex::new(Vec::new()));
        let user = base.join("u.cpp");
        std::fs::write(&user, "int f(P p) { return p.member; }\n").unwrap();
        let args: Vec<String> = [
            "-v",
            "-std=c++20",
            "-fkiln-reproducible-time",
            "-fsyntax-only",
            "-fkiln-pch-snapshot=load",
            "-include-pch",
            pch_path.to_str().unwrap(),
            user.to_str().unwrap(),
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let io = Io {
            stdout: Box::new(io::sink()),
            stderr: SharedWriter::new(Capture(Arc::clone(&buf))),
            stdin: Box::new(io::empty()),
        };
        let code = kiln_driver::run_as("kiln++", &args, io);
        let out = String::from_utf8_lossy(&buf.lock().unwrap()).into_owned();
        assert_eq!(code, 0, "kiln load failed: {out}");
        out
    }

    fn rewrite_pch_snapshot_section(pch: &[u8], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        use std::fmt::Write as _;

        let at = pch.windows(5).position(|w| w == b"\nend ").expect("end line");
        let text_end = at + 1 + pch[at + 1..].iter().position(|&b| b == b'\n').unwrap() + 1;
        let text = std::str::from_utf8(&pch[..=at]).unwrap();
        let mut sections = kiln_pp::bmi::read_sections(&pch[text_end..]).unwrap();
        let snap = sections
            .iter_mut()
            .find(|s| s.tag == kiln_pp::bmi::SECTION_SNAPSHOT)
            .expect("snapshot section");
        edit(&mut snap.bytes);
        let block = kiln_pp::bmi::write_sections(&sections);
        let mut out = String::new();
        for line in text.lines() {
            if line.starts_with("image ") {
                let _ = writeln!(
                    out,
                    "image {}\t{:016x}",
                    block.len(),
                    kiln_pp::bmi::block_checksum(&block)
                );
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        let sum = kiln_pp::bmi::checksum(out.as_bytes());
        let _ = writeln!(out, "end {sum:016x}");
        let mut rewritten = out.into_bytes();
        rewritten.extend_from_slice(&block);
        rewritten
    }

    #[test]
    fn wp291_pch_snapshot_header() {
        let base = test_dir("pch-419");
        let input = base.join("p.hpp");
        let output = base.join("p.pch");
        std::fs::write(&input, "struct P { int member; };\n").unwrap();
        crate::tree::run_kiln(&[
            "-std=c++20",
            "-fkiln-reproducible-time",
            "-x",
            "c++-header",
            input.to_str().unwrap(),
            "-o",
            output.to_str().unwrap(),
        ])
        .expect("write PCH");
        let bytes = std::fs::read(&output).unwrap();
        let marker = b"KILNSNAP";
        let offset =
            bytes.windows(marker.len()).position(|w| w == marker).expect("snapshot section");
        let header = &bytes[offset + marker.len()..];
        assert_eq!(&header[..4], &419u32.to_le_bytes());
        assert_eq!(&header[4..12], &0x6777_e5bf_4d03_1d38u64.to_le_bytes());
        let policy = b"destructor written types";
        assert!(header.windows(policy.len()).any(|window| window == policy));
        // The attempt-evidence policy is "6" since format 352 (WP-548). Verify that
        // the current PCH is loaded while stale format 418 and policy "5"
        // snapshots are not reused.
        let attempt_policy = b"written-reference attempt evidence";
        assert!(
            header.windows(attempt_policy.len()).any(|window| window == attempt_policy),
            "attempt-evidence policy component"
        );

        let fresh_note = pch_load_note(&base, &output);
        assert!(
            fresh_note.contains("snapshot matches; restoring it"),
            "expected current format 419 PCH to be used, got:\n{fresh_note}"
        );

        let old_pch = base.join("p_old_418.pch");
        let stale_ver = rewrite_pch_snapshot_section(&bytes, |sec| {
            sec[8..12].copy_from_slice(&418u32.to_le_bytes());
        });
        std::fs::write(&old_pch, &stale_ver).unwrap();
        let old_ver_note = pch_load_note(&base, &old_pch);
        assert!(
            old_ver_note.contains("not used: its section has format version 418, expected 419")
                && !old_ver_note.contains("snapshot matches; restoring it"),
            "expected stale format 418 PCH not to be reused, got:\n{old_ver_note}"
        );

        let old_pol_pch = base.join("p_old_pol5.pch");
        let stale_pol = rewrite_pch_snapshot_section(&bytes, |sec| {
            let pos = sec
                .windows(attempt_policy.len())
                .position(|window| window == attempt_policy)
                .expect("attempt-evidence policy component");
            // Policy value follows varint len (`1`) + b"6".
            let len_idx = pos + attempt_policy.len();
            assert_eq!(sec[len_idx], 1, "expected 1-byte attempt-evidence policy value");
            let val_idx = len_idx + 1;
            assert_eq!(sec[val_idx], b'6', "expected attempt-evidence policy \"6\"");
            sec[val_idx] = b'5';
        });
        std::fs::write(&old_pol_pch, &stale_pol).unwrap();
        let old_pol_note = pch_load_note(&base, &old_pol_pch);
        assert!(
            old_pol_note.contains("snapshot not used: written-reference attempt evidence differs")
                && !old_pol_note.contains("snapshot matches; restoring it"),
            "expected stale policy \"5\" PCH not to be reused, got:\n{old_pol_note}"
        );
    }

    // spec/model.md §8.4 (WP-173 item 4): a module declaration image at the
    // preceding incompatible format is refused, and the current format imports.
    #[test]
    fn wp173_old_module_image_version_is_refused() {
        use std::io;

        use kiln_driver::{Io, SharedWriter};

        let base = test_dir("old-image");
        let iface = base.join("m.cppm");
        let user = base.join("u.cpp");
        let pcm = base.join("m.pcm");
        let old_pcm = base.join("m_old.pcm");
        std::fs::write(&iface, "export module m;\nexport int v = 42;\n").unwrap();
        std::fs::write(&user, "import m;\nint f() { return v; }\n").unwrap();

        let precompile_args: Vec<String> = [
            "-std=c++20",
            "-fkiln-bmi-image",
            "-fkiln-reproducible-time",
            "--precompile",
            iface.to_str().unwrap(),
            "-o",
            pcm.to_str().unwrap(),
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let io = Io {
            stdout: Box::new(io::sink()),
            stderr: SharedWriter::new(io::sink()),
            stdin: Box::new(io::empty()),
        };
        let code = kiln_driver::run_as("kiln++", &precompile_args, io);
        assert_eq!(code, 0, "precompiling module interface failed");

        let bytes = std::fs::read(&pcm).unwrap();
        assert_eq!(&bytes[8..12], &4u32.to_le_bytes(), "expected current capsule format 4");
        let mut capsule = kiln_pp::bmi::read(&bytes).unwrap();
        let img = capsule
            .sections
            .iter_mut()
            .find(|s| s.tag == kiln_pp::bmi::SECTION_IMAGE)
            .expect("precompiled module carries SECTION_IMAGE");
        assert_eq!(&img.bytes[..4], &301u32.to_le_bytes(), "expected current image format 301");

        let parse_with_pcm = |pcm_path: &std::path::Path| {
            let fmod = format!("-fmodule-file=m={}", pcm_path.display());
            let obs =
                test_observer(&base, &["c++", "-std=c++20", "-fkiln-bmi-image", &fmod, "u.cpp"]);
            super::parse_observer(&obs, Phase::Map, 3).expect("parse_observer")
        };

        let good = parse_with_pcm(&pcm);
        assert_eq!(good.outcome.status, Status::Ok, "{:?}", good.outcome);
        assert_eq!(good.outcome.errors, 0, "{:?}", good.outcome);

        // Kiln image format is 301. Since Kiln
        // WP-5111, a source capsule with an incompatible declaration image
        // replays its source instead of diagnosing, while a truncated image
        // section that bypasses the header gate still fails in sema with
        // `unsupported version`.
        img.bytes[..4].copy_from_slice(&300u32.to_le_bytes());
        std::fs::write(&old_pcm, kiln_pp::bmi::write(&capsule)).unwrap();
        let replayed = parse_with_pcm(&old_pcm);
        assert_eq!(replayed.outcome.status, Status::Ok, "{:?}", replayed.outcome);
        assert_eq!(replayed.outcome.errors, 0, "{:?}", replayed.outcome);

        let img = capsule
            .sections
            .iter_mut()
            .find(|s| s.tag == kiln_pp::bmi::SECTION_IMAGE)
            .expect("precompiled module carries SECTION_IMAGE");
        img.bytes = 300u32.to_le_bytes().to_vec();
        std::fs::write(&old_pcm, kiln_pp::bmi::write(&capsule)).unwrap();
        let bad = parse_with_pcm(&old_pcm);
        assert_eq!(bad.outcome.status, Status::Diagnosed, "{:?}", bad.outcome);
        assert!(bad.outcome.errors >= 1, "{:?}", bad.outcome);
        assert!(
            bad.outcome.message.contains("unsupported version"),
            "expected unsupported version refusal, got {:?}",
            bad.outcome
        );
    }

    // WP-148 item 2 (F9): modifying an included header on disk between the
    // parse and `collect_inputs` leaves the shard recording the parsed bytes
    // (from `SourceManager::original_bytes`), never the mutated disk bytes.
    #[test]
    fn s8_4_inputs_buffer_mutated_before_collect_records_parsed_bytes() {
        let dir = test_dir("buf-mut");
        let header = dir.join("h.h");
        let parsed_bytes = b"int x = 1;\n";
        let mutated_bytes = b"int x = 99999;\n";
        std::fs::write(&header, parsed_bytes).unwrap();
        std::fs::write(dir.join("main.cpp"), "#include \"h.h\"\nint y = x;\n").unwrap();
        let obs = test_observer(&dir, &["c++", "-std=c++23", "main.cpp"]);
        let header_hook = header.clone();
        let (shard, _) = parse_observer_hooked(
            &obs,
            Phase::Map,
            0,
            ParseOptions::default(),
            |_| (),
            move |_| {
                std::fs::write(&header_hook, mutated_bytes).unwrap();
            },
            None,
        )
        .expect("buffer bytes come from SourceManager");
        assert_eq!(shard.outcome.status, Status::Ok);
        let inputs = shard.inputs.expect("inputs");
        let h_path = path_bytes(&header);
        let h_ref = inputs.iter().find(|f| f.path == h_path).expect("header input");
        assert_eq!(h_ref.size, parsed_bytes.len() as u64);
        assert_eq!(h_ref.content, content_digest(parsed_bytes));
        assert_ne!(h_ref.content, content_digest(mutated_bytes));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // WP-148 item 2 (F9): modifying an `#embed` consulted file on disk
    // between the parse and `collect_inputs` is detected via Kiln's
    // `Consulted::content` and fails closed (`Err`), never recording the
    // mutated bytes in the shard.
    #[test]
    fn s8_4_inputs_consulted_embed_mutated_before_collect_fails_closed() {
        let dir = test_dir("embed-mut");
        let data = dir.join("data.bin");
        let parsed_bytes = b"ABCD";
        let mutated_bytes = b"WXYZ_CHANGED";
        std::fs::write(&data, parsed_bytes).unwrap();
        std::fs::write(
            dir.join("main.cpp"),
            "const unsigned char d[] = {\n#embed \"data.bin\"\n};\n",
        )
        .unwrap();
        let obs = test_observer(&dir, &["c++", "-std=c++26", "main.cpp"]);
        let data_hook = data.clone();
        let err = parse_observer_hooked(
            &obs,
            Phase::Map,
            0,
            ParseOptions::default(),
            |_| (),
            move |_| {
                std::fs::write(&data_hook, mutated_bytes).unwrap();
            },
            None,
        )
        .expect_err("mutated consulted file must be rejected");
        assert!(err.contains("changed during the parse"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // WP-148 item 2 (F9): through an overlay, modifying the underlying disk
    // files (both an `#include` buffer and an `#embed` consulted file, both
    // in-place and by atomic rename replacing the inode) between parse and
    // `collect_inputs` still records the overlaid bytes in the shard.
    #[test]
    fn s8_4_inputs_overlaid_files_mutated_before_collect_record_overlaid_bytes() {
        for atomic_replace in [false, true] {
            let dir = test_dir(if atomic_replace { "ovl-rename" } else { "ovl-inplace" });
            let header = dir.join("h.h");
            let data = dir.join("data.bin");
            std::fs::write(&header, b"int x = 0;\n").unwrap();
            std::fs::write(&data, b"DISK").unwrap();
            std::fs::write(
                dir.join("main.cpp"),
                "#include \"h.h\"\nconst unsigned char d[] = {\n#embed \"data.bin\"\n};\nint y = x;\n",
            )
            .unwrap();
            let ovl_header: Arc<[u8]> = Arc::from(&b"int x = 42;\n"[..]);
            let ovl_data: Arc<[u8]> = Arc::from(&b"OVL!"[..]);
            let mut entries = [
                (path_bytes(&header), Arc::clone(&ovl_header)),
                (path_bytes(&data), Arc::clone(&ovl_data)),
            ];
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let slice: Vec<(&[u8], Arc<[u8]>)> =
                entries.iter().map(|(p, b)| (p.as_slice(), Arc::clone(b))).collect();
            let opts = ParseOptions { overlay: &slice, ..ParseOptions::default() };

            let obs = test_observer(&dir, &["c++", "-std=c++26", "main.cpp"]);
            let h_hook = header.clone();
            let d_hook = data.clone();
            let tmp_h = dir.join("h.h.tmp");
            let tmp_d = dir.join("data.bin.tmp");
            let (shard, _) = parse_observer_hooked(
                &obs,
                Phase::Map,
                0,
                opts,
                |_| (),
                move |_| {
                    if atomic_replace {
                        std::fs::write(&tmp_h, b"int x = 777;\n").unwrap();
                        std::fs::rename(&tmp_h, &h_hook).unwrap();
                        std::fs::write(&tmp_d, b"REPLACED_ON_DISK").unwrap();
                        std::fs::rename(&tmp_d, &d_hook).unwrap();
                    } else {
                        std::fs::write(&h_hook, b"int x = 777;\n").unwrap();
                        std::fs::write(&d_hook, b"MUTATED_ON_DISK").unwrap();
                    }
                },
                None,
            )
            .expect("overlaid inputs must record overlaid bytes");
            assert_eq!(shard.outcome.status, Status::Ok);
            let inputs = shard.inputs.expect("inputs");
            let h_ref = inputs.iter().find(|f| f.path == path_bytes(&header)).expect("header");
            assert_eq!(h_ref.size, ovl_header.len() as u64);
            assert_eq!(h_ref.content, content_digest(&ovl_header));
            let d_ref = inputs.iter().find(|f| f.path == path_bytes(&data)).expect("data");
            assert_eq!(d_ref.size, ovl_data.len() as u64);
            assert_eq!(d_ref.content, content_digest(&ovl_data));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // WP-148 fix round 1 (item 4): `fe_options` sets `response_files = false`,
    // so an `@file.rsp` word in `argv` is never expanded as a response file
    // (and thus never reads an unlisted input from disk).
    #[test]
    fn s8_4_response_file_in_argv_is_not_expanded() {
        let dir = test_dir("no-rsp");
        std::fs::write(dir.join("flags.rsp"), "-DFROM_RSP=1\n").unwrap();
        std::fs::write(dir.join("imacros.rsp"), "-imacros m.h\n").unwrap();
        std::fs::write(dir.join("m.h"), "#define FROM_IMACROS 1\n").unwrap();
        std::fs::write(dir.join("main.cpp"), "int x = FROM_RSP;\n").unwrap();
        // Bare `@flags.rsp` beside `main.cpp`: treated as a second literal
        // input (not expanded), so Kiln refuses it with `NotOneInput`.
        for rsp_arg in ["@flags.rsp", "@imacros.rsp"] {
            let obs = test_observer(&dir, &["c++", "-std=c++20", rsp_arg, "main.cpp"]);
            let shard = super::parse_observer(&obs, Phase::Map, 0).expect("parse_observer");
            assert_eq!(
                shard.outcome.status,
                Status::Rejected,
                "{rsp_arg} must not be expanded: {:?}",
                shard.outcome
            );
            assert!(
                shard.outcome.message.contains("has not one source input"),
                "{rsp_arg}: {:?}",
                shard.outcome
            );
        }
        // `@flags.rsp` passed as a separate value to `-I`: kept as a literal
        // directory name, never expanded to `-DFROM_RSP=1`, so `FROM_RSP` stays
        // undeclared (`Diagnosed`, not `Ok`).
        let obs = test_observer(&dir, &["c++", "-std=c++20", "-I", "@flags.rsp", "main.cpp"]);
        let shard = super::parse_observer(&obs, Phase::Map, 0).expect("parse_observer");
        assert_eq!(
            shard.outcome.status,
            Status::Diagnosed,
            "-I @flags.rsp must not expand flags.rsp: {:?}",
            shard.outcome
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // WP-148 fix round 1 (M11): a `Command.directory` that names an existing
    // regular file (not a directory) is refused with `Err("cannot enter ...")`
    // even when the source path is absolute.
    #[test]
    fn s8_4_directory_that_is_a_regular_file_is_refused() {
        let dir = test_dir("dir-is-file");
        let not_a_dir = dir.join("not_a_dir");
        let main = dir.join("main.cpp");
        std::fs::write(&not_a_dir, "plain file\n").unwrap();
        std::fs::write(&main, "int x = 1;\n").unwrap();
        let obs = test_observer(&not_a_dir, &["c++", "-std=c++20", main.to_str().unwrap()]);
        let err = super::parse_observer(&obs, Phase::Map, 0)
            .expect_err("regular file as Command.directory must be rejected");
        assert!(err.contains("not a directory"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// WP-189 FR4 (WA-c1, WA-c2): the main-file exemption is granted only
    /// when no other translation unit can include or import the main file,
    /// by Kiln's facts (driver options, module declaration, extension of the
    /// path given and of its real path). Each row: the command, then whether
    /// the unit's main file is private (`Some(true)`), exposed
    /// (`Some(false)`), or the shard is not `Ok` (`None`: no relaxed output,
    /// fail closed). The table is printed for the work package's record.
    #[test]
    #[allow(clippy::too_many_lines, reason = "one table of commands")]
    fn wp189_fr4_main_file_private_by_kiln_facts() {
        use std::fmt::Write as _;
        use std::io;

        use kiln_driver::{Io, SharedWriter};

        let base = test_dir("fr4-main-private");
        let body = "namespace NS { template <class T> int g(T t) { return t; } }\n\
                    inline int in_run() { return NS::g(1); }\n";
        for name in [
            "a.cpp", "a.cc", "a.cxx", "a.c++", "a.cp", "a.C", "a.CPP", "foo.h", "foo.hpp",
            "foo.hh", "foo.hxx", "foo.inc", "foo.ipp", "foo.tcc", "foo",
        ] {
            std::fs::write(base.join(name), body).unwrap();
        }
        let other = "namespace OTHER { inline int h() { return 2; } }\n";
        std::fs::write(base.join("x.cpp"), other).unwrap();
        std::fs::write(base.join("main.cpp"), format!("#include \"x.cpp\"\n{body}")).unwrap();
        std::fs::write(base.join("m.cppm"), format!("export module m;\nexport {body}")).unwrap();
        std::fs::write(base.join("m.ixx"), format!("export module mx;\nexport {body}")).unwrap();
        std::fs::write(base.join("mi.cpp"), format!("export module mi;\nexport {body}")).unwrap();
        std::fs::write(base.join("p.cpp"), format!("export module m:part;\n{body}")).unwrap();
        std::fs::write(base.join("pi.cpp"), format!("module m:impl;\n{body}")).unwrap();
        std::fs::write(base.join("impl.cpp"), format!("module m;\n{other}")).unwrap();
        std::fs::write(base.join("use.cpp"), format!("import m;\n{other}")).unwrap();
        std::fs::write(base.join("hu.h"), "#pragma once\ninline int hu() { return 1; }\n").unwrap();
        let usehu = format!("import \"{}/hu.h\";\n{body}", base.to_str().unwrap());
        std::fs::write(base.join("usehu.cpp"), usehu).unwrap();
        std::os::unix::fs::symlink(base.join("foo.h"), base.join("link.cpp")).unwrap();
        std::os::unix::fs::symlink(base.join("a.cpp"), base.join("link.h")).unwrap();

        let run = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
            let io = Io {
                stdout: Box::new(io::sink()),
                stderr: SharedWriter::new(io::sink()),
                stdin: Box::new(io::empty()),
            };
            kiln_driver::run_as("kiln++", &args, io)
        };
        let dir = base.to_str().unwrap().to_owned();
        let at = |f: &str| format!("{dir}/{f}");
        let (m_pcm, hu_pcm) = (at("m.pcm"), at("hu.pcm"));
        let code = run(&["-std=c++20", "--precompile", &at("m.cppm"), "-o", &m_pcm]);
        assert_eq!(code, 0, "precompiling m.cppm");
        let hu_code = run(&["-std=c++20", "-fmodule-header", &at("hu.h"), "-o", &hu_pcm]);
        let fm = format!("-fmodule-file=m={m_pcm}");
        let fh = format!("-fmodule-file={hu_pcm}");

        let probe = |argv: &[&str]| -> (Option<bool>, String) {
            let mut line = vec!["c++", "-std=c++20"];
            line.extend_from_slice(argv);
            let obs = test_observer(&base, &line);
            let (shard, seen) =
                super::parse_observer_with(&obs, Phase::Map, 1, ParseOptions::default(), |unit| {
                    (unit.private_main_file().is_some(), unit.main_exposure())
                })
                .expect("parse_observer_with");
            match seen {
                Some((private, why)) if shard.outcome.status == Status::Ok => {
                    assert_eq!(private, why.is_none());
                    (Some(private), why.unwrap_or("private").to_owned())
                }
                _ => (None, format!("{:?}: {}", shard.outcome.status, shard.outcome.message)),
            }
        };
        let private: &[&[&str]] = &[
            &["a.cpp"],
            &["-x", "c++", "a.cpp"],
            &["a.cc"],
            &["a.cxx"],
            &["a.c++"],
            &["a.cp"],
            &["a.C"],
            &["main.cpp"],
            &["-include", "x.cpp", "a.cpp"],
            &[&fm, "use.cpp"],
            &[&fm, "impl.cpp"],
        ];
        let exposed: &[&[&str]] = &[
            &["-x", "c++-header", "foo.h"],
            &["-xc++-header", "foo.h"],
            &["-x", "c++-header", "a.cpp"],
            &["-x", "c++", "foo.h"],
            &["foo.h"],
            &["-x", "c++", "foo.hpp"],
            &["-x", "c++", "foo.hh"],
            &["-x", "c++", "foo.hxx"],
            &["-x", "c++", "foo.inc"],
            &["-x", "c++", "foo.ipp"],
            &["-x", "c++", "foo.tcc"],
            &["-x", "c++", "foo"],
            &["-x", "c++", "a.CPP"],
            &["-x", "c++-header", "foo.h", "-o", "foo.h.pch"],
            &["-Xclang", "-emit-pch", "a.cpp"],
            &["--precompile", "m.cppm"],
            &["m.cppm"],
            &["m.ixx"],
            &["-x", "c++-module", "mi.cpp"],
            &["mi.cpp"],
            &["p.cpp"],
            &["pi.cpp"],
            &["-fmodule-header=user", "foo.h"],
            &["-x", "c++-user-header", "foo.h"],
            &["link.cpp"],
            &["-x", "c++", "link.h"],
        ];
        let mut table = String::new();
        let mut bad = Vec::new();
        for (want, rows) in [(true, private), (false, exposed)] {
            for argv in rows {
                let (got, why) = probe(argv);
                writeln!(table, "{argv:?}\t{got:?}\t{why}").unwrap();
                let ok = if want { got == Some(true) } else { got != Some(true) };
                if !ok {
                    bad.push(format!("{argv:?}: want private={want}, got {got:?} ({why})"));
                }
            }
        }
        // A header unit import (`import "hu.h";`), when Kiln builds the
        // header unit: the importer's main file stays private (the header
        // unit is another unit's buffer).
        if hu_code == 0 {
            let (got, why) = probe(&[&fh, "usehu.cpp"]);
            writeln!(table, "[\"-fmodule-file=hu.pcm\", \"usehu.cpp\"]\t{got:?}\t{why}").unwrap();
            if got != Some(true) {
                bad.push(format!("usehu.cpp: want private, got {got:?} ({why})"));
            }
        } else {
            writeln!(table, "header unit hu.h: kiln exit {hu_code}, not probed").unwrap();
        }
        println!("{table}");
        assert!(bad.is_empty(), "{bad:#?}\n{table}");
    }

    /// WP-525: `fe_options` always forwards `FrontEndOptions::discard_marks` as
    /// explicit `Some(options.discard_marks)` — never `None` — so the migrated
    /// codebase's command line cannot decide. Kills all three mapping mutants:
    /// every pass off, every pass on, and `None` passed.
    #[test]
    fn wp525_fe_options_maps_discard_marks_explicitly_per_pass() {
        use std::path::PathBuf;
        let cwd = PathBuf::from("/workspace");
        let off_passes: [(&str, ParseOptions<'_>); 6] = [
            ("default", ParseOptions::default()),
            ("toolchain_probe", ParseOptions { lookups: true, ..ParseOptions::default() }),
            (
                "digest_and_verify_plain",
                ParseOptions { written_refs: true, ..ParseOptions::default() },
            ),
            (
                "survey_and_discover",
                ParseOptions {
                    written: true,
                    pp_record: true,
                    lookups: true,
                    ..ParseOptions::default()
                },
            ),
            (
                "plan_round_and_judge",
                ParseOptions {
                    written: true,
                    pp_record: true,
                    odr_uses: true,
                    ..ParseOptions::default()
                },
            ),
            (
                "verify_relaxed",
                ParseOptions { written: true, pp_record: true, ..ParseOptions::default() },
            ),
        ];
        for (name, opts) in off_passes {
            let fe = super::fe_options(opts, None, cwd.clone());
            assert_eq!(
                fe.discard_marks,
                Some(false),
                "pass {name} reads no discard marks and must pass Some(false), never None"
            );
        }

        let on_passes: [(&str, ParseOptions<'_>); 2] = [
            (
                "opt_in_written",
                ParseOptions { written: true, discard_marks: true, ..ParseOptions::default() },
            ),
            (
                "opt_in_written_refs",
                ParseOptions { written_refs: true, discard_marks: true, ..ParseOptions::default() },
            ),
        ];
        for (name, opts) in on_passes {
            let fe = super::fe_options(opts, None, cwd.clone());
            assert_eq!(
                fe.discard_marks,
                Some(true),
                "pass {name} opted into discard marks and must pass Some(true), never None"
            );
        }
    }
}
