//! The second judge of a migration's image: what the compiler of each
//! command emits for it (`spec/landed/migrate/WP-713.md`).

mod asm;
mod build;
mod compare;
mod identity;
mod judge;
mod tree;

pub(crate) use judge::{Answer, Asked, Compilers, Judge, Outside, Reader, Same};

#[cfg(test)]
mod tests;
