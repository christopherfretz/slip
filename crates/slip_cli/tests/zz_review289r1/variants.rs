// Re-check 1 of WP-289 FR1: source-rule variants. CAUGHT = control the lint must flag.
use std::path::PathBuf;

mod v01 {
    use std::process as p;
    pub fn f() -> u32 { p::id() }
}
mod v02 {
    use std::process::*;
    pub fn f() -> u32 { id() }
}
mod v03 {
    use std::env as e;
    pub fn f() -> std::path::PathBuf { e::temp_dir() }
}
mod v04 {
    use std::env::*;
    pub fn f() -> std::path::PathBuf { temp_dir() }
}
mod v05 {
    use super::common::work_root as wr;
    pub fn f() -> std::path::PathBuf { wr().join("v05-fixed") }
}
fn v06_fn_value() -> PathBuf {
    let f = common::work_root;
    f().join("v06-fixed")
}
fn v07_paren_call() -> PathBuf {
    (common::folding_root)().join("v07-fixed")
}
macro_rules! v08_env { ($n:literal) => { env!($n) } }
fn v08_macro_param() -> PathBuf {
    PathBuf::from(v08_env!("CARGO_TARGET_TMPDIR")).join("v08-fixed")
}
macro_rules! v09_tmp { () => { env!("CARGO_TARGET_TMPDIR") } } // CAUGHT at the definition
fn v09_macro_body() -> PathBuf {
    PathBuf::from(v09_tmp!()).join("v09-fixed")
}
fn v10_env_concat() -> PathBuf {
    PathBuf::from(env!(concat!("CARGO_TARGET", "_TMPDIR"))).join("v10-fixed")
}
const V11_KEY: &str = "SLIP_TEST_ROOT";
fn v11_const_key() -> Option<std::ffi::OsString> {
    std::env::var_os(V11_KEY)
}
fn v12_vars_scan() -> Option<String> {
    std::env::vars().find(|(k, _)| k == "SLIP_TEST_ROOT").map(|(_, v)| v)
}
fn v13_qualified_var_const() -> Option<std::ffi::OsString> {
    std::env::var_os(common::work_root::VAR)
}
fn v14_var_os_literal() -> Option<std::ffi::OsString> {
    std::env::var_os("SLIP_TEST_ROOT") // CAUGHT
}
fn v15_option_env() -> Option<&'static str> {
    option_env!("CARGO_TARGET_TMPDIR") // CAUGHT
}
fn v16_fn_pointer_pid() -> u32 {
    let f: fn() -> u32 = std::process::id; // CAUGHT
    f()
}
fn v17_escaped_name() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_\x54MPDIR")).join("v17-fixed")
}
fn v18_escaped_var() -> Option<String> {
    std::env::var("SLIP_TEST_\u{52}OOT").ok()
}
fn v19_borrowed_var() -> Option<std::ffi::OsString> {
    std::env::var_os(&"SLIP_TEST_ROOT")
}
fn v20_osstr_var() -> Option<std::ffi::OsString> {
    std::env::var_os(std::ffi::OsStr::new("SLIP_TEST_ROOT"))
}
static V21: &str = env!("CARGO_TARGET_TMPDIR"); // CAUGHT
fn v22_include_non_rs() -> PathBuf {
    include!("v22.in")
}
fn v23_marker_in_string() -> PathBuf {
    let _s = "
// test-scratch: one case owner: forged inside a string literal
"; common::work_root().join("v23-fixed")
}
fn v24_provider(base: impl FnOnce() -> PathBuf, name: &str) -> PathBuf {
    base().join(name)
}
fn v24_caller() -> PathBuf {
    v24_provider(common::work_root, "v24-fixed")
}
fn v25_same_line_marker() -> PathBuf {
    common::work_root().join("v25") // test-scratch: one case owner: same-line marker. CAUGHT
}
fn v26_trailing_marker_above() -> PathBuf {
    let _a = 1; // test-scratch: one case owner: trailing marker on the line above. CAUGHT
    common::work_root().join("v26")
}
