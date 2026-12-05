// N-a through a macro (so that the tokens `extern crate` are not adjacent
// in the source): rustc refuses it. Written directly it compiles
// (e1_extern_direct.rs), which is what the lint's third clause refuses.
//@ self E----
#![allow(dead_code, unused)]
macro_rules! m { ($a:ident $b:ident) => { $a $b evil as std; }; }
m!(extern crate);
fn main() {}
