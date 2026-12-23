//! WP-648: an image is built and run by Clang and by each GCC of the host,
//! and a difference fails the test (`tests/common/image.rs`).

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "image/known.rs"]
mod known;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use case_scratch::Scratch;
use oracle::image::{GCCS, clang_only, differs};

const STANDARDS: [&str; 2] = ["-std=c++20", "-std=c++23"];

/// Two programs that return 3, and their images with the definition of a C
/// linkage entity moved without the declarations a dependency holds at block
/// scope. The images return 3 with Clang, and with GCC at `-O0` or with
/// `-fPIC`. At `-O2` alone GCC takes the two names for two entities, and they
/// return 9.
const SPLIT: [(&str, &str); 2] = [
    (
        "inline int m() { int w(int); return w(3); } inline auto p() { int w(int); return &w; }",
        "extern \"C\" int w(int a) { return a; } inline bool same(int (*f)(int)) { return f == &w; }",
    ),
    (
        "inline int m() { extern int v; return v; } inline auto p() { extern int v; return &v; }",
        "extern \"C\" { int v = 3; } inline bool same(int *f) { return f == &v; }",
    ),
];

fn split((dep, own): (&str, &str), namespace: &str) -> String {
    format!(
        "namespace legacy {{ extern \"C\" {{ {dep} }} }}\nnamespace {namespace} {{ {own} }}\n\
         int main() {{ return {namespace}::same(legacy::p()) ? legacy::m() : 9; }}\n"
    )
}

/// A directory of the test, and the exit code of `text` built in it.
fn returned(dir: &Path, standard: &str, text: &str) -> Option<i32> {
    let (source, exe) = (dir.join("m.cpp"), dir.join("program"));
    std::fs::write(&source, text).unwrap();
    // GCC gets neither `-O0` nor `-fPIC`.
    let mut link = oracle::oracle().link();
    link.args([standard, "-O0", "-fPIC"]).arg(&source).arg("-o").arg(&exe);
    let built = link.output().unwrap();
    built.status.success().then(|| proc::built(&exe).status().unwrap().code().unwrap())
}

fn scratch(tag: &str) -> Scratch {
    Scratch::in_temp(tag).unwrap()
}

#[test]
fn an_image_that_only_an_optimizing_gcc_runs_otherwise_is_caught() {
    let dir = scratch("wp648-split");
    for program in SPLIT {
        for standard in STANDARDS {
            assert_eq!(returned(&dir, standard, &split(program, "legacy")), Some(3));
            // The guard fails if a GCC of the host does not say this.
            let _wrong = differs(&GCCS, "exit status: 9, \"\"; Clang's: exit status: 3,");
            assert_eq!(returned(&dir, standard, &split(program, "acme")), Some(3));
        }
    }
}

/// A rooted name in the head of a class (WP-677) builds with Clang alone.
const ROOTED: &str = "namespace legacy { struct X { struct A; }; }\n\
                      struct ::legacy::X::A { };\nint main() { }\n";

#[test]
#[should_panic(expected = "rejects what Clang accepts")]
fn a_build_only_clang_accepts_fails_the_test() {
    returned(&scratch("wp648-rejects"), "-std=c++23", ROOTED);
}

#[test]
#[should_panic(expected = "no longer differs: another reason")]
fn a_guard_for_a_difference_that_is_gone_fails_the_test() {
    let _none = differs(&GCCS, "another reason");
    returned(&scratch("wp648-stale"), "-std=c++23", "int main() { }\n");
}

#[test]
fn a_program_for_clang_alone_is_not_given_to_gcc() {
    let _only = clang_only("a rooted name in the head of a class");
    assert_eq!(returned(&scratch("wp648-only"), "-std=c++23", ROOTED), Some(0));
}

/// An object, a duplicate definition and an overlay, as the tests use them.
#[test]
fn objects_and_overlays_reach_every_compiler() {
    let dir = scratch("wp648-forms");
    let path = |name: &str| -> PathBuf { dir.join(name) };
    std::fs::create_dir(path("inc")).unwrap();
    std::fs::create_dir(path("src")).unwrap();
    for (name, text) in [
        ("inc/v.h", "inline int v() { return 1; }\n"),
        ("src/m.cpp", "#include \"../inc/v.h\"\n#include <v.h>\nint main() { return v(); }\n"),
        ("src/twice.cpp", "int main() { return 5; }\n"),
        ("moved v.h", "#pragma once\ninline int v() { return 4; }\n"),
    ] {
        std::fs::write(path(name), text).unwrap();
    }
    let vfs = path("vfs.json");
    let overlay = format!(
        "{{\"version\": 0, \"roots\": [{{\"name\": \"{0}/inc\", \"type\": \"directory\", \
         \"contents\": [{{\"name\": \"v.h\", \"type\": \"file\", \
         \"external-contents\": \"{0}/moved v.h\"}}]}}]}}\n",
        dir.path().display()
    );
    std::fs::write(&vfs, overlay).unwrap();
    let object = |unit: &str| {
        let mut build = oracle::oracle().build();
        build.args(["-std=c++20", "-c", "-fPIC", "-ivfsoverlay"]).arg(&vfs);
        // Both forms of the option, and a path out of the unit's directory.
        build.arg(format!("-I{}", path("inc").display())).arg("-I").arg(path("src"));
        build.arg(path(&format!("src/{unit}.cpp")));
        let out = build.arg("-o").arg(path(&format!("{unit}.o"))).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        path(&format!("{unit}.o"))
    };
    let (main, twice) = (object("m"), object("twice"));
    let link = |shared: bool, objects: &[&PathBuf]| {
        let mut link = oracle::oracle().link();
        link.args(shared.then_some("-shared")).args(objects).arg("-o").arg(path("linked"));
        link.output().unwrap().status.success()
    };
    assert!(link(true, &[&main]));
    assert!(!link(true, &[&main, &twice]), "one name defined twice");
    assert!(link(false, &[&main]));
    assert_eq!(proc::built(&path("linked")).status().unwrap().code(), Some(4), "the overlay");
}

/// Where the gate runs the tests, a host without one of the GCCs fails.
/// Elsewhere it prints what it skips.
#[test]
fn a_missing_gcc_fails_where_nothing_may_be_skipped() {
    const CHILD: &str = "SLIP_WP648_NO_GCC";
    if let Some(dir) = std::env::var_os(CHILD) {
        assert_eq!(returned(Path::new(&dir), "-std=c++23", "int main() { }\n"), Some(0));
        return;
    }
    let (dir, path) = (scratch("wp648-missing"), std::env::var_os("PATH").unwrap());
    for (gate, tools, ok, line) in [
        (false, &[][..], true, "skipped: g++-13: not on PATH"),
        // GCC looks for the assembler and the linker on PATH.
        (false, &["g++-13", "as", "ld"], true, "skipped: g++-14: not on PATH"),
        (true, &["g++-14", "as", "ld"], false, "no g++-13 on PATH (SLIP_REQUIRE_ALL=1)"),
        (true, &["g++-13", "as", "ld"], false, "no g++-14 on PATH (SLIP_REQUIRE_ALL=1)"),
    ] {
        let bin = dir.join(format!("bin-{gate}-{}", tools.concat()));
        std::fs::create_dir(&bin).unwrap();
        let link = |to: &Path, name: &str| std::os::unix::fs::symlink(to, bin.join(name)).unwrap();
        link(Path::new(oracle::oracle().as_command_word()), "clang++-19");
        for tool in tools {
            let mut on_path = std::env::split_paths(&path).map(|dir| dir.join(tool));
            link(&on_path.find(|file| file.is_file()).expect(tool), tool);
        }
        let mut child: Command = proc::program(std::env::current_exe().unwrap());
        child.args(["--exact", "a_missing_gcc_fails_where_nothing_may_be_skipped", "--nocapture"]);
        child.env("PATH", &bin).env(CHILD, dir.path()).env_remove("SLIP_REQUIRE_ALL");
        if gate {
            child.env("SLIP_REQUIRE_ALL", "1");
        }
        let out = child.output().unwrap();
        let said = [out.stdout, out.stderr].map(|s| String::from_utf8(s).unwrap()).concat();
        assert_eq!(out.status.success(), ok, "{said}");
        assert!(said.contains(line), "{said}");
    }
}
