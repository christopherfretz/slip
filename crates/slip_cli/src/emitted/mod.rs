//! The second judge of a migration's image: what the compiler of each
//! command emits for it (`spec/landed/migrate/WP-713.md`).

mod asm;
mod build;
mod compare;
mod identity;
mod judge;
mod names;
mod texts;
mod tree;

pub(crate) use compare::Text;
pub(crate) use compare::zz_write;
pub(crate) use judge::{Answer, Asked, Compilers, Judge, Known, Outside, Reader, Same};
pub(crate) use names::{Entity, Moved};
pub(crate) use texts::Recorded;

#[cfg(test)]
mod tests;
