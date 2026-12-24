//! Inclusion directives of a translation unit (`kiln_pp::PpRecord::incs`),
//! extracted as a `Send + Sync` value without `Rc`s so the digest walk can
//! read them across threads (`spec/verify.md` §2.1, WP-180).

use std::cell::Cell;
use std::collections::HashMap;

use crate::kiln::lex::{Interner, Symbol};
use crate::kiln::pp::{
    Builtin, CondIx, CondKind, CondOutcome, DefEnd, DefIx, DefSource, Definition, IncContext,
    IncIx, IncKind, IncOutcome, PpRecord, Provenance, ReadKind, RecordFlags, SearchDirOrigin,
    SkippedIncOperandKind, SkippedIncResolution, SkippedInclusion,
};
use crate::kiln::source::{FileId, Loc, SourceManager};

/// What became of an inclusion directive, as the ownership walk reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InclusionOutcome {
    /// The file was entered; `base` is byte 0 of this inclusion's range.
    Entered { base: Loc },
    /// Skipped by `#pragma once` or an earlier `#import`.
    SkippedOnce,
    /// Skipped by Kiln's recognized include guard macro.
    SkippedGuard,
    /// A header-unit import (from a module file or an earlier import).
    Imported,
    /// The include depth limit was hit earlier and the file was already
    /// entered (clang's include-cycle cut).
    AfterDepthLimit,
    /// Any other outcome (`NotFound`, `DepthLimit`, `Malformed`, `Embedded`):
    /// no C++ file inclusion to follow.
    Other,
}

impl InclusionOutcome {
    /// Whether this outcome is a skipped inclusion (the directive did not
    /// enter a new range of its own, yet names a file whose declarations
    /// belong to the includer's compilation).
    pub fn is_skipped(self) -> bool {
        matches!(
            self,
            InclusionOutcome::SkippedOnce
                | InclusionOutcome::SkippedGuard
                | InclusionOutcome::Imported
                | InclusionOutcome::AfterDepthLimit
        )
    }
}

/// No conditional row: an [`SkippedCond`] or [`ImportedSkippedCond`] made
/// by hand (a test) has no event in [`PpStream`].
pub const NO_COND: u32 = u32::MAX;

/// One skipped conditional group (`NotTaken` or `NotEvaluated`) inside an
/// entered instance or the main file (`spec/verify.md` §2.1, WP-180).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedCond {
    /// The `#` location of the skipped conditional directive.
    pub hash: Loc,
    /// Its `CondIx` in the record (the key of its [`PpEventKind::Cond`]
    /// event in [`Inclusions::stream`]).
    pub cond: u32,
    /// Whether this skipped conditional (or an earlier branch of the same
    /// conditional) read a macro defined in an earlier entered instance of
    /// the same file (a non-MI include guard).
    pub reads_earlier_self: bool,
    /// Distinct defining `FileId`s of macro definitions read by this
    /// directive's own condition. What an earlier branch read, a definition
    /// made under an owned macro's influence and an owned `#undef` are
    /// decided by the walk over [`Inclusions::stream`] (WP-180 fix round 3).
    pub read_def_files: Vec<FileId>,
    /// Whether this skipped conditional group (or any nested skipped
    /// conditional group inside it) contains a skipped inclusion directive
    /// (`#include`, `#include_next`, `#import`, `#embed`; Kiln WP-3728).
    pub has_skipped_inc: bool,
}

/// A skipped conditional group whose [`IncContext`] was
/// `IncContext::Imported { image }` (WP-180 fix round 2, MF2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedSkippedCond {
    /// The `#` location of the skipped conditional directive.
    pub hash: Loc,
    /// Its `CondIx` in the record ([`NO_COND`]: made by hand).
    pub cond: u32,
    /// The buffer holding `hash`, if resolved from the source manager or
    /// imported image.
    pub file: Option<FileId>,
    /// The location of the import directive that brought in the image
    /// (`ImageUnit::at`).
    pub import_at: Loc,
    /// Distinct defining `FileId`s of macro definitions read by this
    /// directive's own condition (as [`SkippedCond::read_def_files`]).
    pub read_def_files: Vec<FileId>,
    /// Whether this skipped conditional group (or a nested one inside it)
    /// contains a skipped inclusion directive (Kiln WP-3728).
    pub has_skipped_inc: bool,
}

/// One `#include`, `#include_next`, `#import` or `#embed` inside a skipped
/// conditional group (Kiln's `PpRecord::skipped_inclusions`): the file it
/// would name is Kiln's answer, never a second lookup (`spec/verify.md`
/// §2.1 limit (iii), WP-242). An operand that Kiln records as malformed has no
/// row here. It can still name a file for a build that enters the group: a header
/// name that a macro closes does (`#include <GT` after `#define GT own.h>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedInc {
    /// The directive's `#`.
    pub hash: Loc,
    /// The file holding the directive (`None`: no buffer of the unit).
    pub file: Option<FileId>,
    /// The instance holding it (an index into [`Inclusions::rows`]; `None`:
    /// the main file or an imported image).
    pub row: Option<u32>,
    /// The import directive that brought in the image holding it
    /// (`ImageUnit::at`), when an imported image does.
    pub import_at: Option<Loc>,
    /// It is an `#embed`: it reads the file's bytes, not its declarations.
    pub embed: bool,
    /// The operand as written, with its delimiters.
    pub written: Box<str>,
    /// What the operand names.
    pub target: SkippedTarget,
}

impl SkippedInc {
    /// The header name without its delimiters.
    pub fn header_name(&self) -> &str {
        let w = &*self.written;
        w.strip_prefix(['"', '<']).and_then(|w| w.strip_suffix(['"', '>'])).unwrap_or(w)
    }
}

/// [`SkippedInc::target`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkippedTarget {
    /// Kiln found this file for the written header name.
    Found(FileId),
    /// A header name Kiln found no file for, or was not asked to resolve
    /// (`ParseOptions::resolve_skipped_includes`; a record Kiln restored).
    Missing,
    /// A macro operand. Kiln does not expand one in a skipped group.
    Computed,
}

/// Where a directive of [`PpStream`] lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PpCtx {
    /// `<built-in>`: predefines, `-D`, `-U`, the `-include` lines.
    Builtin,
    /// The main file.
    Main,
    /// The instance of inclusion row `u32` ([`Inclusions::rows`]).
    Row(u32),
    /// Imported module image `u32` (`PpRecord::images`).
    Image(u32),
    /// A location the record did not see entered.
    Unknown,
}

/// What one directive of [`PpStream`] did (WP-180 fix round 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PpEventKind {
    /// A conditional directive: `cond` is its `CondIx`; its reads are
    /// `PpStream::reads[reads_lo..reads_hi]`.
    Cond { cond: u32, kind: CondKind, outcome: CondOutcome, reads_lo: u32, reads_hi: u32 },
    /// A `#define` (or `-D`) of [`PpStream::defs`]`[def]`.
    Define { def: u32 },
    /// An `#undef` (or `-U`) of name `name`, ending definition `ended`.
    /// `cmdline` is true iff the undef came from `-U` / `PpOptions::undefines`
    /// (`DefSource::CommandLine`; WP-180 limit (iii)).
    Undef { name: u32, ended: Option<u32>, cmdline: bool },
    /// A `push_macro` or `pop_macro` of `name`, matched or not, by
    /// `#pragma` or `_Pragma` (Kiln's `PpRecord::stack_events()`). The walk
    /// reads only the name (design 180r3 G1: the name is *evented*); it
    /// holds no model of the macro stack.
    Stack { name: u32 },
    /// A `#pragma once` or `_Pragma("once")` that took effect (Kiln's
    /// `PpRecord::onces()`, placed at its `#`, or at the expansion location
    /// of the `_Pragma`), marking the file of its instance once. The walk
    /// reads the influence there (WP-247, ledger row 89: a `#pragma once`
    /// under an influenced group marks its file as an influenced entry
    /// does).
    Once,
    /// Inclusion row `row` (an index below [`PpStream::incs`]), at its place
    /// in its instance, whether or not it entered a file (P1c fix round,
    /// WA-1: the walk reads the influence there; an entered instance with
    /// no directive of its own has no [`PpEventKind::Enter`]). Emitted
    /// before the row's own `Enter`.
    Inc { row: u32 },
    /// An instance ([`PpCtx::Row`] or [`PpCtx::Image`]) begins: the
    /// directives that follow, to the matching [`PpEventKind::Leave`], are
    /// its own (or those of instances it enters).
    Enter,
    /// The instance entered by the matching [`PpEventKind::Enter`] ends.
    Leave,
}

/// One inclusion directive as the walk reads it (design 180r3 G3, G4):
/// nothing about its position in the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PpInc {
    /// The instance holding the directive.
    pub ctx: PpCtx,
    /// The file holding the directive (as [`PpEvent::file`]).
    pub at: Option<FileId>,
    /// The file it names (`None`: no file).
    pub file: Option<FileId>,
    /// G3: an `#include`, `#include_next`, `#import` or header-unit import
    /// (not `#embed`) whose operand was macro-expanded (its row has a read,
    /// `PpRecord::reads(IncIx)`) or which is `IncOutcome::Malformed`.
    pub computed: bool,
    /// What the directive did with its file.
    pub outcome: PpIncOutcome,
    /// Kiln's `Inclusion::provenance` has `Provenance::CMDLINE`: the row is
    /// governed by a command-line `-D`/`-U` or a forced include, directly
    /// or through a conditional, a macro in its operand, or (for a guard or
    /// once skip) the definition or `#pragma once` that decided the skip
    /// (WP-3963/3971). WP-247 fix round 1 counts such guard and once skips
    /// (`spec/verify.md` §2.1 limit (iii)).
    pub cmdline: bool,
}

/// [`PpInc::outcome`]: the part of Kiln's `IncOutcome` the walk reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PpIncOutcome {
    /// The file was entered (`IncOutcome::Entered`).
    Entered,
    /// G4: skipped by its include guard (`IncOutcome::SkippedGuard`), with
    /// the guard macro's name (an index below [`PpStream::names`]) from
    /// `SkippedGuard { def }` (`None`: Kiln gave no definition).
    SkippedGuard(Option<u32>),
    /// G4, P1c fix round (WA-1): not entered because of `#pragma once` or
    /// an earlier `#import` of the file (`IncOutcome::SkippedOnce`).
    SkippedOnce,
    /// Anything else (not found, malformed, `#embed`, ...).
    Other,
}

impl PpIncOutcome {
    /// Whether G4 reads the row (a guard or once/import skip).
    #[must_use]
    pub fn is_skip(self) -> bool {
        matches!(self, Self::SkippedGuard(_) | Self::SkippedOnce)
    }
}

/// One directive of [`PpStream`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PpEvent {
    /// The instance holding it (for `Enter` and `Leave`, the instance
    /// entered or left).
    pub ctx: PpCtx,
    /// The file holding it (`None`: `<built-in>`, the command line, or a
    /// location the record did not see entered).
    pub file: Option<FileId>,
    /// Where it is (its expansion location); invalid for `Enter` and `Leave`.
    pub at: Loc,
    /// What it did.
    pub kind: PpEventKind,
}

/// One read of a condition: macro name `name` (an index below
/// [`PpStream::names`]), bound to definition `def` (`None`: undefined).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PpRead {
    /// The name read.
    pub name: u32,
    /// The definition bound when it was read.
    pub def: Option<u32>,
    /// An expansion of the builtin `__COUNTER__`, `__LINE__`, `__FILE__`,
    /// `__FILE_NAME__`, `__BASE_FILE__` or `__INCLUDE_LEVEL__`
    /// (`ReadKind::Expanded` of Kiln's builtin definition, never a
    /// spelling): its value is state that only the dependency's build may
    /// hold differently (design 180r3 G2; the three file names from the P1c
    /// fix round, WA-2).
    pub state: bool,
}

/// One macro definition of a name some condition reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PpDef {
    /// Kiln's directive range, from the `#` up to the final newline.
    /// Invalid for builtin and restored definitions.
    pub directive: (Loc, Loc),
    /// Its name (an index below [`PpStream::names`]).
    pub name: u32,
    /// The file holding its `#define` (`None`: command line, predefines,
    /// builtin or restored).
    pub file: Option<FileId>,
    /// The definition it replaced by a redefinition (`DefEnd::Replaced`).
    pub prev: Option<u32>,
    /// Whether this definition came from the command line (`-D` /
    /// `PpOptions::defines`, `DefSource::CommandLine`; WP-180 limit (iii)).
    pub cmdline: bool,
}

/// The translation unit's conditional directives and the `#define`,
/// `#undef`, `push_macro` and `pop_macro` of every macro name a condition
/// reads or a guard skip names, and every `#pragma once` that took effect
/// (WP-247), with the instances they lie in, in preprocessing order
/// (WP-180 fix round 3: the ownership walk reads it
/// once with one conditional stack, `spec/verify.md` §2.1 rule (2)), and
/// what the walk reads of each inclusion directive (design 180r3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PpStream {
    /// The directives, in translation-unit preprocessing order.
    pub events: Vec<PpEvent>,
    /// The reads of every conditional, by [`PpEventKind::Cond`] range.
    pub reads: Vec<PpRead>,
    /// The definitions of every name read, by compact index.
    pub defs: Vec<PpDef>,
    /// One per inclusion row ([`Inclusions::rows`], same index): what
    /// rule (2)'s (g) and (h) read of it (design 180r3 G3, G4).
    pub incs: Vec<PpInc>,
    /// Compact definitions read by a computed operand or a guard skip,
    /// indexed by inclusion row. No entry for a literal, unguarded include.
    pub inc_defs: HashMap<u32, Vec<u32>>,
    /// The number of distinct names tracked across conditions, computed
    /// include operands, and guard skips.
    pub names: u32,
    /// The spelling of each name in `0..names` (WP-180 limit (iii), for
    /// per-site notes naming the command-line macros read).
    pub name_strs: Vec<Box<str>>,
    /// One past the largest `CondIx` in `events`.
    pub conds: u32,
    /// Whether any definition or undef in the stream came from the command
    /// line (`DefSource::CommandLine`; WP-180 limit (iii) fast path).
    pub has_cmdline: bool,
    /// Some instance holding a directive could not be placed in the order
    /// (its inclusion or import location was not found): its directives
    /// follow everything else, and the walk fails closed.
    pub unordered: bool,
}

/// One inclusion directive from Kiln's preprocessing record (`PpRecord::incs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InclusionRow {
    /// The directive's `#` (or first token of a header-unit import), in the
    /// includer's location range.
    pub hash: Loc,
    /// The file resolved by header search, if any.
    pub file: Option<FileId>,
    /// The entered inclusion holding this directive (`None`: main file or
    /// `<built-in>` predefines).
    pub parent: Option<u32>,
    /// The position in the search list the file was found at
    /// (`Inclusion::lookup`, an index into [`Inclusions::search_origins`]);
    /// `None`: beside its includer, by an absolute name, or not found.
    pub lookup: Option<u32>,
    /// What became of the directive.
    pub outcome: InclusionOutcome,
    /// Whether this directive was a C++20 header-unit `import`
    /// (`IncKind::HeaderImport`, WP-180 fix round 2, MF2).
    pub is_header_import: bool,
    /// The header name with delimiters as written after expansion.
    pub written: Box<str>,
    /// For an instance (`Entered` or replayed `Imported`): every conditional
    /// directive in this instance whose group was skipped (`NotTaken` or
    /// `NotEvaluated`), in preprocessing order.
    pub skipped_conds: Vec<SkippedCond>,
    /// For an `Entered` instance: whether a conditional directive in this
    /// instance with a skipped group read a macro defined in an earlier
    /// entered instance of the same file (a non-MI include guard).
    pub skipped_by_own_macro: bool,
}

/// The inclusion rows of a translation unit, extracted from [`PpRecord`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inclusions {
    /// End of each skipped conditional directive and inclusion directive,
    /// keyed by its hash location (Kiln's logical line, including splices).
    pub directive_ends: HashMap<Loc, Loc>,
    /// The translation unit's main file, if entered.
    pub main_file: Option<FileId>,
    /// Every conditional directive in the main file whose group was skipped
    /// (`NotTaken` or `NotEvaluated`), in preprocessing order.
    pub main_skipped_conds: Vec<SkippedCond>,
    /// Every skipped conditional directive whose include context was
    /// `IncContext::Imported { image }` (WP-180 fix round 2, MF2).
    pub imported_skipped_conds: Vec<ImportedSkippedCond>,
    /// Every inclusion directive in directive order (`PpRecord::incs`).
    pub rows: Vec<InclusionRow>,
    /// Every inclusion directive in a skipped group, in record order
    /// (WP-242).
    pub skipped_incs: Vec<SkippedInc>,
    /// Who added each directory of the search list: the command line or a
    /// part of the toolchain (Kiln's `LookupLog::list_origins`). Empty
    /// without a lookup log.
    pub search_origins: Vec<SearchDirOrigin>,
    /// Whether `PpRecord::gaps()` carries `TRUNCATED` or `LOC_SPACE_EXHAUSTED`,
    /// meaning the inclusion table may have lost directives or locations.
    pub incomplete: bool,
    /// The conditionals and the macro events of every name they read, in
    /// preprocessing order (WP-180 fix round 3).
    pub stream: PpStream,
    /// The lines of every recorded conditional directive, by file
    /// (`PpRecord::conds`, `Conditional::directive`): what
    /// `crate::ranges` refuses a range on (WP-216).
    pub cond_lines: crate::ranges::CondLines,
}

/// Where a recorded `#define` was written (`Inclusions::from_record`).
#[derive(Clone, Copy)]
enum DefOrigin {
    /// Main file (always entered before any inclusion row).
    Main(FileId),
    /// Entered or replayed inclusion row `u32` of `FileId`.
    Inclusion(FileId, u32),
    /// An imported module image file.
    Imported(FileId),
}

impl DefOrigin {
    fn file(self) -> FileId {
        match self {
            DefOrigin::Main(f) | DefOrigin::Inclusion(f, _) | DefOrigin::Imported(f) => f,
        }
    }

    fn is_earlier_self(self, file: FileId, inst: u32) -> bool {
        match self {
            DefOrigin::Main(df) => df == file,
            DefOrigin::Inclusion(df, j) => df == file && j < inst,
            DefOrigin::Imported(_) => false,
        }
    }
}

/// The metered views of a [`PpRecord`] (WP-235 MF-2, FR2 FU-3): a private
/// module, so the record and slices they wrap are out of reach of the rest of
/// this file, which reads the record only through them (`cargo xtask lint`,
/// `metered`: no `.inner.` outside this module).
mod metered {
    use std::cell::Cell;
    use std::ops::Index;

    use crate::kiln::pp::{
        CondIx, Conditional, DefIx, Definition, ImageUnit, IncContext, Inclusion, PpRecord, Read,
        ReadOwner, SkippedInclusion, StackEvent, Undef,
    };
    use crate::kiln::source::{Loc, SourceManager};

    /// Metered slice view over a [`PpRecord`] slice: every element visited by
    /// iteration or indexed access increments `steps` inside the loop (WP-235
    /// MF-2: counters never add output `.len()` in bulk, and any rescan over
    /// `record.undefs()`, `record.defs()`, `record.reads()`, etc. is counted).
    #[derive(Clone, Copy)]
    pub(super) struct MeteredSlice<'a, T> {
        slice: &'a [T],
        steps: &'a Cell<u64>,
    }

    impl<'a, T> MeteredSlice<'a, T> {
        #[inline]
        fn bump(&self, n: u64) {
            self.steps.set(self.steps.get().saturating_add(n));
        }

        #[inline]
        pub(super) fn len(&self) -> usize {
            self.slice.len()
        }

        #[inline]
        pub(super) fn is_empty(&self) -> bool {
            self.slice.is_empty()
        }

        #[inline]
        pub(super) fn get(&self, index: usize) -> Option<&'a T> {
            self.bump(1);
            self.slice.get(index)
        }

        #[inline]
        pub(super) fn iter(&self) -> MeteredIter<'a, T> {
            MeteredIter { inner: self.slice.iter(), steps: self.steps }
        }
    }

    impl<T> Index<usize> for MeteredSlice<'_, T> {
        type Output = T;

        #[inline]
        fn index(&self, index: usize) -> &Self::Output {
            self.bump(1);
            &self.slice[index]
        }
    }

    /// Iterator returned by [`MeteredSlice::iter`]: implements only `next` so
    /// every combinator (`.filter`, `.any`, `.count`, `for` loops) meters each
    /// visited element.
    pub(super) struct MeteredIter<'a, T> {
        inner: std::slice::Iter<'a, T>,
        steps: &'a Cell<u64>,
    }

    impl<'a, T> Iterator for MeteredIter<'a, T> {
        type Item = &'a T;

        #[inline]
        fn next(&mut self) -> Option<Self::Item> {
            let item = self.inner.next()?;
            self.steps.set(self.steps.get().saturating_add(1));
            Some(item)
        }
    }

    impl<'a, T> IntoIterator for MeteredSlice<'a, T> {
        type Item = &'a T;
        type IntoIter = MeteredIter<'a, T>;

        #[inline]
        fn into_iter(self) -> Self::IntoIter {
            self.iter()
        }
    }

    impl<'a, T> IntoIterator for &MeteredSlice<'a, T> {
        type Item = &'a T;
        type IntoIter = MeteredIter<'a, T>;

        #[inline]
        fn into_iter(self) -> Self::IntoIter {
            self.iter()
        }
    }

    /// Metered view over `&PpRecord` used throughout `Inclusions::from_record_counted`.
    #[derive(Clone, Copy)]
    pub(super) struct MeteredRecord<'a> {
        inner: &'a PpRecord,
        steps: &'a Cell<u64>,
    }

    impl<'a> MeteredRecord<'a> {
        #[inline]
        pub(super) fn new(inner: &'a PpRecord, steps: &'a Cell<u64>) -> Self {
            Self { inner, steps }
        }

        #[inline]
        pub(super) fn bump(&self, n: u64) {
            self.steps.set(self.steps.get().saturating_add(n));
        }

        #[inline]
        fn slice<T>(&self, slice: &'a [T]) -> MeteredSlice<'a, T> {
            MeteredSlice { slice, steps: self.steps }
        }

        #[inline]
        pub(super) fn incs(&self) -> MeteredSlice<'a, Inclusion> {
            self.slice(self.inner.incs())
        }

        #[inline]
        pub(super) fn conds(&self) -> MeteredSlice<'a, Conditional> {
            self.slice(self.inner.conds())
        }

        #[inline]
        pub(super) fn defs(&self) -> MeteredSlice<'a, Definition> {
            self.slice(self.inner.defs())
        }

        #[inline]
        pub(super) fn undefs(&self) -> MeteredSlice<'a, Undef> {
            self.slice(self.inner.undefs())
        }

        #[inline]
        pub(super) fn stack_events(&self) -> MeteredSlice<'a, StackEvent> {
            self.slice(self.inner.stack_events())
        }

        #[inline]
        pub(super) fn onces(&self) -> MeteredSlice<'a, Loc> {
            self.slice(self.inner.onces())
        }

        #[inline]
        pub(super) fn images(&self) -> MeteredSlice<'a, ImageUnit> {
            self.slice(self.inner.images())
        }

        #[inline]
        pub(super) fn skipped_inclusions(&self) -> MeteredSlice<'a, SkippedInclusion> {
            self.slice(self.inner.skipped_inclusions())
        }

        #[inline]
        pub(super) fn reads(&self, owner: impl Into<ReadOwner>) -> MeteredSlice<'a, Read> {
            self.slice(self.inner.reads(owner))
        }

        #[inline]
        pub(super) fn def(&self, d: DefIx) -> &'a Definition {
            self.bump(1);
            self.inner.def(d)
        }

        #[inline]
        pub(super) fn cond(&self, c: CondIx) -> &'a Conditional {
            self.bump(1);
            self.inner.cond(c)
        }

        #[inline]
        pub(super) fn inclusion_of(&self, sm: &SourceManager, loc: Loc) -> IncContext {
            self.bump(1);
            self.inner.inclusion_of(sm, loc)
        }

        #[inline]
        pub(super) fn enclosing(&self, c: CondIx) -> Option<CondIx> {
            self.bump(1);
            self.inner.enclosing(c)
        }
    }
}

use metered::MeteredRecord;

impl Inclusions {
    /// Extracts the inclusion rows, per-instance skipped-group metadata and
    /// the directive stream of `record`, with `main_file` as the root file
    /// entered by the front end. `O(n log n)` in the number of directives
    /// (one `inclusion_of` lookup each and one sort per instance); each
    /// condition read is visited a constant number of times.
    pub fn from_record(
        record: &PpRecord,
        sm: &SourceManager,
        interner: &Interner,
        main_file: Option<FileId>,
    ) -> Inclusions {
        Self::from_record_counted(record, sm, interner, main_file).0
    }

    /// [`Self::from_record`] together with an exact work-step counter
    /// (directive placements, sort comparisons, def/read/walk visits).
    /// Test and diagnostic use only (WP-235).
    #[doc(hidden)]
    pub fn from_record_counted(
        record: &PpRecord,
        sm: &SourceManager,
        interner: &Interner,
        main_file: Option<FileId>,
    ) -> (Inclusions, u64) {
        let steps = Cell::new(0u64);
        let mrec = MeteredRecord::new(record, &steps);
        let mut directive_ends = HashMap::new();
        let mut rows = inclusion_rows(&mrec, &mut directive_ends);

        let (names, name_strs) = read_names(&mrec, interner);
        let def_origin = collect_def_origins(&mrec, sm, main_file, &rows, &names);

        let (main_skipped_conds, imported_skipped_conds, unplaced_skipped_inc) =
            skipped_conds(&mrec, sm, &mut rows, &def_origin, &mut directive_ends);

        let skipped_incs = skipped_incs(&mrec, sm, main_file, &rows, &mut directive_ends);

        let tracked = Tracked { names: &names, name_strs, state: state_builtins(interner) };
        let stream = build_stream(&mrec, sm, main_file, &rows, tracked, &def_origin);
        // WP-180's `macro_walk` needs macro definitions, `#undef`s, push/pop
        // events, and condition reads, which `PpRecordScope::Structure` omits
        // (Kiln #976 / WP-3729): fail closed (`incomplete`) if a record was
        // recorded in narrower scope, or if any skipped inclusion lacked an
        // enclosing `CondIx`.
        let incomplete =
            record_incomplete(record.gaps(), record.scope().is_full(), unplaced_skipped_inc);
        let inc = Inclusions {
            directive_ends,
            main_file,
            main_skipped_conds,
            imported_skipped_conds,
            rows,
            skipped_incs,
            search_origins: Vec::new(),
            incomplete,
            stream,
            cond_lines: crate::ranges::CondLines::of_record(record, sm),
        };
        (inc, steps.get())
    }

    /// Whether `skipped` is written in a header of the C++ standard library
    /// or of the compiler: the file holding it, or the one it was included
    /// beside, was found through a search directory the driver added by
    /// itself for one of the two, by Kiln's word. A directory the command
    /// line names is never one, nor is a system directory any package
    /// installs into (`/usr/include`, `/usr/local/include`), and without a
    /// lookup log nothing is (WP-242).
    pub fn in_compiler_header(&self, skipped: &SkippedInc) -> bool {
        let is_compilers = |o: &SearchDirOrigin| {
            matches!(o, SearchDirOrigin::CxxStdlib | SearchDirOrigin::ResourceDir)
        };
        let mut at = skipped.row;
        while let Some(row) = at.and_then(|i| self.rows.get(i as usize)) {
            if let Some(dir) = row.lookup {
                return self.search_origins.get(dir as usize).is_some_and(is_compilers);
            }
            // An absolute name says nothing of who installed the file.
            if row.written.trim_start_matches(['"', '<']).starts_with('/') {
                return false;
            }
            // A parent row comes before its children, so this ends.
            at = row.parent.filter(|&p| at.is_some_and(|i| p < i));
        }
        false
    }
}

/// Every macro name a condition, computed operand or guard skip reads
/// (design 180r3 G3, G4), with a dense index and
/// its spelling.
fn read_names(
    record: &MeteredRecord<'_>,
    interner: &Interner,
) -> (HashMap<Symbol, u32>, Vec<Box<str>>) {
    let mut names: HashMap<Symbol, u32> = HashMap::new();
    let mut name_strs: Vec<Box<str>> = Vec::new();
    let mut add = |name: Symbol| {
        if !names.contains_key(&name) {
            let next = names.len() as u32;
            names.insert(name, next);
            name_strs.push(interner.as_str(name).into());
        }
    };
    for c in 0..record.conds().len() {
        record.bump(1);
        for r in record.reads(CondIx::from_index(c)) {
            add(r.name);
        }
    }
    for (i, inc) in record.incs().iter().enumerate() {
        for r in record.reads(IncIx::from_index(i)) {
            add(r.name);
        }
        if let IncOutcome::SkippedGuard { def: Some(d) } = inc.outcome {
            add(record.def(d).def.name());
        }
    }
    (names, name_strs)
}

/// Kiln's builtins whose value an event of the translation unit can
/// change (design 180r3 G2; P1c fix round, WA-2): `__COUNTER__` (every
/// expansion), `__LINE__`, `__FILE__` and `__FILE_NAME__` (`#line`),
/// `__BASE_FILE__` (the main file's presumed name at the inclusion: a
/// `#line` in the main file renames it; clang 19 `v2_base_file`),
/// `__INCLUDE_LEVEL__` (the inclusion depth). Not `__TIMESTAMP__` (the
/// current file's modification time), `__DATE__` or `__TIME__` (the
/// build's clock): no directive sets them.
const STATE_BUILTINS: [Builtin; STATE_N] = [
    Builtin::Counter,
    Builtin::Line,
    Builtin::File,
    Builtin::FileName,
    Builtin::BaseFile,
    Builtin::IncludeLevel,
];
const STATE_N: usize = 6;

/// The names of [`STATE_BUILTINS`] (`None`: never interned).
type StateNames = [Option<Symbol>; STATE_N];

/// The names Kiln's builtin table gives [`STATE_BUILTINS`]; `None` for one
/// the interner never saw (no definition of it can then exist). Slip maps
/// `Builtin::ALL` to names because `MacroDef::builtin` is not public
/// (`docs/requests/kiln-workarounds.md`, Kiln WP-3977).
fn state_builtins(interner: &Interner) -> StateNames {
    STATE_BUILTINS.map(|want| {
        Builtin::ALL.iter().find(|&&(_, b)| b == want).and_then(|&(s, _)| interner.get(s))
    })
}

/// Whether definition `def` is one of Kiln's state builtins: a builtin
/// definition (`DefSource::Builtin`) of a name `state` holds, never a
/// spelling read from the source.
fn is_state_def(def: &Definition, state: &StateNames) -> bool {
    def.source == DefSource::Builtin && state.contains(&Some(def.def.name()))
}

/// Records where each `#define` of a name some condition reads occurred,
/// so skipped conditionals can identify both non-MI include guards (an
/// earlier instance of the same file) and macros defined in non-read-only
/// files (WP-180 WA1–WA3). `None` for every other definition.
fn collect_def_origins(
    record: &MeteredRecord<'_>,
    sm: &SourceManager,
    main_file: Option<FileId>,
    rows: &[InclusionRow],
    names: &HashMap<Symbol, u32>,
) -> Vec<Option<DefOrigin>> {
    let mut def_origin: Vec<Option<DefOrigin>> = Vec::with_capacity(record.defs().len());
    for def in record.defs() {
        if !def.hash.is_valid() || !names.contains_key(&def.def.name()) {
            def_origin.push(None);
            continue;
        }
        let origin = match record.inclusion_of(sm, def.hash) {
            IncContext::Main => main_file.map(DefOrigin::Main),
            IncContext::Inclusion(ix) => {
                let i = ix.index();
                rows.get(i).and_then(|r| r.file).map(|f| DefOrigin::Inclusion(f, i as u32))
            }
            IncContext::Imported { image } => sm
                .offset_of(sm.expansion_loc(def.hash))
                .map(|(f, _)| DefOrigin::Imported(f))
                .or_else(|| {
                    record
                        .images()
                        .get(image as usize)
                        .and_then(|im| im.files.first().copied())
                        .map(DefOrigin::Imported)
                }),
            IncContext::Builtin | IncContext::Unknown => None,
        };
        def_origin.push(origin);
    }
    def_origin
}

/// A directive of the record, before it is placed in the order.
#[derive(Clone, Copy, Debug)]
enum Item {
    Cond(u32),
    Def(u32),
    Undef(u32),
    Stack(u32),
    /// A `#pragma once` of `PpRecord::onces()` (WP-247).
    Once,
    /// An inclusion row: its own instance follows here.
    Row(u32),
    /// An import built from a module image: the image follows here.
    Image(u32),
}

/// The context slots of [`build_stream`]: `<built-in>`, the main file, each
/// row's instance, each image, and the unknown.
#[derive(Clone, Copy)]
struct Slots {
    rows: usize,
    images: usize,
}

impl Slots {
    const BUILTIN: usize = 0;
    const MAIN: usize = 1;

    fn len(&self) -> usize {
        3 + self.rows + self.images
    }

    fn unknown(&self) -> usize {
        2 + self.rows + self.images
    }

    fn of(&self, ctx: IncContext) -> usize {
        match ctx {
            IncContext::Builtin => Self::BUILTIN,
            IncContext::Main => Self::MAIN,
            IncContext::Inclusion(ix) if ix.index() < self.rows => 2 + ix.index(),
            IncContext::Imported { image } if (image as usize) < self.images => {
                2 + self.rows + image as usize
            }
            IncContext::Inclusion(_) | IncContext::Imported { .. } | IncContext::Unknown => {
                self.unknown()
            }
        }
    }

    fn ctx(&self, slot: usize) -> PpCtx {
        match slot {
            Self::BUILTIN => PpCtx::Builtin,
            Self::MAIN => PpCtx::Main,
            s if s < 2 + self.rows => PpCtx::Row((s - 2) as u32),
            s if s < 2 + self.rows + self.images => PpCtx::Image((s - 2 - self.rows) as u32),
            _ => PpCtx::Unknown,
        }
    }

    /// The slot an item enters: an inclusion row's or an image's.
    fn child(&self, item: Item) -> Option<usize> {
        match item {
            Item::Row(i) => Some(2 + i as usize),
            Item::Image(j) => Some(2 + self.rows + j as usize),
            _ => None,
        }
    }
}

/// One row per `#include` / `import` of `record`, in record order.
fn inclusion_rows(
    record: &MeteredRecord<'_>,
    directive_ends: &mut HashMap<Loc, Loc>,
) -> Vec<InclusionRow> {
    record
        .incs()
        .iter()
        .map(|inc| {
            directive_ends.insert(inc.hash, inc.directive().hi);
            let outcome = match inc.outcome {
                IncOutcome::Entered { base } => InclusionOutcome::Entered { base },
                IncOutcome::SkippedOnce => InclusionOutcome::SkippedOnce,
                IncOutcome::SkippedGuard { .. } => InclusionOutcome::SkippedGuard,
                IncOutcome::Imported => InclusionOutcome::Imported,
                IncOutcome::AfterDepthLimit => InclusionOutcome::AfterDepthLimit,
                IncOutcome::NotFound
                | IncOutcome::DepthLimit
                | IncOutcome::Malformed
                | IncOutcome::Embedded => InclusionOutcome::Other,
            };
            InclusionRow {
                hash: inc.hash,
                file: inc.file,
                parent: inc.parent().map(|p| p.index() as u32),
                lookup: inc.lookup,
                outcome,
                is_header_import: inc.kind == IncKind::HeaderImport,
                written: inc.written.clone(),
                skipped_conds: Vec::new(),
                skipped_by_own_macro: false,
            }
        })
        .collect()
}

/// One row per inclusion directive in a skipped group whose operand is not
/// malformed in Kiln's record, with the end of its line in `directive_ends`.
fn skipped_incs(
    record: &MeteredRecord<'_>,
    sm: &SourceManager,
    main_file: Option<FileId>,
    rows: &[InclusionRow],
    directive_ends: &mut HashMap<Loc, Loc>,
) -> Vec<SkippedInc> {
    let mut out = Vec::new();
    for x in record.skipped_inclusions() {
        let target = match (x.operand_kind, x.resolution) {
            (SkippedIncOperandKind::Malformed, _) => continue,
            (SkippedIncOperandKind::Macro, _) => SkippedTarget::Computed,
            (SkippedIncOperandKind::HeaderName, SkippedIncResolution::Found(f)) => {
                SkippedTarget::Found(f)
            }
            (
                SkippedIncOperandKind::HeaderName,
                SkippedIncResolution::NotFound | SkippedIncResolution::Unresolved,
            ) => SkippedTarget::Missing,
        };
        let row = x.parent().map(|p| p.index() as u32);
        let context = record.inclusion_of(sm, x.hash);
        let import_at = match context {
            IncContext::Imported { image } => record.images().get(image as usize).map(|i| i.at),
            _ => None,
        };
        let file = match (row, context) {
            (Some(i), _) => rows.get(i as usize).and_then(|r| r.file),
            (None, IncContext::Main) => main_file,
            (None, _) => sm.offset_of(sm.expansion_loc(x.hash)).map(|(f, _)| f),
        };
        directive_ends.insert(x.hash, x.directive().hi);
        out.push(SkippedInc {
            hash: x.hash,
            file,
            row,
            import_at,
            embed: x.kind == IncKind::Embed,
            written: x.written.clone(),
            target,
        });
    }
    out
}

/// Every skipped conditional of `record` with its `reads_earlier_self`
/// Kiln WP-3728: marks every conditional whose skipped group (directly or in a
/// nested conditional) contains a skipped inclusion directive, in O(N) total.
/// Returns `(cond_has_skipped_inc, unplaced_skipped_inc)`.
fn skipped_inc_cond_flags(record: &MeteredRecord<'_>) -> (Vec<bool>, bool) {
    cond_flags_of(
        record.conds().len(),
        record.skipped_inclusions().iter().map(SkippedInclusion::cond),
        |c| record.enclosing(c),
    )
}

/// [`skipped_inc_cond_flags`] over `conds` conditionals, the innermost
/// conditional of each skipped inclusion (`innermost`) and Kiln's
/// `enclosing`: a test seam (WP-216 round 3, N-1), as Kiln leaves a skipped
/// inclusion unplaced only on truncation, which no fixture reaches.
fn cond_flags_of(
    conds: usize,
    innermost: impl IntoIterator<Item = Option<CondIx>>,
    enclosing: impl Fn(CondIx) -> Option<CondIx>,
) -> (Vec<bool>, bool) {
    let mut flags = vec![false; conds];
    let mut unplaced = false;
    for cond in innermost {
        let Some(mut cur) = cond else {
            unplaced = true;
            continue;
        };
        while let Some(slot) = flags.get_mut(cur.index()) {
            if *slot {
                break;
            }
            *slot = true;
            let Some(parent) = enclosing(cur) else {
                break;
            };
            cur = parent;
        }
    }
    (flags, unplaced)
}

/// Whether the record cannot be trusted whole (`Inclusions::incomplete`):
/// truncated or out of location space (`gaps`), recorded in narrower
/// scope than `Full` (WP-180's `macro_walk` needs macro definitions,
/// `#undef`s, push/pop events and condition reads, which
/// `PpRecordScope::Structure` omits: Kiln #976 / WP-3729), or holding a
/// skipped inclusion placed in no conditional (`unplaced_skipped_inc`).
fn record_incomplete(gaps: RecordFlags, full_scope: bool, unplaced_skipped_inc: bool) -> bool {
    gaps.contains(RecordFlags::TRUNCATED)
        || gaps.contains(RecordFlags::LOC_SPACE_EXHAUSTED)
        || !full_scope
        || unplaced_skipped_inc
}

/// Collects every skipped conditional directive (`NotTaken` / `NotEvaluated`)
/// and `read_def_files`: those in the main file and in imported images
/// are returned, those in an inclusion instance go to its row.
fn skipped_conds(
    record: &MeteredRecord<'_>,
    sm: &SourceManager,
    rows: &mut [InclusionRow],
    def_origin: &[Option<DefOrigin>],
    directive_ends: &mut HashMap<Loc, Loc>,
) -> (Vec<SkippedCond>, Vec<ImportedSkippedCond>, bool) {
    // `reads_earlier_self` of every branch so far, by opener: an
    // earlier branch's read counts for every later branch.
    let mut earlier_self: Vec<bool> = vec![false; record.conds().len()];
    let (cond_has_skipped_inc, unplaced_skipped_inc) = skipped_inc_cond_flags(record);
    let mut main_skipped_conds: Vec<SkippedCond> = Vec::new();
    let mut imported_skipped_conds: Vec<ImportedSkippedCond> = Vec::new();
    for (c_idx, cond) in record.conds().iter().enumerate() {
        let c = CondIx::from_index(c_idx);
        let skipped = matches!(cond.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated);
        let ctx = record.inclusion_of(sm, cond.hash);
        let self_ctx = match ctx {
            IncContext::Inclusion(ix) => {
                rows.get(ix.index()).and_then(|r| r.file).map(|f| (f, ix.index() as u32))
            }
            _ => None,
        };
        let mut own_self = false;
        let mut read_def_files: Vec<FileId> = Vec::new();
        for r in record.reads(c) {
            let Some(d) = r.def() else { continue };
            let Some(origin) = def_origin.get(d.index()).copied().flatten() else { continue };
            if let Some((file, inst)) = self_ctx
                && origin.is_earlier_self(file, inst)
            {
                own_self = true;
            }
            if skipped && !read_def_files.contains(&origin.file()) {
                read_def_files.push(origin.file());
            }
        }
        let opener = cond.opener().map_or(c_idx, CondIx::index);
        let reads_earlier_self = match earlier_self.get_mut(opener) {
            Some(acc) => {
                *acc |= own_self;
                *acc
            }
            None => own_self,
        };
        if !skipped {
            continue;
        }
        directive_ends.insert(cond.hash, cond.directive().hi);
        let cond_ix = c_idx as u32;
        let has_skipped_inc = cond_has_skipped_inc[c_idx];
        match ctx {
            IncContext::Main => main_skipped_conds.push(SkippedCond {
                hash: cond.hash,
                cond: cond_ix,
                reads_earlier_self: false,
                read_def_files,
                has_skipped_inc,
            }),
            IncContext::Inclusion(ix) => {
                if let Some(r) = rows.get_mut(ix.index()) {
                    if reads_earlier_self {
                        r.skipped_by_own_macro = true;
                    }
                    r.skipped_conds.push(SkippedCond {
                        hash: cond.hash,
                        cond: cond_ix,
                        reads_earlier_self,
                        read_def_files,
                        has_skipped_inc,
                    });
                }
            }
            IncContext::Imported { image } => {
                let img = record.images().get(image as usize);
                let file = sm
                    .offset_of(sm.expansion_loc(cond.hash))
                    .map(|(f, _)| f)
                    .or_else(|| img.and_then(|im| im.files.first().copied()));
                let import_at = img.map_or(Loc::INVALID, |im| im.at);
                imported_skipped_conds.push(ImportedSkippedCond {
                    hash: cond.hash,
                    cond: cond_ix,
                    file,
                    import_at,
                    read_def_files,
                    has_skipped_inc,
                });
            }
            IncContext::Builtin | IncContext::Unknown => {}
        }
    }
    (main_skipped_conds, imported_skipped_conds, unplaced_skipped_inc)
}

/// No compact definition: a definition of a name no condition reads.
const NO_DEF: u32 = u32::MAX;

/// The compact definitions (of the names some condition reads), with the
/// map from record definitions to them ([`NO_DEF`] for the others).
fn compact_defs(
    record: &MeteredRecord<'_>,
    names: &HashMap<Symbol, u32>,
    def_origin: &[Option<DefOrigin>],
) -> (Vec<u32>, Vec<PpDef>) {
    let mut def_map: Vec<u32> = vec![NO_DEF; record.defs().len()];
    let mut defs: Vec<PpDef> = Vec::new();
    for (i, def) in record.defs().iter().enumerate() {
        if let Some(&name) = names.get(&def.def.name()) {
            def_map[i] = defs.len() as u32;
            defs.push(PpDef {
                directive: (def.hash, def.end),
                name,
                file: def_origin.get(i).copied().flatten().map(DefOrigin::file),
                prev: None,
                cmdline: def.source == DefSource::CommandLine,
            });
        }
    }
    for (i, def) in record.defs().iter().enumerate() {
        if let DefEnd::Replaced(next) = def.ended
            && def_map[i] != NO_DEF
            && let Some(&n) = def_map.get(next.index())
            && n != NO_DEF
        {
            defs[n as usize].prev = Some(def_map[i]);
        }
    }
    (def_map, defs)
}

/// Every condition read of a name in `names`, in conditional order, with
/// each conditional's first read index (and one past the last).
fn compact_reads(
    record: &MeteredRecord<'_>,
    names: &HashMap<Symbol, u32>,
    compact: &dyn Fn(Option<DefIx>) -> Option<u32>,
    state: &StateNames,
) -> (Vec<PpRead>, Vec<u32>) {
    let mut reads: Vec<PpRead> = Vec::new();
    let mut read_lo: Vec<u32> = Vec::with_capacity(record.conds().len() + 1);
    for c in 0..record.conds().len() {
        record.bump(1);
        read_lo.push(reads.len() as u32);
        for r in record.reads(CondIx::from_index(c)) {
            let Some(&name) = names.get(&r.name) else { continue };
            #[cfg(test)]
            if fr4_tests::TEST_X1_UNDEF_SCAN.with(Cell::get) {
                std::hint::black_box(record.undefs().iter().filter(|u| u.name == r.name).count());
            }
            let state = matches!(r.kind(), ReadKind::Expanded(_))
                && r.def().is_some_and(|d| is_state_def(record.def(d), state));
            reads.push(PpRead { name, def: compact(r.def()), state });
        }
    }
    read_lo.push(reads.len() as u32);
    (reads, read_lo)
}

/// Every item of the stream by context slot, with its location and record
/// sequence, each slot sorted by location.
fn place_items(
    record: &MeteredRecord<'_>,
    sm: &SourceManager,
    rows: &[InclusionRow],
    names: &HashMap<Symbol, u32>,
    def_map: &[u32],
    slots: Slots,
) -> Vec<Vec<(u32, u32, Item)>> {
    let mut per: Vec<Vec<(u32, u32, Item)>> = (0..slots.len()).map(|_| Vec::new()).collect();
    let mut seq: u32 = 0;
    let mut place = |per: &mut Vec<Vec<(u32, u32, Item)>>, loc: Loc, item: Item| {
        record.bump(1);
        let at = sm.expansion_loc(loc);
        let slot =
            if at.is_valid() { slots.of(record.inclusion_of(sm, at)) } else { slots.unknown() };
        per[slot].push((at.to_raw(), seq, item));
        seq += 1;
    };
    for (i, cond) in record.conds().iter().enumerate() {
        place(&mut per, cond.hash, Item::Cond(i as u32));
    }
    for (i, def) in record.defs().iter().enumerate() {
        if def.hash.is_valid() && def_map[i] != NO_DEF {
            place(&mut per, def.hash, Item::Def(i as u32));
        }
    }
    for (i, u) in record.undefs().iter().enumerate() {
        if names.contains_key(&u.name) {
            place(&mut per, u.hash, Item::Undef(i as u32));
        }
    }
    for (i, ev) in record.stack_events().iter().enumerate() {
        if names.contains_key(&ev.name) {
            place(&mut per, ev.at, Item::Stack(i as u32));
        }
    }
    for &at in record.onces() {
        place(&mut per, at, Item::Once);
    }
    for (i, row) in rows.iter().enumerate() {
        place(&mut per, row.hash, Item::Row(i as u32));
    }
    for (i, im) in record.images().iter().enumerate() {
        place(&mut per, im.at, Item::Image(i as u32));
    }
    for v in &mut per {
        v.sort_unstable_by(|a, b| {
            record.bump(1);
            (a.0, a.1).cmp(&(b.0, b.1))
        });
    }
    per
}

/// The names [`build_stream`] tracks, and Kiln's state builtins.
struct Tracked<'a> {
    names: &'a HashMap<Symbol, u32>,
    name_strs: Vec<Box<str>>,
    state: StateNames,
}

/// What [`event_kind`] reads besides the record.
struct EventCtx<'a> {
    names: &'a HashMap<Symbol, u32>,
    def_map: &'a [u32],
    read_lo: &'a [u32],
}

/// The stream event of a placed directive (`None` for an instance marker).
fn event_kind(record: &MeteredRecord<'_>, cx: &EventCtx<'_>, item: Item) -> Option<PpEventKind> {
    let compact = |d: Option<DefIx>| -> Option<u32> {
        d.and_then(|d| cx.def_map.get(d.index()).copied()).filter(|&x| x != NO_DEF)
    };
    let kind = match item {
        Item::Cond(i) => {
            let cond = record.cond(CondIx::from_index(i as usize));
            PpEventKind::Cond {
                cond: i,
                kind: cond.kind(),
                outcome: cond.outcome(),
                reads_lo: cx.read_lo[i as usize],
                reads_hi: cx.read_lo[i as usize + 1],
            }
        }
        Item::Def(i) => PpEventKind::Define { def: cx.def_map[i as usize] },
        Item::Undef(i) => {
            let u = &record.undefs()[i as usize];
            PpEventKind::Undef {
                name: cx.names[&u.name],
                ended: compact(u.ended),
                cmdline: u.source == DefSource::CommandLine,
            }
        }
        Item::Stack(i) => {
            PpEventKind::Stack { name: cx.names[&record.stack_events()[i as usize].name] }
        }
        Item::Once => PpEventKind::Once,
        Item::Row(_) | Item::Image(_) => return None,
    };
    Some(kind)
}

/// Builds [`PpStream`]: every conditional, every `#define`, `#undef`,
/// `push_macro` and `pop_macro` of a name some condition reads, and every
/// `#pragma once` that took effect (`PpRecord::onces()`), placed in
/// translation-unit order by a depth-first walk of the instances (each
/// instance's directives sorted by location, an instance entered at its
/// inclusion row, an image at its import).
fn build_stream(
    record: &MeteredRecord<'_>,
    sm: &SourceManager,
    main_file: Option<FileId>,
    rows: &[InclusionRow],
    tracked: Tracked<'_>,
    def_origin: &[Option<DefOrigin>],
) -> PpStream {
    const NONE: u32 = NO_DEF;
    let Tracked { names, name_strs, state } = tracked;
    let (def_map, defs) = compact_defs(record, names, def_origin);
    let compact = |d: Option<DefIx>| -> Option<u32> {
        d.and_then(|d| def_map.get(d.index()).copied()).filter(|&x| x != NONE)
    };

    let (reads, read_lo) = compact_reads(record, names, &compact, &state);

    let slots = Slots { rows: rows.len(), images: record.images().len() };
    let per = place_items(record, sm, rows, names, &def_map, slots);
    let cx = EventCtx { names, def_map: &def_map, read_lo: &read_lo };

    let file_of = |slot: usize, at: u32| -> Option<FileId> {
        match slots.ctx(slot) {
            PpCtx::Builtin | PpCtx::Unknown => None,
            PpCtx::Main => main_file,
            PpCtx::Row(i) => rows.get(i as usize).and_then(|r| r.file),
            PpCtx::Image(j) => (at != NONE)
                .then(|| sm.offset_of(Loc::from_raw(at)).map(|(f, _)| f))
                .flatten()
                .or_else(|| {
                    record.images().get(j as usize).and_then(|im| im.files.first().copied())
                }),
        }
    };
    let marker = |slot: usize, kind: PpEventKind| PpEvent {
        ctx: slots.ctx(slot),
        file: file_of(slot, NONE),
        at: Loc::INVALID,
        kind,
    };
    let mut events: Vec<PpEvent> = Vec::new();
    let mut max_cond: u32 = 0;
    let mut emit = |events: &mut Vec<PpEvent>, slot: usize, at: u32, item: Item| {
        let ctx = slots.ctx(slot);
        let file = file_of(slot, at);
        if let Item::Cond(i) = item {
            max_cond = max_cond.max(i + 1);
        }
        let Some(kind) = event_kind(record, &cx, item) else { return };
        events.push(PpEvent { ctx, file, at: Loc::from_raw(at), kind });
    };

    // Depth-first: `<built-in>` (its `-include` lines enter their files),
    // then the main file, then what could not be placed.
    let mut visited: Vec<bool> = vec![false; slots.len()];
    let mut walk = |events: &mut Vec<PpEvent>, root: usize, visited: &mut Vec<bool>| {
        if visited[root] {
            return;
        }
        visited[root] = true;
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(top) = stack.last_mut() {
            record.bump(1);
            let (slot, pos) = *top;
            let Some(&(at, _, item)) = per[slot].get(pos) else {
                stack.pop();
                if slot != root {
                    events.push(marker(slot, PpEventKind::Leave));
                }
                continue;
            };
            top.1 += 1;
            if let Item::Row(row) = item {
                events.push(PpEvent {
                    ctx: slots.ctx(slot),
                    file: file_of(slot, at),
                    at: Loc::from_raw(at),
                    kind: PpEventKind::Inc { row },
                });
            }
            match slots.child(item) {
                Some(ch) if !visited[ch] && !per[ch].is_empty() => {
                    visited[ch] = true;
                    events.push(marker(ch, PpEventKind::Enter));
                    stack.push((ch, 0));
                }
                Some(_) => {}
                None => emit(events, slot, at, item),
            }
        }
    };
    walk(&mut events, Slots::BUILTIN, &mut visited);
    walk(&mut events, Slots::MAIN, &mut visited);
    // A directive of a macro location placed at its invocation, which
    // holds a conditional (WP-180 fix round 4, SF-D1).
    let mut unordered = directive_in_invocation_with_cond(record, sm, names, &def_map);
    for slot in 2..slots.len() {
        if !visited[slot] && !per[slot].is_empty() {
            unordered |= rest_unordered(slot, &per[slot], slots.unknown());
            walk(&mut events, slot, &mut visited);
        }
    }
    let (incs, inc_defs) = inc_facts(record, sm, names, slots, &file_of, &def_map);
    PpStream {
        has_cmdline: has_cmdline(&defs, &events),
        events,
        reads,
        defs,
        incs,
        inc_defs,
        names: names.len() as u32,
        name_strs,
        conds: max_cond,
        unordered,
    }
}

/// What the walk reads of each inclusion row (design 180r3 G3, G4), by row
/// index: where the directive lies, the file it names, whether its operand
/// was computed, and its guard. Nothing about its place in the order.
fn inc_facts(
    record: &MeteredRecord<'_>,
    sm: &SourceManager,
    names: &HashMap<Symbol, u32>,
    slots: Slots,
    file_of: &dyn Fn(usize, u32) -> Option<FileId>,
    def_map: &[u32],
) -> (Vec<PpInc>, HashMap<u32, Vec<u32>>) {
    let mut inc_defs = HashMap::new();
    let incs = record
        .incs()
        .iter()
        .enumerate()
        .map(|(i, inc)| {
            let at = sm.expansion_loc(inc.hash);
            let (slot, raw) = if at.is_valid() {
                (slots.of(record.inclusion_of(sm, at)), at.to_raw())
            } else {
                (slots.unknown(), NO_DEF)
            };
            let mut add_def = |d: DefIx| {
                if let Some(&id) = def_map.get(d.index())
                    && id != NO_DEF
                {
                    inc_defs.entry(i as u32).or_insert_with(Vec::new).push(id);
                }
            };
            for r in record.reads(IncIx::from_index(i)) {
                if let Some(d) = r.def() {
                    add_def(d);
                }
            }
            if let IncOutcome::SkippedGuard { def: Some(d) } = inc.outcome {
                add_def(d);
            }
            let computed = inc.kind != IncKind::Embed
                && (inc.outcome == IncOutcome::Malformed
                    || !record.reads(IncIx::from_index(i)).is_empty());
            let outcome = match inc.outcome {
                IncOutcome::Entered { .. } => PpIncOutcome::Entered,
                IncOutcome::SkippedGuard { def } => PpIncOutcome::SkippedGuard(
                    def.and_then(|d| names.get(&record.def(d).def.name()).copied()),
                ),
                IncOutcome::SkippedOnce => PpIncOutcome::SkippedOnce,
                _ => PpIncOutcome::Other,
            };
            PpInc {
                ctx: slots.ctx(slot),
                at: file_of(slot, raw),
                file: inc.file,
                computed,
                outcome,
                cmdline: inc.provenance.contains(Provenance::CMDLINE),
            }
        })
        .collect();
    (incs, inc_defs)
}

/// Whether a command-line `-D` is among `defs`, or a `-U` ended a
/// definition (WP-180 limit (iii), `f11`).
fn has_cmdline(defs: &[PpDef], events: &[PpEvent]) -> bool {
    defs.iter().any(|d| d.cmdline)
        || events
            .iter()
            .any(|e| matches!(e.kind, PpEventKind::Undef { cmdline: true, ended: Some(_), .. }))
}

/// Whether the directives of slot `slot`, not reached by the walk of the
/// instances, make the stream unordered: those of an instance always; those
/// of the unknown slot (`unknown`) when one is a `push_macro`, `pop_macro`
/// or `#undef` (WP-180 fix round 4, SF-D5), an event that changes which
/// definition a later condition reads, or a `#pragma once` (WP-247), which
/// changes whether a later inclusion enters its file, so that it cannot be
/// put after everything else. The unknown slot's conditionals and definitions keep
/// their place at the end: a conditional reads the definitions it read,
/// and a definition that no event ends is one the stream already has.
fn rest_unordered(slot: usize, items: &[(u32, u32, Item)], unknown: usize) -> bool {
    slot != unknown
        || items.iter().any(|&(_, _, i)| matches!(i, Item::Stack(_) | Item::Undef(_) | Item::Once))
}

/// Whether a `#define`, `#undef`, `push_macro` or `pop_macro` of a name
/// some condition reads is at a macro location whose invocation (the
/// outermost, [`SourceManager::expansion_span`]) holds a conditional
/// directive (WP-180 fix round 4, SF-D1). [`place_items`] places such a
/// directive at the start of its invocation, so a conditional written
/// inside the invocation (around or after it, in a macro argument: a
/// `_Pragma("push_macro(..)")` under an `#ifdef` in the argument) would come
/// after it in the stream although it came first in the translation unit.
/// The standard leaves directives in macro arguments undefined
/// (\[cpp.replace.general\]); clang accepts them (`-Wembedded-directive`).
/// An invocation range that cannot be found counts as one that does.
fn directive_in_invocation_with_cond(
    record: &MeteredRecord<'_>,
    sm: &SourceManager,
    names: &HashMap<Symbol, u32>,
    def_map: &[u32],
) -> bool {
    let mut at: Vec<Loc> = Vec::new();
    for (i, def) in record.defs().iter().enumerate() {
        if def.hash.is_macro() && def_map[i] != NO_DEF {
            at.push(def.hash);
        }
    }
    for u in record.undefs() {
        if u.hash.is_macro() && names.contains_key(&u.name) {
            at.push(u.hash);
        }
    }
    for ev in record.stack_events() {
        if ev.at.is_macro() && names.contains_key(&ev.name) {
            at.push(ev.at);
        }
    }
    if at.is_empty() {
        return false;
    }
    let mut conds: Vec<u32> =
        record.conds().iter().map(|c| sm.expansion_loc(c.hash).to_raw()).collect();
    conds.sort_unstable();
    at.iter().any(|&loc| {
        let span = sm.expansion_span(loc);
        !span.lo.is_valid()
            || !span.hi.is_valid()
            || any_within(&conds, span.lo.to_raw(), span.hi.to_raw())
    })
}

/// Whether sorted `points` holds one in `lo..hi`.
fn any_within(points: &[u32], lo: u32, hi: u32) -> bool {
    let i = points.partition_point(|&p| p < lo);
    points.get(i).is_some_and(|&p| p < hi)
}

#[cfg(test)]
mod wp216_tests {
    use super::{CondIx, RecordFlags, cond_flags_of, record_incomplete};

    /// WP-216 round 3, N-1 (mutant M11): a skipped inclusion Kiln placed in
    /// no conditional makes the record incomplete (the ownership walk then
    /// taints `<order>` with `owned/incomplete-inclusions`), and a placed
    /// one marks its conditional and every enclosing one.
    #[test]
    fn wp216_an_unplaced_skipped_inclusion_makes_the_record_incomplete() {
        let c = CondIx::from_index;
        // Conditional 2 is nested in 0; 1 stands alone.
        let enclosing = |x: CondIx| (x == c(2)).then(|| c(0));
        let (flags, unplaced) = cond_flags_of(3, [Some(c(2))], enclosing);
        assert_eq!((flags, unplaced), (vec![true, false, true], false));
        let (flags, unplaced) = cond_flags_of(3, [None, Some(c(1))], enclosing);
        assert_eq!((flags, unplaced), (vec![false, true, false], true));

        let clean = RecordFlags::empty();
        assert!(!record_incomplete(clean, true, false));
        assert!(record_incomplete(clean, true, true), "an unplaced skipped inclusion");
        assert!(record_incomplete(clean, false, false), "a Structure-scope record");
        assert!(record_incomplete(RecordFlags::TRUNCATED, true, false));
        assert!(record_incomplete(RecordFlags::LOC_SPACE_EXHAUSTED, true, false));
    }
}

#[cfg(test)]
mod fr4_tests {
    use std::cell::Cell;

    use super::{Item, any_within, rest_unordered};

    thread_local! {
        /// Test-only seam for WP-235 MF-2 (mutant X1 shape): enables an O(n)
        /// scan of `record.undefs()` inside `compact_reads` per condition read.
        pub(super) static TEST_X1_UNDEF_SCAN: Cell<bool> = const { Cell::new(false) };
    }

    /// WP-235 MF-2 permanent regression test (kills mutant X1's shape):
    /// `Inclusions::from_record_counted` counts inside `compact_reads` /
    /// `compact_defs` via `MeteredRecord`, so re-introducing WP-180 FR3's
    /// per-read scan of `record.undefs()` blows up `work_steps` quadratically
    /// instead of hiding behind `reads.len()`.
    #[test]
    fn wp235_mf2_compact_reads_undef_scan_is_killed_by_counter() {
        use std::fmt::Write as _;

        use kiln_diag::{DiagEngine, DiagOptions, MemorySink};
        use kiln_lex::{Interner, Std, TokKind};
        use kiln_pp::{PpOptions, PpRecordScope, Preprocessor};
        use kiln_source::SourceManager;

        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                TEST_X1_UNDEF_SCAN.with(|c| c.set(false));
            }
        }

        let measure = |n: usize, rescan: bool| -> u64 {
            let mut src = String::new();
            for _ in 0..n {
                src += "#define ZZX 1\n#undef ZZX\n";
            }
            for i in 0..n {
                let _ = write!(src, "#ifdef ZZX\nint zz_{i};\n#endif\n");
            }
            let interner = Interner::new();
            let sm = SourceManager::new();
            let fid = sm.add_virtual("g2.cpp", src).unwrap();
            let engine = DiagEngine::new(&sm, &DiagOptions::default(), MemorySink::new());
            let mut opts = PpOptions::new(Std::Cxx20);
            opts.pp_record = true;
            opts.pp_record_scope = PpRecordScope::Full;
            let mut pp = Preprocessor::new(&sm, &engine, &interner, opts);
            pp.enter_main_file(fid);
            while pp.next().kind != TokKind::Eof {}
            let rec = pp.record().expect("record enabled");
            TEST_X1_UNDEF_SCAN.with(|c| c.set(rescan));
            let _guard = Reset;
            super::Inclusions::from_record_counted(rec, &sm, &interner, Some(fid)).1
        };

        let clean_small = measure(200, false);
        let clean_large = measure(600, false);
        assert!(
            clean_large <= clean_small * 5,
            "clean from_record must grow O(n log n): {clean_small} -> {clean_large}"
        );

        let x1_small = measure(200, true);
        let x1_large = measure(600, true);
        assert!(
            x1_large > x1_small * 5,
            "X1 undef scan in compact_reads must exceed the 5x linear/O(n log n) ratio: \
             {x1_small} -> {x1_large}"
        );
        assert!(
            x1_large > 600 * 128,
            "X1 undef scan at n=600 must exceed n*128 budget: {x1_large}"
        );
    }

    /// SF-D5 (WP-180 fix round 4): the unknown slot's `push_macro`,
    /// `pop_macro`, `#undef` and (WP-247) `#pragma once` make the stream
    /// unordered; its
    /// conditionals, definitions and instance markers do not; an instance
    /// not reached always does. Whether the unknown slot is ever filled by
    /// a real translation unit is not known (no source of the suites
    /// does), hence the unit test.
    #[test]
    fn the_unknown_slot_is_unordered_by_its_stack_and_undef_events() {
        let unknown = 7;
        let at = |items: &[Item]| -> Vec<(u32, u32, Item)> {
            items.iter().enumerate().map(|(i, &it)| (i as u32, i as u32, it)).collect()
        };
        for quiet in [&[Item::Cond(0)][..], &[Item::Def(0)], &[Item::Row(0), Item::Image(0)]] {
            assert!(!rest_unordered(unknown, &at(quiet), unknown), "{quiet:?}");
            assert!(rest_unordered(3, &at(quiet), unknown), "an instance: {quiet:?}");
        }
        for loud in [
            &[Item::Stack(0)][..],
            &[Item::Undef(0)],
            &[Item::Cond(0), Item::Stack(1)],
            &[Item::Once],
        ] {
            assert!(rest_unordered(unknown, &at(loud), unknown), "{loud:?}");
        }
    }

    /// SF-D1: the search of a conditional within an invocation range
    /// (`lo..hi`, `hi` one past its last byte).
    #[test]
    fn a_point_within_a_range() {
        let points = [10, 20, 30];
        assert!(any_within(&points, 10, 11));
        assert!(any_within(&points, 15, 21));
        assert!(!any_within(&points, 11, 20));
        assert!(!any_within(&points, 31, 99));
        assert!(!any_within(&[], 0, 99));
    }

    /// Kiln WP-3729: `PpRecordScope::Structure` drops macro read/def detail
    /// that WP-180 needs, so `Inclusions::from_record` must fail closed as
    /// `incomplete == true` (while `PpRecordScope::Full` stays complete).
    #[test]
    fn structure_scope_pp_record_fails_closed_as_incomplete() {
        use kiln_diag::{DiagEngine, DiagOptions, MemorySink};
        use kiln_lex::{Interner, Std, TokKind};
        use kiln_pp::{PpOptions, PpRecordScope, Preprocessor};
        use kiln_source::SourceManager;

        for (scope, want_incomplete) in
            [(PpRecordScope::Structure, true), (PpRecordScope::Full, false)]
        {
            let interner = Interner::new();
            let sm = SourceManager::new();
            let fid = sm.add_virtual("m.cpp", "int x;\n".to_owned()).unwrap();
            let engine = DiagEngine::new(&sm, &DiagOptions::default(), MemorySink::new());
            let mut opts = PpOptions::new(Std::Cxx20);
            opts.pp_record = true;
            opts.pp_record_scope = scope;
            let mut pp = Preprocessor::new(&sm, &engine, &interner, opts);
            pp.enter_main_file(fid);
            while pp.next().kind != TokKind::Eof {}
            let rec = pp.record().expect("record enabled");
            assert_eq!(rec.scope(), scope);
            let inc = super::Inclusions::from_record(rec, &sm, &interner, Some(fid));
            assert_eq!(inc.incomplete, want_incomplete, "scope={scope:?}");
        }
    }
}
