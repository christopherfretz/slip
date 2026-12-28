//! A class with a virtual function, named where the full path is now offered, by
//! a class that a policy holds. The compile command names its compiler without a
//! version, `clang++`. The run has to publish what it can: `other` moves.
use super::*;

const LIB: &str = "#pragma once
#define CAT0(a, b) a##b
#define CAT(a, b) CAT0(a, b)
#define SIZE_OF(T) sizeof(T)
namespace lib { struct Present {}; }
";

const UNSPLIT: &str = "#pragma once
namespace app {
#if 1
struct Tag {};
inline int hold() { return 0; }
#endif
inline int later() { return 0; }
}
";

const QUALIFIER: &str = "#include \"dep/lib.h\"
#include \"unsplit.h\"
namespace app { namespace targets {
template <class T> struct Base { static int c() { return 4; } virtual int v() const { return 1; } };
template <class T> struct Darwin : Base<T> {
  int f() const { return Base<T>::c(); }
};
} }
namespace app { inline int other() { return 0; } }
int CAT(marker_, __LINE__);
int main() { return app::targets::Darwin<lib::Present>().f() - 4 + app::other() + marker_10; }
";

const ARGUMENT: &str = "#include \"dep/lib.h\"
#include \"unsplit.h\"
namespace app { namespace targets { struct Poly { virtual int v() const { return 4; } }; } }
namespace app { struct Table { int size() const { return SIZE_OF(targets::Poly) == sizeof(void*) ? 4 : 1; } }; }
namespace app { inline int other() { return 0; } }
int CAT(marker_, __LINE__);
int main() { return app::Table().size() + app::targets::Poly().v() - 8 + app::other() + marker_6; }
";

/// The patch of a judged run from `app` to `lib`.
fn published(tag: &str, main: &str, held: &str, standard: &str) -> (String, String) {
    let root = test_root(&format!("zz-review-735-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in [("dep/lib.h", LIB), ("unsplit.h", UNSPLIT), ("main.cpp", main)] {
        fs::write(src.join(path), text).unwrap();
    }
    // The suite's compiler under the name `clang++`.
    let compiler = root.join("clang++");
    std::os::unix::fs::symlink(oracle::oracle().as_command_word(), &compiler).unwrap();
    let cdb = write_cdb_standard(&src, &compiler, &["main.cpp"], standard);
    let policy = format!("{held}stay app::hold()\nstay app::later()\n");
    fs::write(root.join("policy"), policy).unwrap();
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", "app", "--to", "lib", "-j", "1"]);
    command.args(["--closed-world", "--judged-control", "--judge-rounds", "40"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    let out = command.env("SLIP_HARNESS", "1").output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{said}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (patch, said)
}

#[test]
fn a_polymorphic_base_named_as_a_qualifier_does_not_take_the_image_away() {
    for standard in ["c++17", "c++23"] {
        let held = "stay app::targets::Darwin\n";
        let (patch, said) = published("qualifier", QUALIFIER, held, standard);
        assert!(patch.contains("inline int other()"), "{standard}: {said}");
    }
}

#[test]
fn a_polymorphic_class_named_in_a_macro_argument_does_not_take_the_image_away() {
    for standard in ["c++17", "c++23"] {
        let held = "stay app::Table\n";
        let (patch, said) = published("argument", ARGUMENT, held, standard);
        assert!(patch.contains("inline int other()"), "{standard}: {said}");
    }
}
