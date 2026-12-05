// Out-of-line test module (declared `#[cfg(test)] mod tests;` elsewhere):
// its helpers are test code.
use std::path::PathBuf;
fn helper() -> PathBuf {
    std::env::temp_dir().join(format!("e25-{}", std::process::id()))
}
fn helper2() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("e26-fixed")
}
