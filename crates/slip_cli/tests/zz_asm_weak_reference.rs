//! Review probe. A composed name in a weak reference: the image links without a message and
//! `al` reads null. The source returns 4. A test passes when the run refuses, or publishes an
//! image that links and returns 4.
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
    let source = format!("{body}\nextern \"C\" int al() __attribute__((weak));\nint main() {{ return al ? al() : 9; }}\n");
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
fn zz_a_weak_composed_reference_at_global_scope() {
    published_image_is_right(
        "zz-asm-weak-global",
        "namespace legacy { int f() { return 4; } }\n\
         asm(\".irp p,legacy\\n.weakref al, _ZN6\\\\p\\\\()1fEv\\n.endr\");",
    );
}

#[test]
fn zz_a_weak_composed_reference_by_a_macro_of_global_scope() {
    published_image_is_right(
        "zz-asm-weak-macro",
        "asm(\".macro bind ns, len\\n.weakref al, _ZN\\\\len\\\\ns\\\\()1fEv\\n.endm\");\n\
         namespace legacy { int f() { return 4; } asm(\"bind legacy, 6\"); }",
    );
}
