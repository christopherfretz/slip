// reached only through #[path] in an inline module of an integration-test crate root
pub fn f() -> std::path::PathBuf { std::env::temp_dir().join("x21-fixed") } // x21 EXPECT=F
