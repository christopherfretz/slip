// Re-check 2 of WP-289 FR2: new source-rule variants. CAUGHT = expected flagged control;
// CLEAN = expected clean control; others are gap probes.
use std::path::PathBuf;

mod w01 {
    // self:: re-export of a source module, then an alias
    use std::process;
    use self::process as p;
    pub fn f() -> u32 { p::id() }
}
mod w02 {
    // crate-local pub use of std::process, aliased elsewhere
    pub mod inner { pub use std::process; }
    use inner::process as p;
    pub fn f() -> u32 { p::id() }
}
mod w03 {
    pub mod child {
        use super::super::w02::inner::process as p;
        pub fn f() -> u32 { p::id() }
    }
}
mod w04 {
    use crate::w02::inner::process as p;
    pub fn f() -> u32 { p::id() }
}
mod w05 {
    // pub use chain of std::env, then a glob
    pub mod a { pub use std::env; }
    use a::env::*;
    pub fn f() -> std::path::PathBuf { temp_dir() }
}
mod w06 {
    // pub use chain: re-export of the leaf function itself. CAUGHT at the import
    pub mod a { pub use std::process::id as pid; }
    pub fn f() -> u32 { a::pid() }
}
mod w07 {
    // prior alias of std
    use std as s;
    use s::process as p;
    pub fn f() -> u32 { p::id() }
}
mod w08 {
    // prior alias of std, glob
    use std as s;
    use s::env::*;
    pub fn f() -> std::path::PathBuf { temp_dir() }
}
mod w09 {
    // extern crate alias, full path at the use: CAUGHT by the path tail
    extern crate std as s;
    pub fn f() -> u32 { s::process::id() }
}
// macro whose body expands to std::process::id() via a fragment
macro_rules! w10_call { ($leaf:ident) => { std::process::$leaf() } }
fn w10_macro_ident() -> u32 { w10_call!(id) }
// macro whose body literally names it: CAUGHT at the definition
macro_rules! w11_pid { () => { std::process::id() } }
fn w11_macro_literal() -> u32 { w11_pid!() }
// macro taking a path: CAUGHT at the invocation
macro_rules! w12_call { ($p:path) => { $p() } }
fn w12_macro_path() -> u32 { w12_call!(std::process::id) }
// macro taking module and leaf separately
macro_rules! w13_call { ($m:ident, $l:ident) => { std::$m::$l() } }
fn w13_macro_parts() -> u32 { w13_call!(process, id) }
// impl method wrapping work_root: CAUGHT at the call
struct W14;
impl W14 { fn root() -> PathBuf { super_common_work_root() } }
fn super_common_work_root() -> PathBuf { common::work_root() }
// const fn pointer wrapping work_root (type-alias style): CAUGHT (non-call reference)
type W15Root = fn() -> PathBuf;
const W15: W15Root = common::work_root;
fn w15() -> PathBuf { W15().join("w15-fixed") }
// closure capturing: CAUGHT at the call
fn w16_closure() -> PathBuf {
    let root = common::work_root();
    let at = move |n: &str| root.join(n);
    at("w16-fixed")
}
// closure that is the provider itself, passed through
fn w17_closure_provider() -> PathBuf {
    let p = || common::work_root();
    p().join("w17-fixed")
}
// concat! building the key
fn w18_concat_key() -> Option<std::ffi::OsString> {
    std::env::var_os(concat!("SLIP_", "TEST_ROOT"))
}
// glob of the work_root module, then bare VAR
mod w19 {
    use super::common::work_root::*;
    pub fn f() -> Option<std::ffi::OsString> { std::env::var_os(VAR) }
}
// module alias of the work_root module through self
mod w20 {
    use super::common::work_root::{self as w};
    pub fn f() -> Option<std::ffi::OsString> { std::env::var_os(w::VAR) }
}
// folding_volume / folding_checked return the shared folding root
fn w21_folding_volume() -> Option<PathBuf> {
    Some(common::folding_volume("w21")?.join("w21-fixed"))
}
fn w22_folding_checked() -> PathBuf {
    common::folding_checked("w22").0.join("w22-fixed")
}
// a local type named Scratch defeats the direct-argument exemption
mod w23 {
    use std::path::PathBuf;
    struct Scratch;
    impl Scratch {
        fn from_root(root: impl FnOnce() -> PathBuf, label: &str) -> PathBuf { root().join(label) }
    }
    pub fn f() -> PathBuf { Scratch::from_root(super::common::work_root, "w23-fixed") }
}
// a method named env that reads the key
struct W24;
impl W24 {
    fn env(&self, k: &str, _v: &str) -> Option<std::ffi::OsString> { std::env::var_os(k) }
}
fn w24() -> Option<std::ffi::OsString> { W24.env("SLIP_TEST_ROOT", "") }
// marker in a block comment on its own line must not suppress
fn w25_block_marker() -> PathBuf {
    /*
// test-scratch: one case owner: forged inside a block comment
*/
    common::work_root().join("w25-fixed")
}
// marker inside a doc comment line
fn w26_doc_marker() -> PathBuf {
    /// test-scratch: one case owner: doc comment
    let p = common::work_root().join("w26-fixed");
    p
}
// a tool allocates marker on a fixed-name path the test writes
fn w27_tool_marker_fixed() -> PathBuf {
    // test-scratch: tool allocates: clang: writes unique files there
    let dir = std::env::temp_dir();
    std::fs::write(dir.join("w27-fixed"), b"x").unwrap();
    dir
}
// not a path on a temp_dir: must stay flagged. CAUGHT
fn w28_not_a_path_on_temp() -> PathBuf {
    // test-scratch: not a path: forged
    std::env::temp_dir().join("w28")
}
// not a path on a PID used in a path
fn w29_not_a_path_pid_in_path() -> PathBuf {
    // test-scratch: not a path: forged
    let pid = std::process::id();
    PathBuf::from(format!("/build/w29-{pid}"))
}
// direct Scratch provider: CLEAN
fn w30_direct_scratch() -> std::io::Result<case_scratch::Scratch> {
    case_scratch::Scratch::from_root(common::work_root, "w30")
}
// key exempt, value call: CAUGHT at the value
fn w31_env_value() {
    let _ = std::process::Command::new("true").env("SLIP_TEST_ROOT", common::work_root());
}
// raw string key and byte key
fn w32_raw_key() -> Option<std::ffi::OsString> { std::env::var_os(r#"SLIP_TEST_ROOT"#) }
// use of a renamed provider inside a function body
fn w33_inner_use() -> PathBuf {
    use common::folding_root as fr;
    fr().join("w33-fixed")
}
// a provider reached through a qualified-self path
fn w34_turbofish() -> PathBuf {
    <fn() -> PathBuf>::clone(&(common::work_root as fn() -> PathBuf))().join("w34")
}
