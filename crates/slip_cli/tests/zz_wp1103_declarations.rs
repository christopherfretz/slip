//! Two declarations written in a macro's body that no test of WP-1103 holds:
//! a befriended constructor or destructor, and a using-declaration in a block.
//! Each must refuse the rename and leave the file as it was.
use std::fs;
use std::path::Path;
use std::process::Command;

fn slip(dir: &Path, args: &[&str]) -> String {
    let mut c = Command::new(env!("CARGO_BIN_EXE_slip"));
    let out = c.args(args).current_dir(dir).env("SLIP_HARNESS", "1").output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn refused(name: &str, kind: &str, text: &str) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zz-wp1103-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    fs::write(dir.join("a.cpp"), text).unwrap();
    let cdb = format!(
        "[{{\"directory\": \"{}\", \"file\": \"a.cpp\", \"command\": \"clang++ -std=c++17 -c a.cpp\"}}]\n",
        dir.display()
    );
    fs::write(dir.join("cdb.json"), cdb).unwrap();
    let planned = slip(&dir, &["plan", "--db", "cdb.json", "--store", "store"]);
    let plan = planned.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    let args = ["rename", "--plan", plan, "--from", "n::T", "--to", "U", "--kind", kind];
    let out = slip(&dir, &[&args[..], &["--owned", ".", "--store", "store", "--write"]].concat());
    assert!(out.contains("refusal site_refused macro_body: "), "{name}: {out}");
    assert_eq!(fs::read_to_string(dir.join("a.cpp")).unwrap(), text, "{name}");
}

#[test]
fn zz_wp1103_a_befriended_constructor_and_destructor_in_a_body() {
    refused(
        "befriended",
        "class",
        "namespace n { struct T { T() : v(1) {} ~T() {} int v; }; }\n\
         struct C {\n#define F friend n::T::T();\n  F\n};\n\
         struct D {\n#define G friend n::T::~T();\n  G\n};\n\
         int main() { return n::T().v == 1 ? 0 : 1; }\n",
    );
}

#[test]
fn zz_wp1103_a_using_declaration_in_a_block_in_a_body() {
    refused(
        "block-using-class",
        "class",
        "namespace n { struct T { int v = 0; }; }\n#define USE using n::T;\n\
         int main() { USE T t; return t.v; }\n",
    );
    refused(
        "block-using-function",
        "function",
        "namespace n { int T() { return 0; } }\n#define USE using n::T;\n\
         int main() { USE return T(); }\n",
    );
}
