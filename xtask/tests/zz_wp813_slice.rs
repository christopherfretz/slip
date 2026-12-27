//! Review probes for `.github/scripts/corpus-slice.sh`: a stand-in for
//! `cargo`, no LLVM.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const SHA: &str = "6e53bf2ad8f234c60294a05a013874a211fe3c03653f48df43ac4ec085ab9a24";
const PATCH: &str = "--- a\n+++ b\n";
const ABSENT: &str = "/* #undef HAVE_VALGRIND_VALGRIND_H */";

fn root(tag: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zz-wp813-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["bin", "kept", "kept2", "tmp", ".github/scripts", "bench/baselines"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    for d in ["kept", "kept2"] {
        std::fs::write(dir.join(d).join("final.patch"), PATCH).unwrap();
        std::fs::write(dir.join(d).join("summary.json"), "{\"assumptions\":{\"enabled\":true}}")
            .unwrap();
    }
    dir
}

fn table(arch: &str, header: &str, result: &str) -> String {
    format!(
        "[{arch}.valgrind-{header}]\nresult = \"{result}\"\npatch_bytes = {}\npatch_sha256 = \"{SHA}\"\n",
        PATCH.len()
    )
}

/// Runs the script in `dir`; the stand-in prints `run` for `corpus target run`.
fn slice(dir: &Path, reference: &str, config: &str, run: &str, temp: &str) -> (i32, String) {
    std::fs::write(dir.join("bench/baselines/lib-support-slice.toml"), reference).unwrap();
    std::fs::write(dir.join("config.h"), format!("{config}\n")).unwrap();
    std::fs::write(dir.join("run.txt"), run).unwrap();
    let at = dir.display();
    let cargo = dir.join("bin/cargo");
    std::fs::write(
        &cargo,
        format!(
            r#"#!/bin/sh
case "$*" in
  "xtask corpus list") ;;
  "xtask corpus configure llvm")
    for w in $MAKEFLAGS; do
      case $w in --jobserver-auth=fifo:*) test -p "${{w#*fifo:}}" && echo ok >'{at}/fifo' ;; esac
    done
    d="$SLIP_CORPUS_DIR/llvm/build/include/llvm/Config"; mkdir -p "$d"; cp '{at}/config.h' "$d/config.h" ;;
  "xtask corpus status llvm") echo 'generated done (53 targets)' ;;
  *) cat '{at}/run.txt' ;;
esac
"#
        ),
    )
    .unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/scripts/corpus-slice.sh");
    let temp = dir.join(temp);
    std::fs::create_dir_all(&temp).unwrap();
    let out = Command::new("bash")
        .arg(script)
        .arg("corpus")
        .current_dir(dir)
        .env_clear()
        .env("PATH", format!("{at}/bin:{}", std::env::var("PATH").unwrap()))
        .env("RUNNER_TEMP", temp)
        .env("CARGO_BUILD_JOBS", "2")
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&text).into_owned())
}

fn good(dir: &Path, fields: &str) -> String {
    format!("kept {}/kept\ntarget=lib-support-slice {fields}\n", dir.display())
}

const FIELDS: &str = "units=3 wrong=0 met=true";

#[test]
fn zz_wp813_a_present_header_reads_the_present_table() {
    let dir = root("present");
    let arch = std::env::consts::ARCH;
    let (code, text) = slice(
        &dir,
        &table(arch, "present", FIELDS),
        "#define HAVE_VALGRIND_VALGRIND_H 1",
        &good(&dir, FIELDS),
        "tmp",
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("valgrind header: present\n"), "{text}");
}

#[test]
fn zz_wp813_another_architectures_table_is_not_used() {
    let dir = root("arch");
    let (code, text) =
        slice(&dir, &table("riscv64", "absent", FIELDS), ABSENT, &good(&dir, FIELDS), "tmp");
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("no reference for "), "{text}");
}

#[test]
fn zz_wp813_a_result_field_is_compared_whole() {
    let dir = root("whole");
    let arch = std::env::consts::ARCH;
    let (code, text) = slice(
        &dir,
        &table(arch, "absent", FIELDS),
        ABSENT,
        &good(&dir, "units=30 wrong=0 met=true"),
        "tmp",
    );
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("expected units=3, found units=30"), "{text}");
}

#[test]
fn zz_wp813_a_second_run_reads_only_its_own_log() {
    let dir = root("stale");
    let reference = table(std::env::consts::ARCH, "absent", FIELDS);
    let (code, text) = slice(&dir, &reference, ABSENT, &good(&dir, FIELDS), "tmp");
    assert_eq!(code, 0, "{text}");
    let (code, text) = slice(&dir, &reference, ABSENT, "", "tmp");
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("the run printed no result line"), "{text}");
    assert!(text.contains("0 kept directories hold a final.patch"), "{text}");
}

#[test]
fn zz_wp813_two_kept_patches_fail() {
    let dir = root("two");
    let reference = table(std::env::consts::ARCH, "absent", FIELDS);
    let run = format!("kept {}/kept2\n{}", dir.display(), good(&dir, FIELDS));
    let (code, text) = slice(&dir, &reference, ABSENT, &run, "tmp");
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("2 kept directories hold a final.patch"), "{text}");
}

#[test]
fn zz_wp813_a_missing_wrong_or_met_field_fails() {
    let dir = root("missing-field");
    let reference = table(std::env::consts::ARCH, "absent", "units=3");
    for fields in ["units=3 met=true", "units=3 wrong=0", "units=3 wrong=01 met=true"] {
        let (code, text) = slice(&dir, &reference, ABSENT, &good(&dir, fields), "tmp");
        assert_eq!(code, 1, "{fields}: {text}");
    }
}

#[test]
fn zz_wp813_a_temp_directory_with_a_space_keeps_the_jobs() {
    let dir = root("space");
    let reference = table(std::env::consts::ARCH, "absent", FIELDS);
    let (code, text) = slice(&dir, &reference, ABSENT, &good(&dir, FIELDS), "runner temp");
    assert_eq!(code, 0, "{text}");
    assert!(dir.join("fifo").is_file(), "the jobserver word names no fifo:\n{text}");
}
