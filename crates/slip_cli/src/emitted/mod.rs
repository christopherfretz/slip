//! The second judge of a migration's image: what the compiler of each
//! command emits for it (`spec/landed/migrate/WP-713.md`).

mod asm;
pub(crate) mod build;
pub(crate) mod compare;
mod identity;
mod judge;
mod order;
mod rest;
mod tree;

use slip_model::migrate::symbols::SymbolRow;

pub(crate) use judge::{Answer, Asked, Compilers, Judge, Reader, Same};
pub(crate) use order::{ByOrder, Rule};
pub(crate) use rest::{Commands, Cover, DO_NOT_ADD_UP, Kind, Outside, Rest};

/// The rows of one unit's source and image, by the keys of the source: of
/// what a rule touches and of what has an assembler name.
#[derive(Debug)]
pub(crate) struct Sides {
    pub source: Vec<SymbolRow>,
    pub image: Vec<SymbolRow>,
}

impl Sides {
    pub fn both(&self) -> (&[SymbolRow], &[SymbolRow]) {
        (&self.source, &self.image)
    }
}

#[cfg(test)]
pub(crate) mod tests;
