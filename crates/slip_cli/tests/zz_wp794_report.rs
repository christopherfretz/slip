//! Review probes for the report of WP-794 §7. Both tests state what the spec
//! says; at the reviewed head both fail.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn run(tag: &str, files: &[(&str, &str)], mode: &str, cxx: &str) -> String {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(tag);
    let _ = fs::remove_dir_all(&root);
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    let mut db = Vec::new();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
        if name.ends_with(".cpp") {
            let file = src.join(name).display().to_string();
            db.push(format!(
                "{{\"directory\":\"{0}\",\"file\":\"{file}\",\"arguments\":[\"{cxx}\",\"-std=c++20\",\"-I{0}\",\"-c\",\"{file}\"]}}",
                src.display()
            ));
        }
    }
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    fs::write(root.join("policy"), "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_slip"))
        .args(["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"])
        .args(["--judge-rounds", "40", mode, "--closed-world"])
        .arg("--policy")
        .arg(root.join("policy"))
        .arg("--db")
        .arg(src.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--readonly")
        .arg(src.join("dep"))
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary.json"))
        .arg("--relative-to")
        .arg(&src)
        .arg("--patch")
        .arg(root.join("final.patch"))
        .arg("--vfs")
        .arg(root.join("vfs.json"))
        .env("SLIP_HARNESS", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    fs::read_to_string(root.join("summary.json")).unwrap().split_whitespace().collect()
}

/// `a.cpp` and `b.cpp` have equal undecided rows and read no file that the
/// image changes. §7: `undecided` is a part of `compared` and `not_compiled`,
/// and `unconfirmed` has a row for each that was not accepted.
#[test]
fn zz_wp794_a_reader_that_reads_no_changed_file() {
    let dep = "#pragma once\nnamespace legacy { struct B { static constexpr int k() { return 4; } }; }\n#define DEPK() B::k()\n";
    let own = "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { static_assert([] { return DEPK(); }() == 4); }\n";
    let unit =
        |n: &str| format!("#include \"own.h\"\nnamespace legacy {{ int {n}() {{ return 0; }} }}\n");
    let (a, b) = (unit("unrelated"), unit("elsewhere"));
    let summary = run(
        "zz-wp794-no-changed-file",
        &[
            ("dep/dep.h", dep),
            ("own.h", own),
            ("a.cpp", &a),
            ("b.cpp", &b),
            ("c.cpp", "namespace legacy { int third() { return 0; } }\n"),
            ("m.cpp", "int main() { return 7; }\n"),
        ],
        "--site-ladders",
        "g++",
    );
    assert!(summary.contains("\"compared\":1,\"no_changed_file\":3"), "{summary}");
    assert!(summary.contains("\"undecided\":2"), "{summary}");
    assert!(!summary.contains("\"unconfirmed\":[]"), "no `unconfirmed` row for a.cpp and b.cpp");
}

/// The comparison gives no answer (a symbol without a name): nothing was found
/// to differ. §7: `now` is `undecided` then.
#[test]
fn zz_wp794_a_reader_that_was_never_compared() {
    let dep = "#pragma once\nstruct X { explicit constexpr X() { } };\nstruct Y { };\nstruct B { };\nconstexpr int k(Y, const B &) { return 7; }\nnamespace legacy { }\nnamespace acme { constexpr int other(X, const B &) { return 9; } }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct E : B { int v; }; int g() { return 0; } }
template <class T> T &&dv();
template <class F, class A, class L, class = decltype(dv<F>()(dv<A>()))>
constexpr int can(L, int) { return 7; }
template <class F, class A, class L> constexpr int can(L, long) { return 50; }
constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };
void f() noexcept(([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }()) == 7) {}
int main() { char a[([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())]; return sizeof a + legacy::g(); }
";
    let summary = run(
        "zz-wp794-never-compared",
        &[("dep/dep.h", dep), ("m.cpp", main)],
        "--site-ladders",
        "g++",
    );
    assert!(summary.contains("\"undecided\":1"), "{summary}");
    assert!(summary.contains("source:doesnotcompile"), "{summary}");
    assert!(summary.contains("\"now\":\"undecided\""), "{summary}");
}
