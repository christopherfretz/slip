//! Review probe. A file-scope `asm` in the moved namespace composes a moved symbol with
//! an assembler macro, so no `6legacy` is in its text. The source links and returns 4.
//! The test passes when the run refuses, or publishes an image that links and returns 4.
use std::fs;
use std::path::Path;
use std::process::Command;

fn links_and_returns(dir: &Path) -> Option<i32> {
    let program = dir.join("program");
    let built = Command::new("/usr/bin/clang++-19")
        .args(["-std=c++20", "a.cpp", "-o"])
        .arg(&program)
        .current_dir(dir)
        .output()
        .unwrap();
    built.status.success().then(|| Command::new(&program).status().unwrap().code().unwrap())
}

fn published_image_is_right(tag: &str, body: &str) {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(tag);
    let _ = fs::remove_dir_all(&root);
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let source = format!("{body}\nextern \"C\" int al();\nint main() {{ return al(); }}\n");
    fs::write(src.join("a.cpp"), source).unwrap();
    assert_eq!(links_and_returns(&src), Some(4), "{tag}: the source");
    let dir = src.display();
    let database = format!(
        "[{{\"directory\":\"{dir}\",\"file\":\"{dir}/a.cpp\",\"arguments\":[\"/usr/bin/clang++-19\",\
         \"-std=c++20\",\"-c\",\"{dir}/a.cpp\"]}}]\n"
    );
    fs::write(src.join("compile_commands.json"), database).unwrap();
    let mut run = Command::new(env!("CARGO_BIN_EXE_slip"));
    run.env("SLIP_HARNESS", "1")
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"])
        .args(["--judged-control", "--closed-world", "--outcome-digest", "only"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--owned", src.clone()),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared.decl")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        run.arg(flag).arg(path);
    }
    run.output().unwrap();
    if !root.join("final.patch").exists() {
        return;
    }
    let patched = Command::new("patch")
        .args(["-s", "-p0", "-i"])
        .arg(root.join("final.patch"))
        .current_dir(&src)
        .status()
        .unwrap();
    assert!(patched.success(), "{tag}: the patch");
    assert_eq!(links_and_returns(&src), Some(4), "{tag}: the published image");
}

#[test]
fn zz_an_asm_that_composes_a_moved_symbol_with_irp() {
    published_image_is_right(
        "zz-asm-irp",
        "namespace legacy { int f() { return 4; } \
         asm(\".globl al\\n.irp p,legacy\\n.set al, _ZN6\\\\p\\\\()1fEv\\n.endr\"); }",
    );
}

#[test]
fn zz_an_asm_that_composes_a_moved_symbol_with_a_macro() {
    published_image_is_right(
        "zz-asm-macro",
        "namespace legacy { int f() { return 4; }\n\
         asm(\".macro bind ns, len\\n.globl al\\n.set al, _ZN\\\\len\\\\ns\\\\()1fEv\\n.endm\\nbind legacy, 6\"); }",
    );
}

/// Main publishes this one broken too; the new sentence of WP-1037 §1 says it is refused.
#[test]
fn zz_an_asm_of_the_global_namespace_that_composes_a_moved_symbol() {
    published_image_is_right(
        "zz-asm-global",
        "namespace legacy { int f() { return 4; } }\n\
         asm(\".macro bind ns, len\\n.globl al\\n.set al, _ZN\\\\len\\\\ns\\\\()1fEv\\n.endm\\nbind legacy, 6\");",
    );
}
