//! The second judge of a migration's image: what the compiler of each
//! command emits for it (`spec/landed/migrate/WP-713.md`).

mod asm;
mod build;
mod compare;
mod judge;
mod names;
#[cfg(test)]
mod probe;
mod texts;
mod tree;

pub(crate) use compare::Changed;
pub(crate) use judge::{Answer, Compilers, Judge, Reader, Same};
pub(crate) use judge::PROBE_ROUND;
pub(crate) use names::{Entity, Moved};
pub(crate) use texts::{Open, Recorded};

#[cfg(test)]
mod tests;
