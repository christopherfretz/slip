// WP-281 FR2 re-check 2 probes (not for merge). A failure on the head is a
// finding.

/// Class: a guard narrower than its case (gpt's documented boundary, "the
/// probe ... leaves the verdict to the pinned parent"). The gate's entry probe
/// `cargo run --package xtask -- ci-env` rebuilds the workspace `xtask` with
/// the dev profile and uplifts it to `<target>/debug/xtask`. When the checked
/// parent itself lives at that path (here: built with `--profile test`, whose
/// output directory is also `debug`), the probe replaces it with a build the
/// self-check never saw, and the gate later re-executes that path for
/// `transform --slip` and `transform --clang-lint` (`run_step`'s `xtask`).
#[test]
fn zz281r2_entry_probe_does_not_replace_the_reentry_xtask() {
    let fixture = wp281_profile_fixture("zz281r2-reentry");
    fixture.write(
        "xtask/src/main.rs",
        r#"fn main() {
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    if std::env::args().nth(1).as_deref() == Some("witness") {
        let overflow = std::panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err();
        println!("debug_assertions={} overflow_checks={overflow}", cfg!(debug_assertions));
        return;
    }
    let mut stdout = std::io::stdout().lock();
    for (key, value) in std::env::vars_os() {
        stdout.write_all(key.as_bytes()).unwrap();
        stdout.write_all(b"=").unwrap();
        stdout.write_all(value.as_bytes()).unwrap();
        stdout.write_all(b"\0").unwrap();
    }
}
"#,
    );
    fixture.write(
        "Cargo.toml",
        &format!(
            "{WP281_MANIFEST}\n[profile.dev.package.xtask]\ndebug-assertions = false\n\
             overflow-checks = false\n[profile.test.package.xtask]\ndebug-assertions = true\n\
             overflow-checks = true\n"
        ),
    );
    fixture.write(".cargo/config.toml", "");
    fixture.write("cargo-home/config.toml", "");
    let built = Command::new(ci::cargo())
        .args(["build", "--profile", "test", "-p", "xtask"])
        .env_clear()
        .envs(wp281_fixture_vars(&fixture))
        .current_dir(fixture.root())
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let parent = fixture.path("target/debug/xtask");
    let witness = || {
        let out = Command::new(&parent).arg("witness").output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    assert_eq!(witness().trim(), "debug_assertions=true overflow_checks=true");
    let (_, out) = wp281_run_gate(&fixture, "fmt", &parent);
    assert_eq!(
        witness().trim(),
        "debug_assertions=true overflow_checks=true",
        "the gate's re-entry executable changed under the entry probe:\n{out}"
    );
}
