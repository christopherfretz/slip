fn s02_included() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("s02-{}", std::process::id()))
}
