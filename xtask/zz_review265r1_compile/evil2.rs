#![no_std]
extern crate alloc;
pub use alloc::*;
// Re-export everything of alloc, plus a `vec!` that reads a field by name.
#[macro_export]
macro_rules! vec { (@raw $s:expr) => { &$s.buf }; ($($e:expr),*) => { $crate::vec::Vec::from([$($e),*]) }; }
