//! Review probe: two owned units, each with an inline entity of one name, one in `legacy` and one
//! in `acme`. The move makes them one entity. With `--outcome-digest only` the run publishes an
//! image whose program prints "5 5" where the source prints "5 9". Expected: nothing published.
use std::fs;
use std::path::Path;
use std::process::Command;

fn run(tag: &str, m: &str, n: &str) {
    let dir = std::env::temp_dir().join(format!("zz-cross-unit-{tag}-{}", std::process::id()));
    let src = dir.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("m.cpp"), m).unwrap();
    fs::write(src.join("n.cpp"), n).unwrap();
    let entry = |f: &str| {
        let path = src.join(f);
        format!(
            "{{\"directory\":\"{}\",\"file\":\"{}\",\"arguments\":[\"/usr/bin/clang++-19\",\"-std=c++20\",\"-c\",\"{}\"]}}",
            src.display(),
            path.display(),
            path.display()
        )
    };
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[{},{}]", entry("m.cpp"), entry("n.cpp"))).unwrap();
    fs::write(dir.join("policy"), "").unwrap();
    let flag = |f: &str, p: &Path| [f.to_owned(), p.display().to_string()];
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_slip"));
    cmd.env("SLIP_HARNESS", "1").args(["migrate", "run", "--from", "legacy", "--to", "acme"]);
    cmd.args(["-j", "2", "--judge-rounds", "40", "--judged-control", "--outcome-digest", "only"]);
    for (f, p) in [
        ("--db", db.clone()),
        ("--owned", src.clone()),
        ("--policy", dir.join("policy")),
        ("--store", dir.join("store")),
        ("--summary", dir.join("summary.json")),
        ("--relative-to", src.clone()),
        ("--patch", dir.join("final.patch")),
        ("--vfs", dir.join("vfs.json")),
    ] {
        cmd.args(flag(f, &p));
    }
    let out = cmd.output().unwrap();
    let patch = fs::read_to_string(dir.join("final.patch")).unwrap_or_default();
    assert!(patch.is_empty(), "{tag}: published: {}\n{patch}", String::from_utf8_lossy(&out.stdout));
}

const MAIN: &str = "extern \"C\" int printf(const char *, ...);\n";

#[test]
fn zz_two_inline_functions_of_one_name_are_not_joined() {
    let m = "namespace legacy { inline int k() { return 5; } inline int (*kp())() { return &k; } }\nint g();\nint main() { printf(\"%d %d\\n\", legacy::kp()(), g()); }\n";
    let n = "namespace acme { inline int k() { return 9; } inline int (*kq())() { return &k; } }\nint g() { return acme::kq()(); }\n";
    run("fn", &format!("{MAIN}{m}"), n);
}

#[test]
fn zz_two_variables_of_one_name_are_not_joined() {
    let m = "namespace legacy { int k = 5; }\nint g();\nint main() { printf(\"%d %d\\n\", legacy::k, g()); }\n";
    let n = "namespace acme { int k = 9; }\nint g() { return acme::k; }\n";
    run("var", &format!("{MAIN}{m}"), n);
}
