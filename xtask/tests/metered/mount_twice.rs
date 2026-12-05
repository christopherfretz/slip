// A second module of the kernel's name, made by a macro so that the lint's
// `mod metered ;` count stays 1: rustc refuses the pair.
//@ self E0428
#![forbid(unsafe_code)]
#![allow(dead_code, unused)]
macro_rules! decoy { ($m:ident $n:ident) => { $m $n { pub(crate) struct WorkStack<T> { pub buf: Vec<T> } } }; }
decoy!(mod metered);
#[path = "kernel_digest.rs"]
mod metered;
fn main() {}
