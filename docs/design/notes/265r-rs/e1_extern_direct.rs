extern crate evil as std;
mod k { pub fn f() -> u64 { let c = std::cell::Cell::new(0u64); c.set(5); c.get() } }
fn main() { println!("direct: {}", k::f()); }
