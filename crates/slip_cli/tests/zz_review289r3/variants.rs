// Re-check 3 of WP-289 FR3: tail-rule hunt. Each probe line says EXPECT=F (flagged) or
// EXPECT=C (clean; within the stated limit, or not a source).
use std::path::PathBuf;

mod x01 {
    use std::{process::{self as p}}; // x01 EXPECT=F nested group, self rename
    pub fn f() -> u32 { p::id() }
}
mod x02 {
    pub mod a { pub mod b { pub use std::process; } } // x02a EXPECT=F pub use
    use a::{b::{process as p}}; // x02b EXPECT=F a::{b::{process as p}}
    pub fn f() -> u32 { p::id() }
}
mod x03 {
    pub mod a { pub use std::env; } // x03a EXPECT=F
    pub mod b { pub use super::a::env; } // x03b EXPECT=F chained pub use
    pub mod c { pub use super::b::{env as e}; } // x03c EXPECT=F chained + rename
    use c::e as ee; // x03d EXPECT=C tail erased by an alias already flagged at x03c
    pub fn f() -> std::path::PathBuf { ee::temp_dir() } // x03e EXPECT=C (limit)
}
mod sub; // x04: sub/mod.rs holds `pub use std::process;` (cross-file)
mod x04 {
    use crate::sub::process as p; // x04b EXPECT=F crate:: re-export across files
    pub fn f() -> u32 { p::id() }
}
#[path = "../../src/zz_review289r3dir/pathmod.rs"]
mod x05; // x05: #[path] into src/, file holds plain temp_dir: EXPECT=F there
mod x06outer {
    #[path = "../../../../src/zz_review289r3dir/pathmod2.rs"]
    mod x06; // x06: #[path] in an inline module into src/: EXPECT=F there
}
mod x07 {
    extern crate std as s; // x07a extern crate alias
    use s::process as p; // x07b EXPECT=F
    use s::env::*; // x07c EXPECT=F
    pub fn f() -> u32 { p::id() }
}
mod x08 {
    extern crate self as me;
    use me::sub::process as p; // x08 EXPECT=F extern crate self alias
    pub fn f() -> u32 { p::id() }
}
// x09: macro whose body is a use-alias of std::process (literal): EXPECT=F at the def
macro_rules! x09_imp { () => { use std::process as x09p; } }
// x10: macro whose body is a use with a $crate prefix: EXPECT=F at the def
macro_rules! x10_imp { () => { use $crate::sub::process as x10p; } }
// x11: macro expanding to std::process::id() literal: EXPECT=F at the def
macro_rules! x11_pid { () => { std::process::id() } }
fn x11() -> u32 { x11_pid!() }
mod x12 {
    pub(crate) use std::process::{self}; // x12 EXPECT=F pub(crate) + self leaf
    pub(in crate::x12) use std::env::{self as e}; // x12b EXPECT=F pub(in path) + rename
}
mod x13 {
    use std::process as process; // x13 EXPECT=F unchanged alias
}
// x14: parent_id is a process ID (the test binary's parent), spelled through std
fn x14() -> u32 { std::os::unix::process::parent_id() } // x14 EXPECT=? not in the class's spelling
// x15: TMPDIR read directly, another spelling of temp_dir
fn x15() -> Option<std::ffi::OsString> { std::env::var_os("TMPDIR") } // x15 EXPECT=? (N-1 r2)
// x16: the work_root module's `_or` adapters return the same shared roots
fn x16a() -> PathBuf { common::work_root::folding_root_or("x16") } // x16a EXPECT=?
fn x16b() -> Option<PathBuf> { common::work_root::folding_volume_or("x16", "t") } // x16b EXPECT=?
fn x16c() -> (PathBuf, bool) { common::work_root::folding_checked_or("x16", "t") } // x16c EXPECT=?
fn x16d() -> PathBuf { common::work_root::work_root_or("x16") } // x16d EXPECT=F
fn x16e() -> PathBuf { common::work_root::folding_root_or(env!("CARGO_TARGET_TMPDIR")) } // x16e EXPECT=F (via env!)
mod x16f {
    use super::common::work_root::{folding_root_or as fr}; // x16f EXPECT=? rename of an _or adapter
    pub fn f() -> std::path::PathBuf { fr("x").join("x16f-fixed") }
}
// x17: a non-test product alias (src, outside cfg(test)) re-exported to tests
fn x17() -> u32 { slip_cli::zz_review289r3dir::sysproc::id() } // x17 EXPECT=C (alias outside test code)
// x18: rename of std::process in a group with a trailing comma and a raw identifier
mod x18 {
    use std::{r#process as p,}; // x18 EXPECT=F
}
// x19: pub use of the folding wrappers by tail
mod x19 {
    pub use super::common::{folding_volume as fv}; // x19 EXPECT=F
    pub use super::common::folding_checked; // x19b EXPECT=F reexport
}
// x20: use inside a fn body
fn x20() -> u32 {
    use std::process as pp; // x20 EXPECT=F
    pp::id()
}
