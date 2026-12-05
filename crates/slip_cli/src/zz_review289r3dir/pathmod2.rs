// reached only through #[path] in an inline module of a tests file
pub fn f() -> u32 { std::process::id() } // x06 EXPECT=F
