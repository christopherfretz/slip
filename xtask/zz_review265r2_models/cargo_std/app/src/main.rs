fn main() { let c = ::std::cell::Cell::new(1u8); let _ = c.0; println!("evil std via Cargo.toml rename"); }
