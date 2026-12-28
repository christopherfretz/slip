//! Probe: a computed inclusion that skips an owned header by its include guard
//! should end as the written inclusion does (WP-901.md: "An owned header that
//! the directive enters or skips is judged as after a written inclusion").

use std::fs;
use std::process::Command;

const CC: &str = "/usr/lib/llvm-19/bin/clang++";

/// The length of the published patch for a library that includes `user.h` as
/// `include` says, after the reader has read the owned header itself.
fn published(tag: &str, include: &str) -> usize {
    let root = std::env::temp_dir().join(format!("zz-wp901-{tag}-{}", std::process::id()));
    let src = root.join("src");
    for dir in ["dep", "own"] {
        fs::create_dir_all(src.join(dir)).unwrap();
    }
    let write = |rel: &str, text: &str| fs::write(src.join(rel), text).unwrap();
    write(
        "m.cpp",
        "#include \"own/user.h\"\n#include \"lib.h\"\n\
         namespace legacy { struct W { int x; }; int use(W w) { vend::Box<W> b{w}; return b.t.x; } }\n\
         int main() { return legacy::use(legacy::W{1}); }\n",
    );
    write(
        "own/user.h",
        "#ifndef OWN_USER_H\n#define OWN_USER_H\nnamespace legacy { struct U {}; }\n#endif\n",
    );
    write(
        "dep/lib.h",
        &format!(
            "#pragma once\n{include}namespace vend {{ template <class T> struct Box {{ T t; }}; }}\n"
        ),
    );
    let s = src.to_str().unwrap();
    let db = format!(
        "[{{\"directory\":\"{s}\",\"file\":\"{s}/m.cpp\",\"arguments\":[\"{CC}\",\"-std=c++17\",\
         \"-I{s}\",\"-I{s}/dep\",\"-I{s}/own\",\"-c\",\"{s}/m.cpp\"]}}]"
    );
    write("compile_commands.json", &db);
    fs::write(root.join("policy"), "").unwrap();
    let at = |rel: &str| root.join(rel);
    let out = Command::new(env!("CARGO_BIN_EXE_slip"))
        .env("SLIP_HARNESS", "1")
        .args(["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"])
        .args(["--closed-world", "--judged-control"])
        .arg("--policy")
        .arg(at("policy"))
        .arg("--db")
        .arg(at("src/compile_commands.json"))
        .arg("--owned")
        .arg(at("src"))
        .arg("--readonly")
        .arg(at("src/dep"))
        .arg("--store")
        .arg(at("store"))
        .arg("--summary")
        .arg(at("summary.json"))
        .arg("--relative-to")
        .arg(at("src"))
        .arg("--patch")
        .arg(at("final.patch"))
        .arg("--vfs")
        .arg(at("vfs.json"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let len = fs::read(at("final.patch")).map(|p| p.len()).unwrap_or(0);
    let _ = fs::remove_dir_all(&root);
    len
}

#[test]
fn zz_guard_skipped_owned_header_is_the_written_one() {
    let written = published("written", "#include <user.h>\n");
    assert!(written > 0, "the written inclusion publishes");
    let computed = published("computed", "#define H <user.h>\n#include H\n");
    assert_eq!(computed, written, "the computed inclusion ends as the written one");
}
