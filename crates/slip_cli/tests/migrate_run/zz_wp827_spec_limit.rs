//! Probes for the bullet of `spec/landed/migrate/WP-827.md` that starts "A soft line
//! declares a class only if it is the class's first declaration". Each test passes: it
//! states what the head does.
use super::wp438_judge::run_switched;
use super::*;

const DEP: &str =
    "#pragma once\nnamespace legacy { class A; inline int f(const A &) { return 0; } }\n";
const MAIN: &str = "#include \"a.h\"\nint main() { legacy::A a; return a.get() + 6; }\n";

fn ends(name: &str, files: &[(&str, &str)]) {
    for switch in [None, Some("1")] {
        let root = test_root(&format!("zz-wp827-{name}-{}", switch.unwrap_or("off")));
        let options = (&["--judged-control"][..], "c++20");
        let (code, said, summary) =
            run_switched(&root, "40", MAIN, "", files, options, |_| {}, switch);
        assert_eq!(code, 0, "{name} {switch:?}: {said}");
        assert_ne!(get_str(&summary, "stop_reason"), Some("fold_error"), "{said}");
    }
}

/// A read-only file defines `f`, an owned class names it, and the run does not end with
/// `fold_error`: an owned file declares `f` at namespace scope too.
#[test]
fn zz_wp827_a_read_only_function_declared_again_does_not_end_the_run() {
    ends(
        "declared-again",
        &[
            ("dep/d.h", DEP),
            (
                "a.h",
                "#pragma once\n#include \"dep/d.h\"\nnamespace legacy { int f(const A &);\n\
                 class A { friend int f(const A &); int n = 1; public: int get() const { return n; } }; }\n",
            ),
        ],
    );
}

/// The same where the owned friend line is the first declaration of `f`.
#[test]
fn zz_wp827_a_friend_line_before_the_read_only_definition_does_not_end_the_run() {
    ends(
        "friend-first",
        &[
            (
                "dep/d.h",
                "#pragma once\nnamespace legacy { inline int f(const A &) { return 0; } }\n",
            ),
            (
                "a.h",
                "#pragma once\nnamespace legacy {\n\
                 class A { friend int f(const A &); int n = 1; public: int get() const { return n; } }; }\n\
                 #include \"dep/d.h\"\n",
            ),
        ],
    );
}
