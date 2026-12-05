// Compiles only if `::std` is not the standard library: `WHO` is the
// impostor's.
pub fn who() -> &'static str {
    ::std::cell::WHO
}
