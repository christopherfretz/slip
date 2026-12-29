//! The second judge of a migration's image: what the compiler of each
//! command emits for it (`spec/landed/migrate/WP-713.md`).

mod asm;
pub(crate) mod build;
pub(crate) mod compare;
mod identity;
mod judge;
mod order;
mod printed;
mod tree;

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::symbols::{Owners, SymbolRow};
use slip_model::relaxed::Gap;

pub(crate) use judge::{Answer, Asked, Compilers, Judge, Outside, Reader, Same};
pub(crate) use order::{ByOrder, Rule};

/// The rows of one unit's source and image, by the keys of the source: of
/// what a rule touches and of what has an assembler name. The owners are of
/// both.
#[derive(Debug)]
pub(crate) struct Sides {
    pub source: Vec<SymbolRow>,
    pub image: Vec<SymbolRow>,
    pub owners: Owners,
    /// The texts of printed macro arguments that verify accepted for this image
    /// and this reader.
    pub texts: AcceptedTexts,
    /// The gaps of those arguments that have one in the source and in the image.
    pub gaps: AcceptedGaps,
    /// For the report only: where these arguments are in the source.
    pub arguments: Arguments,
    /// The source or the image has a variable with a name that the program gave
    /// (`asm`), or an `asm` whose text has the symbol of the name of a type
    /// (`spec/landed/migrate/WP-915.md` §2). What that symbol stands for can be
    /// the program's.
    pub given_objects: bool,
}

/// Pairs of [`slip_model::relaxed::text_digest`], before and after, as they are
/// in [`slip_model::relaxed::Accepted::texts`].
pub(crate) type AcceptedTexts = BTreeSet<(Digest, Digest)>;

/// Pairs of gaps, in the source and in the image, as they are in
/// [`slip_model::relaxed::Accepted::gaps`].
pub(crate) type AcceptedGaps = BTreeSet<(Gap, Gap)>;

/// By a pair of texts the gaps in the source of the units that verify accepted with
/// it. A unit with several printed arguments does not say which is of which text, so
/// each of its texts has them all. Nothing is accepted by this.
pub(crate) type Arguments = BTreeMap<(Digest, Digest), BTreeSet<Gap>>;

impl Sides {
    pub fn both(&self) -> (&[SymbolRow], &[SymbolRow]) {
        (&self.source, &self.image)
    }
}

/// The symbols that a reader is refused for, if the front end has no name for
/// one of them; empty for a refusal of another kind.
pub(crate) type Nameless = BTreeMap<String, Owned>;

/// Whose one of them is. Both are empty if the movers of the refusal say it: its
/// entity, or its users where it has no owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Owned {
    /// Its owners, by their unit ids.
    pub units: BTreeSet<Digest>,
    /// The entities that use it, for when no owner moves.
    pub users: BTreeSet<Digest>,
}

/// The symbols that a refusal is about, for a report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SymbolList {
    /// They are in both texts, or in one of them, and are not the same. Otherwise
    /// nothing is known of them.
    pub differ: bool,
    pub count: u64,
    /// At most [`SymbolList::MOST`] of them, by the names that the comparison has.
    pub first: Vec<String>,
}

impl SymbolList {
    pub const MOST: usize = 3;

    /// Those of `symbols`, with `first` before the others if it is one of them.
    fn of(symbols: &BTreeSet<String>, first: &str, differ: bool) -> Self {
        let others = symbols.iter().filter(|symbol| *symbol != first);
        let all = symbols.get(first).into_iter().chain(others);
        let count = symbols.len() as u64;
        Self { differ, count, first: all.take(Self::MOST).cloned().collect() }
    }

    /// The symbols without a name, of which nobody knows whether they differ.
    fn unknown(nameless: &Nameless, first: &str) -> Self {
        Self::of(&nameless.keys().cloned().collect(), first, false)
    }
}

#[cfg(test)]
pub(crate) mod tests;
