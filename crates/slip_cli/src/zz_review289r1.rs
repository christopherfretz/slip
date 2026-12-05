// Re-check 1 of WP-289 FR1: test-code-form variants in src/.
#[cfg_attr(not(test), cfg(any()))]
fn s01_cfg_attr_only_in_test() -> std::path::PathBuf {
    std::env::temp_dir().join("s01-fixed")
}
#[cfg(test)]
mod s02 {
    include!("zz_review289r1_inc.rs");
}
#[cfg(test)] // CAUGHT: impl-nested cfg(test) fn
impl Foo {
    fn s03() -> std::path::PathBuf { std::env::temp_dir().join("s03-fixed") }
}
struct Foo;
impl Foo {
    #[cfg(test)]
    fn s04_nested() -> std::path::PathBuf { std::env::temp_dir().join("s04-fixed") } // CAUGHT
}
/// ```
/// let p = std::env::temp_dir().join(format!("s05-{}", std::process::id()));
/// ```
pub fn s05_doctest() {}
#[cfg(test)]
mod s06 {
    #[cfg(not(test))]
    fn prod() {}
    fn after_not() -> std::path::PathBuf { std::env::temp_dir() } // CAUGHT
}
