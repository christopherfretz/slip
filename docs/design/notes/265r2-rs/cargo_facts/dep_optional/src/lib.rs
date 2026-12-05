// With the feature `std` on, `::std` is the impostor.
pub fn who() -> &'static str {
    "src/lib.rs"
}
