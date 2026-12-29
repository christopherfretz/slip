//! What became of the places that spell a name and that the walk of a unit
//! did not account for (`spec/edits.md` §8.4, WP-947), read from Kiln's
//! preprocessing record and nothing else.
//!
//! [`crate::scan`] finds the places (Kiln's raw lexer); `PpRecord::fates`
//! says for each, in every range the unit entered the file in, what became
//! of the token. No macro is expanded and no argument is delimited here.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::uncovered::{Uncovered, UncoveredClass};

use crate::Unit;
use crate::kiln::pp::{ExpIx, Fate, IncOutcome, PpRecord, PpRecordScope};
use crate::kiln::source::{FileId, FileOrigin, Loc, Span};
use crate::scan::scan;

/// Every identifier `name` in the unit's input files for which `covered`
/// (the input's index, the token's range) is false, with its class: in the
/// files `wanted` accepts by their real path, ascending by `(input, lo)`.
///
/// A file with bytes that are not UTF-8, which Kiln replaces on loading, so
/// that its offsets are not the file's, has no place: what is absent is not
/// classified. So is a place the record says nothing exact of
/// ([`Entered::class`]). A file that spells `name` only through universal
/// character names or line splices has no place either.
pub fn uncovered(
    unit: &Unit<'_>,
    name: &[u8],
    wanted: &dyn Fn(&[u8]) -> bool,
    covered: &dyn Fn(u64, u64, u64) -> bool,
) -> Vec<Uncovered> {
    let sm = unit.sm();
    let mut out = Vec::new();
    // Made when the first place is found: most units have none.
    let mut entered: Option<Entered<'_>> = None;
    for file in sm.file_ids() {
        if sm.file_origin(file) == FileOrigin::Virtual || !sm.load_report(file).is_clean() {
            continue;
        }
        let Some(path) = unit.real_path(file).filter(|p| wanted(p)) else { continue };
        let Ok(input) = unit.inputs().binary_search_by(|f| f.path.as_slice().cmp(path)) else {
            continue;
        };
        let input = input as u64;
        let text = sm.text(file).as_bytes();
        if !contains(text, name) {
            continue;
        }
        for hit in scan(text, name) {
            if hit.mention || covered(input, hit.lo, hit.hi) {
                continue;
            }
            let entered = entered.get_or_insert_with(|| Entered::of(unit, name));
            out.push((input, hit.lo, hit.hi, entered.class(unit, file, hit.lo)));
        }
    }
    // Two spellings of a path can be two files here and one input: a place
    // is dropped only if both say so, and classed only if both class it.
    out.sort_unstable_by_key(|&(input, lo, _, class)| (input, lo, rank(class)));
    out.dedup_by_key(|&mut (input, lo, ..)| (input, lo));
    out.into_iter()
        .filter_map(|(input, lo, hi, class)| Some(Uncovered { input, lo, hi, class: class? }))
        .collect()
}

/// The order in which one class of a place stands over another (`None`: not
/// classed).
fn rank(class: Option<UncoveredClass>) -> u8 {
    match class {
        Some(UncoveredClass::Received) => 0,
        None => 1,
        Some(UncoveredClass::MadeOperand) => 2,
        Some(UncoveredClass::Other) => 3,
        Some(UncoveredClass::DroppedArgument) => 4,
    }
}

/// Whether `text` has the bytes of `name`.
fn contains(text: &[u8], name: &[u8]) -> bool {
    !name.is_empty() && text.windows(name.len()).any(|w| w == name)
}

/// The ranges each file was entered in.
struct Entered<'n> {
    /// The old name.
    name: &'n [u8],
    ranges: BTreeMap<FileId, Vec<Loc>>,
    /// The unit defines a macro of the name: a dropped token of that
    /// spelling need not be a declared name's.
    macro_name: bool,
}

impl<'n> Entered<'n> {
    fn of(unit: &Unit<'_>, name: &'n [u8]) -> Entered<'n> {
        let mut ranges: BTreeMap<FileId, Vec<Loc>> = BTreeMap::new();
        if let Some(main) = unit.main_file() {
            ranges.entry(main).or_default().push(unit.sm().loc(main, 0));
        }
        let mut macro_name = false;
        if let Some(pp) = unit.pp_record() {
            for inc in pp.incs() {
                if let (Some(file), IncOutcome::Entered { base }) = (inc.file, inc.outcome) {
                    ranges.entry(file).or_default().push(base);
                }
            }
            let symbols = unit.ast().symbols();
            macro_name = pp.defs().iter().any(|d| symbols.as_str(d.def.name()).as_bytes() == name);
        }
        for list in ranges.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        Entered { name, ranges, macro_name }
    }

    /// The class of the token at byte `lo` of `file` over every range the
    /// file was entered in. `None`: the record does not say it exactly. It
    /// has no range of the file, its walk is not closed
    /// ([`Fate::Unrecorded`]), or a directive took the token that is none of
    /// the preprocessor's own ([`preprocessing_only`]): a `#pragma` is read
    /// by the compiler, and what it names no record says.
    fn class(&self, unit: &Unit<'_>, file: FileId, lo: u64) -> Option<UncoveredClass> {
        let pp = unit.pp_record().filter(|pp| pp.scope() == PpRecordScope::Full)?;
        let ranges = self.ranges.get(&file)?;
        let lo = u32::try_from(lo).ok()?;
        let mut all_dropped = !self.macro_name;
        let mut made = false;
        let mut received = false;
        let mut exact = true;
        for &base in ranges {
            let Some(at) = unit.sm().loc_in_range_of(base, lo) else {
                exact = false;
                continue;
            };
            // No fate: a token of a skipped group, or no token of the unit.
            let mut dropped = false;
            let mut otherwise = false;
            for (_, fate) in pp.fates(unit.sm(), at) {
                match fate {
                    Fate::Dropped { exp, arg: Some(arg) } => {
                        dropped = true;
                        otherwise |= !written_argument(pp, exp, arg, at);
                    }
                    Fate::Stringized { made: token } | Fate::Pasted { made: token } => {
                        made = true;
                        match self.made(unit, pp, token) {
                            Some(true) => received = true,
                            Some(false) => {}
                            None => exact = false,
                        }
                    }
                    Fate::Delivered { .. } => received = true,
                    Fate::Directive { exp } => {
                        otherwise = true;
                        exact &= preprocessing_only(pp, at, exp);
                    }
                    Fate::Unrecorded => exact = false,
                    Fate::Dropped { arg: None, .. } | Fate::Invoked { .. } => otherwise = true,
                }
            }
            all_dropped &= dropped && !otherwise;
        }
        if received {
            Some(UncoveredClass::Received)
        } else if !exact {
            None
        } else if made {
            Some(UncoveredClass::MadeOperand)
        } else if all_dropped {
            Some(UncoveredClass::DroppedArgument)
        } else {
            Some(UncoveredClass::Other)
        }
    }

    /// Whether the parser received the old name itself through the token
    /// made at `made` (`f` joined with nothing), or through one made from
    /// it; `None` when the record does not say, or a `_Pragma` or another
    /// directive the compiler reads took it.
    fn made(&self, unit: &Unit<'_>, pp: &PpRecord, made: Loc) -> Option<bool> {
        let mut open = vec![made];
        let mut seen = BTreeSet::new();
        let mut received = false;
        while let Some(token) = open.pop() {
            if !seen.insert(token) {
                continue;
            }
            for fate in pp.fates_of_made(unit.sm(), token) {
                match fate {
                    Fate::Stringized { made } | Fate::Pasted { made } => open.push(made),
                    Fate::Delivered { .. } => {
                        let text = pp.made_text(unit.sm(), token)?;
                        received |= text.as_bytes() == self.name;
                    }
                    Fate::Directive { exp } if !preprocessing_only(pp, token, exp) => return None,
                    Fate::Unrecorded => return None,
                    Fate::Directive { .. } | Fate::Dropped { .. } | Fate::Invoked { .. } => {}
                }
            }
        }
        Some(received)
    }
}

/// Whether the directive that took the token at `at` (carried there by the
/// expansion `exp`) is one of the preprocessor alone: a condition, a
/// `#define`, an `#undef`, an inclusion or a `#line`. The record has no row
/// for another one, a `#pragma` among them.
fn preprocessing_only(pp: &PpRecord, at: Loc, exp: Option<ExpIx>) -> bool {
    let at = exp.map_or(at, |mut e| {
        while let Some(outer) = pp.parent(e) {
            e = outer;
        }
        pp.exp(e).name
    });
    let holds = |s: Span| s.lo <= at && at < s.hi;
    pp.conds().iter().any(|c| holds(c.directive()))
        || pp.defs().iter().any(|d| holds(Span::new(d.hash, d.end)))
        || pp.undefs().iter().any(|u| u.name_loc == at)
        || pp.incs().iter().any(|i| holds(i.directive()))
        || pp.line_directives().iter().any(|l| holds(l.directive()))
}

/// Whether argument `arg` of expansion `exp` has the written token at `at`
/// itself, not a copy that an outer expansion carried to it.
fn written_argument(pp: &PpRecord, exp: ExpIx, arg: u32, at: Loc) -> bool {
    pp.args(exp).nth(arg as usize).is_some_and(|a| a.toks.contains(&at))
}

#[cfg(test)]
mod tests {
    use super::{UncoveredClass, rank};

    // `spec/edits.md` §8.4 (WP-947): what one record says against a drop
    // stands, whatever another says.
    #[test]
    fn a_drop_stands_over_no_other_class() {
        use UncoveredClass::{DroppedArgument, MadeOperand, Other, Received};
        let mut all = [Some(DroppedArgument), Some(Other), Some(MadeOperand), None, Some(Received)];
        all.sort_by_key(|&c| rank(c));
        assert_eq!(
            all,
            [Some(Received), None, Some(MadeOperand), Some(Other), Some(DroppedArgument)]
        );
    }
}
