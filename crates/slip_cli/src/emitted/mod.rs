//! The second judge of a migration's image: what the compiler of each
//! command emits for it (`spec/landed/migrate/WP-713.md`).

mod asm;
mod build;
mod compare;
mod judge;
mod names;
mod slots;
mod tree;

pub(crate) use compare::Changed;
pub(crate) use judge::{Again, Answer, Compilers, Judge, Reader, Same};
pub(crate) use names::{Entity, Moved};

#[cfg(test)]
mod tests;
