//! The second judge of a migration's image: what the compiler of each
//! command emits for it (`spec/landed/migrate/WP-713.md`).

mod asm;
pub(crate) mod build;
pub(crate) mod compare;
mod identity;
mod judge;
mod order;
mod tree;

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::symbols::{NameTexts, Owners, SymbolRow};

pub(crate) use compare::ChangedText;
pub(crate) use judge::{Answer, Asked, Compilers, Judge, Outside, Reader, Same};
pub(crate) use order::{ByOrder, Rule};

/// What stands for the compiler's text of the name of the function around it.
pub(crate) const FUNCTION_NAME: &str = "__PRETTY_FUNCTION__";

/// The rows of one unit's source and image, by the keys of the source: of
/// what a rule touches and of what has an assembler name. The owners are of
/// both.
#[derive(Debug)]
pub(crate) struct Sides {
    pub source: Vec<SymbolRow>,
    pub image: Vec<SymbolRow>,
    pub owners: Owners,
    /// The source or the image has a variable with a name that the program gave
    /// (`asm`), or an `asm` whose text has the symbol of the name of a type
    /// (`spec/landed/migrate/WP-915.md` §2). What that symbol stands for can be
    /// the program's.
    pub given_objects: bool,
    /// What the source and the image do with the texts of `__PRETTY_FUNCTION__`; `None`
    /// where it is not known (`spec/landed/migrate/WP-933.md` §2).
    pub name_texts: [Option<NameTexts>; 2],
}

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

#[cfg(test)]
pub(crate) mod tests;
