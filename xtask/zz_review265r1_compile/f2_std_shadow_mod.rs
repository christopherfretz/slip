// A local `mod std` does not capture `::std` (2018+ paths).
mod std { #[allow(unused_macros)] macro_rules! vec { ($e:expr) => { 0usize } } }
fn main() { let v = ::std::vec![1u8]; println!("{}", v.len()); }
