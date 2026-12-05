// reached only through #[path] from a tests file
pub fn f() -> std::path::PathBuf { std::env::temp_dir().join("x05-fixed") } // x05 EXPECT=F
