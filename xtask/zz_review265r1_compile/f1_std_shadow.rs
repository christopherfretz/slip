// Can `::std::vec!` be redirected? `extern crate core as std;` at the crate root.
extern crate core as std;
fn main() { let v = ::std::vec![1u8]; println!("{}", v.len()); }
