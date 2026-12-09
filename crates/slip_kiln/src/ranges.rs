//! The file range of a token span, its tier, and unit order
//! (`spec/api.md` §1 and §5.4, `spec/edits.md` §2.2; work package WP-084,
//! `spec/landed/api/WP-084.md`; split `>` located by WP-148).
//!
//! **The range is Kiln's.** Which characters of a file editing a span of
//! tokens edits is `SourceManager::editable_file_range` (Kiln
//! `spec/source.md` "Editable file ranges"), and where a token ends is
//! `kiln_lex::token_end_split` with `Ast::split_greaters` (Kiln
//! `spec/lex.md` "End of a token", "Split `>` tokens", WP-2542, reached
//! through [`Unit::token_end`]); whether a location starts a token is
//! Kiln's lexer plus `Ast::split_greaters` ([`Unit::is_token_start`]).
//! This module has no rule of its own for a range of file characters or
//! for what a token is; it only refuses ranges Kiln gives: empty or
//! reversed ones, ones in a `<scratch space>` buffer, ones that hold or
//! are in a conditional directive line Kiln recorded ([`CondLines`],
//! `PpRecord::conds`, WP-216), and the one interim refusal until Kiln
//! records every directive line (`spec/landed/api/WP-084.md` "Until Kiln
//! answers"; Kiln request KL1, ledger row 17).
//!
//! **Tier 2 is Kiln's too** (WP-369, macro-site design V2): where
//! `editable_file_range` gives no range, the bytes a span's tokens are
//! written as in a replacement list, and the definition, are Kiln's
//! `PpRecord::written_range` (Kiln WP-4966, `spec/pp.md` "Written
//! ranges"), its `Place::Body` answer ([`body_range`],
//! [`written_range_or_why`]). It needs the unit's preprocessing record,
//! so it is asked through a [`Unit`], never through [`Tokens`]: the
//! functions over [`Tokens`] answer tiers 0 and 1 only.
//!
//! What is Slip's:
//!
//! - **The tier** of a tier-0 or tier-1 range Kiln's `editable_file_range`
//!   gives, which that answer does not carry ([`derived_tier`]; INTERIM,
//!   until `written_range` answers `editable_file_range`'s rules 1 to 3
//!   with their place, when the tier is Kiln's place too).
//! - **Unit order** ([`unit_order`]), which Kiln has no function for.

use std::cmp::Ordering;

use std::collections::HashMap;

use crate::kiln::pp::{DefIx, Place, PpRecord};
use crate::kiln::source::{FileId, FileOrigin, Loc, SourceManager, Span};
use crate::{Tokens, Unit};

/// The lines of the conditional directives Kiln recorded for a unit
/// (`PpRecord::conds`), by file: for each, `Conditional::directive()`
/// (from its `#` to the end of its logical line, past splices and a block
/// comment that continues) as offsets in Kiln's text of the file, sorted
/// and merged. A file included more than once gives the union of the
/// lines of its inclusions (a line that is a directive in one inclusion
/// is in a group no token of another inclusion is in, or is a directive
/// there too).
///
/// It is Kiln's answer to "is this byte on a conditional directive line"
/// (`#if`, `??=ifdef`, `%:else`, a directive after a splice: each as
/// Kiln's preprocessor saw it), which the interim scan
/// ([`NoRange::Directive`]) can only approximate. Every skipped group is
/// bounded by two such lines, so a range of tokens of one inclusion that
/// holds bytes of a skipped group of that inclusion holds one of them.
/// Kept in [`crate::inclusions::Inclusions`], so only for a unit whose
/// preprocessing record was kept ([`Tokens::cond_lines`]). Work package
/// WP-216.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CondLines(HashMap<FileId, Vec<(u32, u32)>>);

impl CondLines {
    /// The conditional directive lines of `record`, whose locations are
    /// `sm`'s.
    pub fn of_record(record: &PpRecord, sm: &SourceManager) -> CondLines {
        let mut by_file: HashMap<FileId, Vec<(u32, u32)>> = HashMap::new();
        for c in record.conds() {
            let d = c.directive();
            let (Some((file, lo)), Some((end_file, hi))) = (sm.offset_of(d.lo), sm.offset_of(d.hi))
            else {
                continue;
            };
            if file == end_file && lo <= hi {
                by_file.entry(file).or_default().push((lo, hi));
            }
        }
        for lines in by_file.values_mut() {
            lines.sort_unstable();
            let mut merged: Vec<(u32, u32)> = Vec::with_capacity(lines.len());
            for &(lo, hi) in lines.iter() {
                match merged.last_mut() {
                    Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
                    _ => merged.push((lo, hi)),
                }
            }
            *lines = merged;
        }
        CondLines(by_file)
    }

    /// Whether the bytes `lo..hi` of `file` hold a byte of a recorded
    /// conditional directive line (its `#` to its newline, the newline
    /// included).
    pub fn touches(&self, file: FileId, lo: u32, hi: u32) -> bool {
        let Some(lines) = self.0.get(&file) else { return false };
        // The first line that ends at or after `lo`.
        let k = lines.partition_point(|&(_, end)| end < lo);
        lines.get(k).is_some_and(|&(start, _)| start < hi)
    }
}

/// The tier of a file range (`spec/api.md` §5.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    /// Bytes written in a file, outside every macro argument; they may
    /// hold whole macro invocations.
    File = 0,
    /// Bytes inside one argument of one macro invocation, standing for
    /// one use of that argument (editing them edits every use).
    MacroArgument = 1,
    /// Bytes inside the replacement list of one macro definition, standing
    /// for the span's tokens in every expansion of it (editing them edits
    /// every expansion): Kiln's `written_range` `Place::Body` answer
    /// ([`body_range`]; WP-369). Given only by the functions that take a
    /// [`Unit`] ([`written_range_or_why`]), never by those over
    /// [`Tokens`].
    MacroBody = 2,
}

/// A run of bytes of one file, and its tier.
///
/// `lo` and `hi` are Kiln's: offsets in its text of the file
/// (`SourceManager::text`), `lo < hi`. They are offsets in the file's
/// bytes exactly when Kiln changed nothing on loading the file
/// (`spec/edits.md` §2.3, `file_recoded`), which this module does not
/// look at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileRange {
    pub file: FileId,
    pub lo: u32,
    pub hi: u32,
    pub tier: Tier,
}

/// The file range of the tokens `span` covers, for a span that already
/// ends at the end of its last token (a written reference's `range`, a
/// declaration extent's `name`), or `None`.
///
/// Kiln's `editable_file_range` of `span`, unchanged, with its tier (the
/// module documentation). `None` for an empty span (version 0 of the API
/// has no insertion point, `spec/api.md` §5.4), wherever Kiln gives none
/// or an empty or reversed run, in a `<scratch space>` buffer (`#embed`'s
/// tokens), and (INTERIM) for a range that holds or is in a directive
/// line. A span that is one whole macro invocation is that invocation's
/// bytes, at tier 0, also when its one token came from an argument
/// (`ID(foo)` with `#define ID(x) x`: the seven bytes `ID(foo)`).
///
/// It does not look at the buffer's origin, its load report or its
/// bytes: `not_a_file`, `file_recoded` and `not_plain` are the callers'
/// (`spec/edits.md` §2.3).
///
/// It has no preprocessing record: a conditional directive line the
/// interim scan does not see (`??=if`) is not refused. A reader that holds
/// the unit's [`Tokens`] calls [`file_range_of_span_in`].
pub fn file_range_of_span(sm: &SourceManager, span: Span) -> Option<FileRange> {
    file_range_or_why(sm, span).ok()
}

/// [`file_range_of_span`], also refusing a range that holds or is in a
/// conditional directive line Kiln recorded ([`Tokens::cond_lines`],
/// [`CondLines`]; WP-216). The same answer when the unit kept no record.
pub fn file_range_of_span_in(tokens: &Tokens<'_>, span: Span) -> Option<FileRange> {
    file_range_or_why_in(tokens, span).ok()
}

/// [`file_range_or_why`], also refusing with [`NoRange::Directive`] a range
/// that holds or is in a conditional directive line Kiln recorded
/// ([`file_range_of_span_in`]).
///
/// # Errors
///
/// [`NoRange`]: the first of its cases that holds, in its order.
pub fn file_range_or_why_in(tokens: &Tokens<'_>, span: Span) -> Result<FileRange, NoRange> {
    range_or_why(tokens.sm(), tokens.cond_lines(), span)
}

/// Why [`file_range_of_span`] gives no range (`spec/edits.md` §2.3: its
/// `directive` row is [`NoRange::Directive`]; every other case is
/// `crossing`'s "Kiln gives no range"). Added by WP-068 so that
/// `slip_kiln::sites` carries this module's answer instead of finding it
/// again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoRange {
    /// The span is empty: version 0 of the API has no insertion point.
    Empty,
    /// Kiln's `editable_file_range` gives none.
    Kiln,
    /// Kiln's range is empty or reversed.
    Reversed,
    /// Kiln's range is in a `<scratch space>` buffer (`#embed`'s tokens).
    Scratch,
    /// The range holds or is in a directive line: a conditional directive
    /// line Kiln recorded ([`CondLines`], when the unit kept its record;
    /// WP-216), or (INTERIM, decision 10 of `spec/landed/api/WP-084.md`)
    /// a line whose first byte after blanks, splices and comments is `#`
    /// or `%:` (a line of a raw string or a comment counts too, until Kiln
    /// records every directive line: request KL1).
    Directive,
    /// The span is not one token: its range is not the range of the one
    /// token at its first location ([`token_range_or_why`]; added by the
    /// WP-068 review, finding F1).
    NotOneToken,
}

/// [`file_range_of_span`], with the reason when there is no range.
///
/// # Errors
///
/// [`NoRange`]: the first of its cases that holds, in its order.
pub fn file_range_or_why(sm: &SourceManager, span: Span) -> Result<FileRange, NoRange> {
    range_or_why(sm, None, span)
}

/// [`file_range_or_why`] with the unit's recorded conditional lines, when
/// it has them.
fn range_or_why(
    sm: &SourceManager,
    conds: Option<&CondLines>,
    span: Span,
) -> Result<FileRange, NoRange> {
    if span.lo == span.hi {
        return Err(NoRange::Empty);
    }
    let (file, lo, hi) = sm.editable_file_range(span).ok_or(NoRange::Kiln)?;
    // An AST node's end may lie before its begin (a structured binding's
    // member reference begins at its name and ends at the `[`): such a
    // span, or one Kiln maps to an empty or reversed range, is no range.
    if lo >= hi {
        return Err(NoRange::Reversed);
    }
    // Not a file the unit entered: `#embed`'s tokens, a `##` result.
    if sm.is_written_in_scratch_space(sm.loc(file, lo)) {
        return Err(NoRange::Scratch);
    }
    // A range that holds or is in a conditional directive line Kiln
    // recorded, so also one that holds part of a skipped group of its
    // inclusion (WP-216).
    if conds.is_some_and(|c| c.touches(file, lo, hi)) {
        return Err(NoRange::Directive);
    }
    // INTERIM (until Kiln records every directive line, request KL1,
    // ledger row 17; `spec/landed/api/WP-084.md` "Until Kiln answers"): a
    // range that holds a directive line is no range. It stays for the
    // directives other than conditionals, and for a unit without a record.
    if touches_directive(sm.text(file).as_bytes(), lo as usize, hi as usize) {
        return Err(NoRange::Directive);
    }
    Ok(FileRange { file, lo, hi, tier: derived_tier(sm, span) })
}

/// INTERIM: the tier of the range `editable_file_range` gave for `span`
/// (`spec/edits.md` §2.2), which that answer does not carry. Kiln's rules
/// 1 to 3 on the span as given: each end that is a macro location passes
/// its rule (`file_loc_at_macro_start`, `file_loc_at_macro_end`; both are
/// the identity on a file location), and the range is [`Tier::File`].
/// Otherwise Kiln answered through rule 4 (both ends in macro-argument
/// entries of one use of one parameter, moved to where the argument is
/// written), and the range is [`Tier::MacroArgument`].
///
/// This is the one place Slip derives a tier. It goes when Kiln's
/// `PpRecord::written_range` answers `editable_file_range`'s rules 1 to 3
/// with their place (`File`, or `Arg` for an invocation written in an
/// argument; Kiln WP-4966, the widening asked in Kiln PR #1539): the tier
/// is then that place, as it already is for [`Tier::MacroBody`].
fn derived_tier(sm: &SourceManager, span: Span) -> Tier {
    let whole = sm.file_loc_at_macro_start(span.lo).is_some()
        && sm.file_loc_at_macro_end(span.hi).is_some();
    if whole { Tier::File } else { Tier::MacroArgument }
}

/// A tier-2 range ([`Tier::MacroBody`]): Kiln's `PpRecord::written_range`
/// answer `Place::Body` for a span (Kiln WP-4966, `spec/pp.md` "Written
/// ranges" W1, W3), with the definition and the body tokens it covers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BodyRange {
    /// The bytes, at [`Tier::MacroBody`]: inside the definition's
    /// replacement list, holding no line break but a line splice's.
    pub range: FileRange,
    /// The definition whose replacement list holds them.
    pub def: DefIx,
    /// Its first and last body token the bytes cover (inclusive).
    pub toks: (u32, u32),
}

/// The bytes `span`'s tokens are written as in a replacement list, or
/// `None`: Kiln's `PpRecord::written_range` of `span` when its place is
/// `Place::Body` (WP-369). `None` when the unit kept no preprocessing
/// record, for an empty span, and for every other answer of Kiln's (a
/// refusal, `File`, `Arg`).
///
/// Kiln's `Ok` is W1: replacing the bytes replaces exactly the span's
/// tokens, in every expansion of the definition, and nothing else; the
/// bytes are inside the replacement list and hold no line break but a
/// line splice's. So neither the interim directive-line refusal nor the
/// recorded conditional lines apply: the bytes are on a `#define` line by
/// construction, and Kiln answers `Directive` for one that holds a line
/// break.
///
/// It does not look at the file's origin, its load report or its bytes
/// (`not_owned`, `file_recoded`, `not_plain` are the callers').
pub fn body_range(unit: &Unit<'_>, span: Span) -> Option<BodyRange> {
    if span.lo == span.hi {
        return None;
    }
    let record = unit.pp_record()?;
    let sm = unit.sm();
    let w = record.written_range(sm, span).ok()?;
    let Place::Body { def, toks } = w.place else { return None };
    if w.lo >= w.hi || sm.is_written_in_scratch_space(sm.loc(w.file, w.lo)) {
        return None;
    }
    let range = FileRange { file: w.file, lo: w.lo, hi: w.hi, tier: Tier::MacroBody };
    Some(BodyRange { range, def, toks })
}

/// The file range of `span` at any tier: [`file_range_or_why_in`] over the
/// unit's tokens (tiers 0 and 1, as there), and, where Kiln's
/// `editable_file_range` gives no range ([`NoRange::Kiln`]), the span's
/// bytes in a replacement list at [`Tier::MacroBody`] ([`body_range`];
/// WP-369, macro-site design V2). Every other refusal stands, and a span
/// `editable_file_range` answers keeps that answer: a name that is a whole
/// expansion of an object-like macro (`f` of `#define N f`) keeps the
/// invocation `N`, at tier 0.
///
/// # Errors
///
/// [`file_range_or_why_in`]'s; [`NoRange::Kiln`] also when Kiln's
/// `written_range` has no body range for the span.
pub fn written_range_or_why(unit: &Unit<'_>, span: Span) -> Result<FileRange, NoRange> {
    match file_range_or_why_in(&unit.tokens(), span) {
        Err(NoRange::Kiln) => body_range(unit, span).map(|b| b.range).ok_or(NoRange::Kiln),
        r => r,
    }
}

/// [`file_range`] at any tier: the tokens from the one at `first` to the
/// one at `last`, as there, and their range by [`written_range_or_why`].
pub fn written_range(unit: &Unit<'_>, first: Loc, last: Loc) -> Option<FileRange> {
    let tokens = unit.tokens();
    if !tokens.is_token_start(first) || !tokens.is_token_start(last) {
        return None;
    }
    let end = tokens.token_end(last)?;
    written_range_or_why(unit, Span::new(first, end)).ok()
}

/// [`file_range_or_why`] of a span that must be **one token** (a name
/// token, `slip_kiln::sites`): the range of `span` when it is the range of
/// the one token at `span.lo` ([`file_range`]`(unit, span.lo, span.lo)`,
/// Kiln's end of that token), else [`NoRange::NotOneToken`].
///
/// A span of several tokens can have a range that is good for each of its
/// ends (`n::m` with `#define m m`: Kiln's range over two file-location
/// ends holds the whole invocation `m`), so the tokens between are not
/// looked at by the range alone. When `span` itself has no range, that
/// reason is given (a span of several tokens that [`file_range_or_why`]
/// refuses is refused for that reason).
///
/// # Errors
///
/// [`NoRange`]: [`file_range_or_why`]'s, or [`NoRange::NotOneToken`].
pub fn token_range_or_why(unit: &Unit<'_>, span: Span) -> Result<FileRange, NoRange> {
    let whole = file_range_or_why_in(&unit.tokens(), span)?;
    if file_range(unit, span.lo, span.lo) == Some(whole) {
        Ok(whole)
    } else {
        Err(NoRange::NotOneToken)
    }
}

/// The file range of the tokens from the one at `first` to the one at
/// `last` (the locations of their first characters, as an expression's
/// `begin_loc` and `end_loc` are), or `None`.
///
/// `None` unless `first` and `last` are each the start of a token as
/// Kiln's lexer and parser see it ([`Unit::is_token_start`]: an AST node
/// can begin inside a token, as a call of a user-defined literal begins
/// at its suffix; a split `>` and its remainder token are token starts).
/// The span ends at Kiln's split-aware end of the last token
/// ([`Unit::token_end`], using `Ast::split_greaters`, Kiln WP-2542);
/// `None` when that has none, else [`file_range_of_span_in`].
pub fn file_range(unit: &Unit<'_>, first: Loc, last: Loc) -> Option<FileRange> {
    file_range_of_tokens(&unit.tokens(), first, last)
}

/// [`file_range`] over a unit's [`Tokens`] (the same function, for a
/// reader that holds the tokens rather than the unit: `Tokens` is `Sync`).
pub fn file_range_of_tokens(tokens: &Tokens<'_>, first: Loc, last: Loc) -> Option<FileRange> {
    if !tokens.is_token_start(first) || !tokens.is_token_start(last) {
        return None;
    }
    let end = tokens.token_end(last)?;
    file_range_of_span_in(tokens, Span::new(first, end))
}

/// INTERIM: whether the bytes `lo..hi` of `text` hold a directive line or
/// lie in one: the line `lo` is on, or a line that starts inside
/// `lo..hi`, whose first byte after blanks, line splices and comments is
/// `#` or `%:`. Every skipped group is bounded by such lines. It can only
/// refuse: a raw string or a comment holding such a line is refused too.
fn touches_directive(text: &[u8], lo: usize, hi: usize) -> bool {
    let first = text[..lo].iter().rposition(|&c| c == b'\n').map_or(0, |k| k + 1);
    std::iter::once(first)
        .chain((lo..hi).filter(|&k| text[k] == b'\n').map(|k| k + 1))
        .any(|start| starts_with_hash(text, start))
}

/// Whether the line at `k` begins, after blanks, splices and comments,
/// with `#` or `%:`.
fn starts_with_hash(text: &[u8], mut k: usize) -> bool {
    loop {
        match text.get(k..).unwrap_or_default() {
            [b' ' | b'\t' | b'\x0b' | b'\x0c' | b'\r', ..] => k += 1,
            [b'\\', b'\n', ..] => k += 2,
            [b'\\', b'\r', b'\n', ..] => k += 3,
            [b'/', b'*', rest @ ..] => match rest.windows(2).position(|w| w == b"*/") {
                Some(p) => k += 2 + p + 2,
                None => return false,
            },
            [b'#', ..] | [b'%', b':', ..] => return true,
            _ => return false,
        }
    }
}

/// Bound on a walk to the root (`spec/landed/api/WP-084.md`): every step
/// moves to an older entry or an enclosing inclusion, so a chain is
/// finite; the bound only guards a malformed table.
const MAX_DEPTH: usize = 1 << 16;

/// The order of `a` and `b` in the unit's token sequence after phase 4
/// (`spec/api.md` §1 "Unit order").
///
/// Each location has a chain from a root buffer down to it: a macro
/// location's parent is where its entry's expansion begins
/// (`expansion_info(..).expansion.lo`: the invocation for a macro entry,
/// the parameter in the replacement list for an argument), a file
/// location's parent is the `#include` that entered its inclusion
/// (`include_loc`), and a location with neither is a root. The order is
/// that of the chains from the root, compared element by element by raw
/// location; a chain that is a prefix of the other comes first (an
/// invocation before the tokens it expands to, an `#include` before the
/// included file's tokens).
///
/// Within one inclusion and within one expansion entry, raw locations are
/// in text order, and the entries that share a parent location (an
/// argument split over several entries) are in creation order, which is
/// raw order; so for two tokens of the sequence this is their order
/// there. It is a total order on all locations: equal exactly when `a ==
/// b`. Locations that are no token of the sequence (an invocation's
/// parentheses, an argument as written) are placed by the same rule.
/// The invalid location is a root and comes first. Then the predefines
/// buffer (`<built-in>`), which the preprocessor reads before the main
/// file although it creates it after: it holds the command line's macros
/// and the `#include` lines of `-include`, so every location of a forced
/// header comes before every location of the main file. Then the other
/// roots (the main file, a buffer never included, the `<scratch space>`
/// buffer of an `#embed`) in raw order. That is wrong for `#embed`: its
/// tokens are written in a fresh scratch buffer, a root Kiln links to no
/// directive, so they sort after the main file (`spec/landed/api/WP-084.md`
/// "Until Kiln answers").
///
/// Each call walks both chains (two allocations); a large sort pays that
/// per comparison.
///
/// # Panics
/// When a chain is longer than 2^16 locations, which only a malformed
/// location table makes.
pub fn unit_order(sm: &SourceManager, a: Loc, b: Loc) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    // One inclusion or one entry: raw order.
    if sm.same_entry_distance(a, b).is_some() || sm.same_entry_distance(b, a).is_some() {
        return a.to_raw().cmp(&b.to_raw());
    }
    let (pa, pb) = (chain(sm, a), chain(sm, b));
    // Root first: compare from the far ends.
    for (k, (x, y)) in pa.iter().rev().zip(pb.iter().rev()).enumerate() {
        if x != y {
            if k == 0 {
                return root_rank(sm, *x).cmp(&root_rank(sm, *y)).then(x.cmp(y));
            }
            return x.cmp(y);
        }
    }
    pa.len().cmp(&pb.len())
}

/// The rank of a root (raw location) in unit order: the invalid location,
/// then the predefines buffer, then the rest. The predefines buffer is
/// the in-memory buffer the preprocessor names `<built-in>` when it
/// enters the main file (Kiln `Preprocessor::enter_main_file`), the name
/// Kiln's own `-E` printer recognises it by.
fn root_rank(sm: &SourceManager, raw: u32) -> u8 {
    let loc = Loc::from_raw(raw);
    if !loc.is_valid() {
        return 0;
    }
    let builtin = !loc.is_macro()
        && sm.offset_of(loc).is_some_and(|(f, _)| {
            sm.file_origin(f) == FileOrigin::Virtual && sm.file_name(f) == "<built-in>"
        });
    if builtin { 1 } else { 2 }
}

/// The chain of `loc` to its root, `loc` first, as raw locations.
///
/// # Panics
/// When the chain is longer than `MAX_DEPTH`, which only a malformed
/// location table makes (every step goes to an older entry or an
/// enclosing inclusion).
fn chain(sm: &SourceManager, mut loc: Loc) -> Vec<u32> {
    let mut out = Vec::new();
    for _ in 0..MAX_DEPTH {
        out.push(loc.to_raw());
        let parent = if loc.is_macro() {
            sm.expansion_info(loc).map_or(Loc::INVALID, |e| e.expansion.lo)
        } else {
            sm.include_loc(loc)
        };
        if !parent.is_valid() {
            return out;
        }
        loc = parent;
    }
    panic!("unit_order: a chain of locations longer than {MAX_DEPTH} from {loc:?}");
}
