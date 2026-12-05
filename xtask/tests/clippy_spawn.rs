//! WP-283 T8. Clippy resolves the process constructor under each spelling.

mod common;

use common::Fixture;
use slip_model::json::{self, Value};
use std::path::Path;
use std::process::Command;

const SOURCE: &str = include_str!("fixtures/wp283-clippy-spawn.rs");

#[test]
fn wp283_clippy_refuses_every_spelling() {
    let f = Fixture::empty("clippy-spawn");
    f.write(
        "Cargo.toml",
        "[workspace]\n[package]\nname = \"wp283-clippy-spawn\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    f.write("src/lib.rs", "");
    f.write("tests/spawn.rs", SOURCE);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../clippy.toml"),
        f.path("clippy.toml"),
    )
    .unwrap();

    let out = Command::new(env!("CARGO"))
        .current_dir(f.root())
        .env_clear()
        .envs(common::gate_fixture_env())
        .env("CARGO_TARGET_DIR", f.path("target"))
        .args([
            "clippy",
            "--offline",
            "--all-targets",
            "--message-format=json",
            "--",
            "-D",
            "warnings",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "Clippy accepted the marked spawns\n{stdout}\n{stderr}");

    let mut lines = Vec::new();
    for line in stdout.lines() {
        let event = json::parse(line.as_bytes()).unwrap();
        if event.get("reason").and_then(Value::as_str) != Some("compiler-message") {
            continue;
        }
        let diagnostic = event.get("message").unwrap();
        assert_eq!(diagnostic.get("level").and_then(Value::as_str), Some("error"), "{line}");
        assert_eq!(
            diagnostic.get("code").and_then(|code| code.get("code")).and_then(Value::as_str),
            Some("clippy::disallowed_methods"),
            "{line}"
        );
        let spans = diagnostic.get("spans").and_then(Value::as_array).unwrap();
        let mut primary = spans.iter().filter(|s| s.get("is_primary") == Some(&Value::Bool(true)));
        let span = primary.next().unwrap();
        assert!(primary.next().is_none(), "{line}");
        assert_eq!(span.get("file_name").and_then(Value::as_str), Some("tests/spawn.rs"));
        lines.push(span.get("line_start").and_then(Value::as_u64).unwrap());
    }

    let expected: Vec<_> = SOURCE
        .lines()
        .enumerate()
        .filter(|(_, line)| line.ends_with("// disallowed"))
        .map(|(i, _)| (i + 1) as u64)
        .collect();
    lines.sort_unstable();
    assert_eq!(lines, expected, "{stdout}\n{stderr}");
}
