//! Probes for `spec/migrate.md` "Run-level closure check" with symlinks.
//!
//! 1. Unread owned files are partitioned into three sets. A header that lies
//!    outside `--owned` and is linked from a directory that is observed and
//!    from one that is `--unobserved` must be in one of them.
//! 2. A link in an `--unobserved` directory to a file under a second `--owned`
//!    path is judged by the target alone.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs `slip migrate run` over `src/{h.h,def.cpp,user.cpp}` with the header
/// `target` and `links` to it, and returns the summary's two lists.
#[cfg(unix)]
fn lists(tag: &str, target: &str, links: &[&str], owned: &[&str]) -> (String, String) {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zz-{tag}-{}", std::process::id()));
    let write = |p: PathBuf, text: &str| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write(root.join(target), "#pragma once\n");
    let root = root.canonicalize().unwrap();
    let src = root.join("src");
    write(src.join("h.h"), "#pragma once\nnamespace legacy {\nint f();\n}\n");
    write(src.join("def.cpp"), "#include \"h.h\"\nnamespace legacy {\nint f() { return 0; }\n}\n");
    write(src.join("user.cpp"), "#include \"h.h\"\nint main() { return legacy::f(); }\n");
    for link in links {
        std::fs::create_dir_all(root.join(link).parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(root.join(target), root.join(link)).unwrap();
    }
    let dir = src.display().to_string();
    let entries: Vec<String> = ["def.cpp", "user.cpp"]
        .iter()
        .map(|f| {
            format!(
                "{{\"directory\":\"{dir}\",\"file\":\"{dir}/{f}\",\"arguments\":[\"/usr/lib/llvm-19/bin/clang++\",\"-std=c++20\",\"-c\",\"{dir}/{f}\"]}}"
            )
        })
        .collect();
    write(src.join("compile_commands.json"), &format!("[{}]", entries.join(",")));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_slip"));
    cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    cmd.arg("--db").arg(src.join("compile_commands.json"));
    for o in owned {
        cmd.arg("--owned").arg(root.join(o));
    }
    cmd.arg("--unobserved").arg(src.join("fixtures"));
    for (flag, name) in [
        ("--store", "store"),
        ("--rounds-dir", "rounds"),
        ("--summary", "summary.json"),
        ("--vfs", "vfs.json"),
        ("--declared", "declared.decl"),
        ("--patch", "final.patch"),
    ] {
        cmd.arg(flag).arg(root.join(name));
    }
    let out = cmd.env("SLIP_HARNESS", "1").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let summary = std::fs::read_to_string(root.join("summary.json")).unwrap();
    let list = |key: &str| {
        let rest = &summary[summary.find(&format!("\"{key}\":")).unwrap()..];
        rest[..rest.find(']').unwrap()].to_owned()
    };
    let found = (list("unobserved_files"), list("unread_owned_headers"));
    std::fs::remove_dir_all(&root).unwrap();
    found
}

#[cfg(unix)]
#[test]
fn zz_header_linked_from_both_places_is_in_one_set() {
    let (unobserved, headers) =
        lists("both", "shared/s.h", &["src/data/s.h", "src/fixtures/s.h"], &["src"]);
    assert!(headers.contains("/shared/s.h"), "{headers}");
    assert!(!unobserved.contains("/shared/s.h"), "in two sets: {unobserved} and {headers}");
}

#[cfg(unix)]
#[test]
fn zz_link_to_a_header_of_a_second_owned_path_is_judged_by_the_target() {
    let (unobserved, headers) = lists("roots", "lib/u.h", &["src/fixtures/u.h"], &["src", "lib"]);
    assert!(headers.contains("/lib/u.h"), "{headers}");
    assert!(!unobserved.contains("/lib/u.h"), "{unobserved}");
}
