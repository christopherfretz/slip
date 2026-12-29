//! What became of the places that spell a name and that the walk of a unit
//! did not account for (`spec/edits.md` §8.4, WP-947), read from Kiln's
//! preprocessing record and nothing else.
//!
//! [`crate::scan`] finds the places (Kiln's raw lexer); `PpRecord::fates`
//! says for each, in every range the unit entered the file in, what became
//! of the token. No macro is expanded and no argument is delimited here.

use std::collections::BTreeMap;

use slip_model::uncovered::{Uncovered, UncoveredClass};

use crate::Unit;
use crate::kiln::pp::{Fate, IncOutcome, PpRecord};
use crate::kiln::source::{FileId, FileOrigin, Loc};
use crate::scan::scan;

/// Every identifier `name` in the unit's input files for which `covered`
/// (the input's index, the token's range) is false, with its class: in the
/// files `wanted` accepts by their real path, ascending by `(input, lo)`.
///
/// A file that Kiln changed on loading (a byte-order mark, bytes that are
/// not UTF-8), whose offsets are then not the file's, has no place: what is
/// absent is not classified. So has a file that spells `name` only through
/// universal character names or line splices.
pub fn uncovered(
    unit: &Unit<'_>,
    name: &[u8],
    wanted: &dyn Fn(&[u8]) -> bool,
    covered: &dyn Fn(u64, u64, u64) -> bool,
) -> Vec<Uncovered> {
    let sm = unit.sm();
    let mut out = Vec::new();
    // Made when the first place is found: most units have none.
    let mut entered: Option<Entered> = None;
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
            let class = entered.class(unit, file, hit.lo);
            out.push(Uncovered { input, lo: hit.lo, hi: hit.hi, class });
        }
    }
    // Two spellings of a path can be two files here and one input: a place
    // is dropped only if both say so.
    out.sort_unstable_by_key(|u| (u.input, u.lo, rank(u.class)));
    out.dedup_by_key(|u| (u.input, u.lo));
    out
}

/// The order in which one class of a place stands over another.
fn rank(class: UncoveredClass) -> u8 {
    match class {
        UncoveredClass::Received => 0,
        UncoveredClass::MadeOperand => 1,
        UncoveredClass::Other => 2,
        UncoveredClass::DroppedArgument => 3,
    }
}

/// Whether `text` has the bytes of `name`.
fn contains(text: &[u8], name: &[u8]) -> bool {
    !name.is_empty() && text.windows(name.len()).any(|w| w == name)
}

/// The ranges each file was entered in.
struct Entered {
    ranges: BTreeMap<FileId, Vec<Loc>>,
    /// The unit defines a macro of the name: a dropped token of that
    /// spelling need not be a declared name's.
    macro_name: bool,
}

impl Entered {
    fn of(unit: &Unit<'_>, name: &[u8]) -> Entered {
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
        Entered { ranges, macro_name }
    }

    /// The class of the token at byte `lo` of `file` over every range the
    /// file was entered in.
    fn class(&self, unit: &Unit<'_>, file: FileId, lo: u64) -> UncoveredClass {
        let (Some(pp), Some(ranges), Ok(lo)) =
            (unit.pp_record(), self.ranges.get(&file), u32::try_from(lo))
        else {
            return UncoveredClass::Other;
        };
        let mut all_dropped = !self.macro_name;
        let mut made = false;
        let mut received = false;
        for &base in ranges {
            let Some(at) = unit.sm().loc_in_range_of(base, lo) else {
                all_dropped = false;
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
                    Fate::Stringized { .. } | Fate::Pasted { .. } => made = true,
                    Fate::Delivered { .. } => received = true,
                    Fate::Dropped { arg: None, .. }
                    | Fate::Invoked { .. }
                    | Fate::Directive { .. }
                    | Fate::Unrecorded => otherwise = true,
                }
            }
            all_dropped &= dropped && !otherwise;
        }
        if received {
            UncoveredClass::Received
        } else if made {
            UncoveredClass::MadeOperand
        } else if all_dropped {
            UncoveredClass::DroppedArgument
        } else {
            UncoveredClass::Other
        }
    }
}

/// Whether argument `arg` of expansion `exp` has the written token at `at`
/// itself, not a copy that an outer expansion carried to it.
fn written_argument(pp: &PpRecord, exp: crate::kiln::pp::ExpIx, arg: u32, at: Loc) -> bool {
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
        let mut all = [DroppedArgument, Other, MadeOperand, Received];
        all.sort_by_key(|&c| rank(c));
        assert_eq!(all, [Received, MadeOperand, Other, DroppedArgument]);
    }
}
