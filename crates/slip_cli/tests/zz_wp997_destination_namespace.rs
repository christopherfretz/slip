//! Review probe: what one item says of a destination namespace does not change
//! because another, unrelated item is of a moving namespace.
use std::fs;
use std::path::Path;

#[path = "../../../tests/common/oracle.rs"]
#[allow(dead_code)]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
#[allow(dead_code)]
mod proc;

#[test]
fn zz_a_destination_namespace_does_not_move_and_the_function_keeps_its_steps() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zz-wp997-destination");
    let _ = fs::remove_dir_all(&root);
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    let files = [
        ("aa.h", "namespace acme {\ninline int aa(int) { return 1; }\n}\n"),
        ("nb.h", "namespace acme {\nnamespace bb { inline int w() { return 2; } }\n}\n"),
        ("f.h", "namespace legacy {\nnamespace aa { inline int x() { return 3; } }\n}\n"),
        ("g.h", "namespace legacy {\ninline int bb(int) { return 4; }\n}\n"),
        (
            "a.cpp",
            "#include \"aa.h\"\n#include \"f.h\"\nint b();\n\
             int main() { return legacy::aa::x() + acme::aa(0) + b() - 10; }\n",
        ),
        (
            "b.cpp",
            "#include \"nb.h\"\n#include \"g.h\"\nint b() { return legacy::bb(0) + acme::bb::w(); }\n",
        ),
    ];
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let at = src.display();
    let entry = |unit: &str| {
        format!(
            "{{\"directory\":\"{at}\",\"file\":\"{at}/{unit}\",\"arguments\":\
             [\"clang++-19\",\"-std=c++20\",\"-I{at}\",\"-c\",\"{at}/{unit}\"]}}"
        )
    };
    let db = root.join("compile_commands.json");
    fs::write(&db, format!("[{},{}]", entry("a.cpp"), entry("b.cpp"))).unwrap();
    fs::write(root.join("policy"), "").unwrap();
    let path = |name: &str| root.join(name);
    let out = proc::program(env!("CARGO_BIN_EXE_slip"))
        .env("SLIP_HARNESS", "1")
        .args(["migrate", "run", "--from", "legacy", "--to", "acme"])
        .args(["--closed-world", "--placement-assumptions", "--judged-control"])
        .args(["--judge-rounds", "40", "--unlisted-readonly"])
        .args(["--db".as_ref(), db.as_os_str()])
        .args(["--policy".as_ref(), path("policy").as_os_str()])
        .args(["--owned".as_ref(), src.as_os_str()])
        .args(["--readonly".as_ref(), src.join("dep").as_os_str()])
        .args(["--unobserved".as_ref(), src.as_os_str()])
        .args(["--store".as_ref(), path("store").as_os_str()])
        .args(["--summary".as_ref(), path("summary.json").as_os_str()])
        .args(["--patch".as_ref(), path("final.patch").as_os_str()])
        .args(["--rounds-dir".as_ref(), path("rounds").as_os_str()])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    let list = fs::read_to_string(path("rounds/conflicts.txt")).expect(&said);
    assert!(!list.contains("other acme::bb: moves"), "{list}");
    let proposed = fs::read_to_string(path("rounds/steps.proposed")).unwrap();
    assert_eq!(proposed, "stay legacy::aa::*\nrename legacy::bb bb_legacy function\n", "{list}");
}
