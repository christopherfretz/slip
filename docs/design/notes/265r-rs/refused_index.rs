// Indexing a work stack: rustc reports E0608 only when nothing else in the
// crate failed type checking, so it has its own file.
#![forbid(unsafe_code)]
#![allow(dead_code, unused)]
#[path = "kernel_digest.rs"]
mod metered;
mod walk {
    use crate::metered::WorkStack;
    fn index(a: &WorkStack<u32>) -> u32 {
        a[0] //~ E0608
    }
}
fn main() {}
