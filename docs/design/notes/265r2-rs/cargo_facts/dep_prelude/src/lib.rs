// The extern prelude is searched before the std prelude: `Vec::new` is
// the dependency's function.
pub fn who() -> &'static str {
    Vec::new()
}
