//! What `##` makes of a name (`spec/edits.md` §2.2, "An argument also
//! stringised or pasted"; `spec/landed/edits/WP-1102.md`).
//!
//! Only the front end's preprocessing record is read: which tokens were
//! made of an argument (`PpRecord::fates`), and by which definition, of
//! what, and with what text a token was made (`made`, `made_text`).

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::pp::{Fate, IncOutcome, MadeKind, Origin, PpRecord, SpelledIn};
use slip_kiln::kiln::source::{FileId, Loc, Span};

use super::free_in::file_place;
use crate::relocate::fates::{Account, made_reach_nothing};

/// A note and its place: a range of a file, or none for a definition that
/// no file holds.
pub(super) type Note = (Option<(FileId, u64, u64)>, Vec<u8>);

/// Tokens of macro arguments, each with its range.
pub(super) type Arguments = BTreeMap<Loc, (FileId, u64, u64)>;

/// Bound on the substitutions followed back to a made token, and on the
/// pastes a token takes part in.
const MAX_STEPS: usize = 1 << 16;

/// The token of the macro argument that the name at `name` was substituted
/// from; `None` for a name that is not written in an argument.
pub(super) fn argument(unit: &Unit<'_>, name: Loc) -> Option<Loc> {
    match unit.pp_record()?.spelled_in(unit.sm(), name) {
        SpelledIn::Arg(at) => Some(at),
        _ => None,
    }
}

/// `arguments`, and the same bytes in every other inclusion of their files.
pub(super) fn in_every_inclusion(unit: &Unit<'_>, arguments: Arguments) -> Arguments {
    let (Some(pp), false) = (unit.pp_record(), arguments.is_empty()) else { return arguments };
    let sm = unit.sm();
    let mut bases: BTreeMap<&[u8], Vec<Loc>> = BTreeMap::new();
    for inc in pp.incs() {
        if let IncOutcome::Entered { base } = inc.outcome
            && let Some(path) = inc.file.and_then(|file| unit.real_path(file))
        {
            bases.entry(path).or_default().push(base);
        }
    }
    let mut all = arguments.clone();
    for &place in arguments.values() {
        let (Some(path), Ok(lo)) = (unit.real_path(place.0), u32::try_from(place.1)) else {
            continue;
        };
        let inclusions = bases.get(path).into_iter().flatten();
        for at in inclusions.filter_map(|&base| sm.loc_in_range_of(base, lo)) {
            all.entry(at).or_insert(place);
        }
    }
    all
}

/// The notes on the macro argument at `at`, whose edit writes `new`: for
/// each token that `##` makes of it and somebody gets, one at the argument
/// and one at the definition that pastes. `edited` is every argument that
/// gets `new`. None when no copy is pasted: one that only `#` reads, and one
/// pasted with nothing, which the front end records as delivered.
pub(super) fn of_argument(
    unit: &Unit<'_>,
    at: Loc,
    edited: &BTreeSet<Loc>,
    new: &str,
) -> Vec<Note> {
    let (Some(pp), sm) = (unit.pp_record(), unit.sm()) else { return Vec::new() };
    let mut todo: Vec<Loc> =
        Account::of(Some(pp), sm, at).pasted.into_iter().map(|(_, made)| made).collect();
    let mut seen = BTreeSet::new();
    let mut notes = Vec::new();
    while let Some(made) = todo.pop() {
        if seen.len() >= MAX_STEPS || !seen.insert(made) {
            continue;
        }
        // A token that is pasted in its turn is told of by what it becomes.
        let mut last = false;
        for fate in pp.fates_of_made(sm, made) {
            match fate {
                Fate::Pasted { made } => todo.push(made),
                _ => last = true,
            }
        }
        if last && !made_reach_nothing(pp, sm, vec![made]) {
            notes.extend(Paste::of(unit, pp, made).and_then(|p| p.edited(unit, at, edited, new)));
        }
    }
    notes.into_iter().flatten().collect()
}

/// The notes on the name at `name`, which `##` made: one at the definition
/// that pastes, and one at each operand that is written as an argument.
pub(super) fn of_name(unit: &Unit<'_>, name: Loc) -> Vec<Note> {
    let paste = unit.pp_record().and_then(|pp| {
        let made = made_by_paste(pp, unit, name)?;
        Some((pp, Paste::of(unit, pp, made)?))
    });
    paste.map(|(pp, p)| p.operands(unit, pp)).unwrap_or_default()
}

/// The token made by `##` that the one at `at` is, or was substituted from.
fn made_by_paste(pp: &PpRecord, unit: &Unit<'_>, mut at: Loc) -> Option<Loc> {
    for _ in 0..MAX_STEPS {
        match pp.origin(unit.sm(), at) {
            Origin::Arg { from, .. } => at = from,
            Origin::Made { kind: MadeKind::Paste, .. } => return Some(at),
            _ => return None,
        }
    }
    None
}

/// A token that `##` made.
struct Paste<'u> {
    made: Loc,
    text: &'u str,
    /// The macro whose definition pastes.
    by: &'u str,
    /// The note at its definition.
    definition: Note,
}

impl<'u> Paste<'u> {
    fn of(unit: &'u Unit<'_>, pp: &'u PpRecord, made: Loc) -> Option<Paste<'u>> {
        let record = pp.made(unit.sm(), made)?;
        let def = &pp.def(pp.exp(record.exp?).def).def;
        let by = unit.ast().symbols().as_str(def.name());
        let text = pp.made_text(unit.sm(), made)?;
        let none = BTreeSet::new();
        let operands: Option<Vec<String>> = record
            .operands
            .iter()
            .map(|&o| Some(format!("`{}`", operand(unit, pp, o, &none, "", MAX_DEPTH)?)))
            .collect();
        let operands = operands?.join(" and ");
        let at = file_place(unit, def.span()).filter(|at| unit.real_path(at.0).is_some());
        let nowhere = if at.is_none() { ", which no file defines," } else { "" };
        let message = format!("the macro `{by}`{nowhere} pastes {operands} into `{text}`");
        Some(Paste { made, text, by, definition: (at, message.into()) })
    }

    /// The notes for the argument at `at`, which is edited.
    fn edited(
        self,
        unit: &Unit<'_>,
        at: Loc,
        edited: &BTreeSet<Loc>,
        new: &str,
    ) -> Option<Vec<Note>> {
        let pp = unit.pp_record()?;
        let (place, written) = argument_text(unit, at)?;
        let Paste { made, text, by, definition } = self;
        let after = after(unit, pp, made, edited, new, MAX_DEPTH)
            .map_or_else(|| "changes".to_owned(), |after| format!("becomes `{after}`"));
        let message = format!(
            "the argument `{written}` is also pasted by the macro `{by}`: the made token \
             `{text}` {after}"
        );
        Some(vec![definition, (Some(place), message.into())])
    }

    /// The notes for the token itself and its operands.
    fn operands(self, unit: &Unit<'_>, pp: &PpRecord) -> Vec<Note> {
        let Paste { made, text, by, definition } = self;
        let operands = pp.made(unit.sm(), made).map_or(&[][..], |m| m.operands);
        let arguments = operands.iter().filter_map(|&o| {
            let (place, written) = argument_text(unit, argument(unit, o)?)?;
            let message =
                format!("the argument `{written}` is pasted into `{text}` by the macro `{by}`");
            Some((Some(place), message.into()))
        });
        std::iter::once(definition).chain(arguments).collect()
    }
}

/// Bound on pastes of pasted tokens whose text is put together.
const MAX_DEPTH: usize = 64;

/// The text of the token made at `made` once each argument of `edited` says
/// `new`; `None` when its operands do not give the text it has.
fn after(
    unit: &Unit<'_>,
    pp: &PpRecord,
    made: Loc,
    edited: &BTreeSet<Loc>,
    new: &str,
    depth: usize,
) -> Option<String> {
    let depth = depth.checked_sub(1)?;
    let operands = pp.made(unit.sm(), made)?.operands;
    let text = |edited: &BTreeSet<Loc>| -> Option<String> {
        operands.iter().map(|&o| operand(unit, pp, o, edited, new, depth)).collect()
    };
    (text(&BTreeSet::new())? == pp.made_text(unit.sm(), made)?).then(|| text(edited))?
}

/// The text of the operand at `at`, a token that a macro made or one that is
/// written somewhere, once each argument of `edited` says `new`.
fn operand(
    unit: &Unit<'_>,
    pp: &PpRecord,
    at: Loc,
    edited: &BTreeSet<Loc>,
    new: &str,
    depth: usize,
) -> Option<String> {
    let sm = unit.sm();
    if let Some(made) = made_by_paste(pp, unit, at) {
        if edited.is_empty() {
            return pp.made_text(sm, made).map(str::to_owned);
        }
        return after(unit, pp, made, edited, new, depth);
    }
    if argument(unit, at).is_some_and(|a| edited.contains(&a)) {
        return Some(new.to_owned());
    }
    let lo = sm.spelling_loc(at);
    sm.span_text(Span::new(lo, unit.token_end(lo)?)).map(str::to_owned)
}

/// The place and the text of the argument's token at `at`.
fn argument_text<'u>(unit: &'u Unit<'_>, at: Loc) -> Option<((FileId, u64, u64), &'u str)> {
    let span = Span::new(at, unit.token_end(at)?);
    Some((file_place(unit, span)?, unit.sm().span_text(span)?))
}
