// N-a through a macro: rustc refuses a macro-expanded `extern crate` that
// renames a crate passed with `--extern`. The keyword pair reaches the macro
// through a second macro, so the model itself holds no adjacent pair (the
// lint's third clause refuses one anywhere under `xtask/`).
//@ self E----
#![allow(dead_code, unused)]
macro_rules! m { ($a:ident $b:ident) => { $a $b evil as std; }; }
macro_rules! n { ($a:ident) => { m!($a crate); }; }
n!(extern);
fn main() {}
