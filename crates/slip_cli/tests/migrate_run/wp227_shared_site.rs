use super::wp438_judge::run_with_options;
use super::*;

const LOOKUP: &str = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";

// The same opening and line-number paste as `wp218_split_lookup.rs`.
const MOVE: &str = "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {
struct S {};
int f(S) { return 1; }
}
int CAT(marker_,__LINE__);
";

/// A second TU in which `detail` names a different moving namespace.
const OTHER_HEAD: &str = "namespace legacy::detail { struct S {}; inline int f(S) { return 1; } }
namespace legacy::inner::detail { struct S {}; inline int f(S) { return 3; } }
using namespace legacy::inner;
using namespace legacy::inner::detail;
";

fn exit_of(root: &Path, tu: &str, vfs: bool) -> i32 {
    let vfs_path = root.join("vfs.json");
    let program = root.join(format!("{tu}.{}.out", if vfs { "image" } else { "pre" }));
    clang_runs_fixture(&root.join("src").join(tu), &program, vfs.then_some(vfs_path.as_path()))
}

/// Runs the migration and checks that every TU's program exits as before.
fn same_behaviour(tag: &str, body: &str, files: &[(&str, &str)], tus: &[&str]) {
    let root = test_root(tag);
    let files: Vec<_> =
        std::iter::once(("dep/lookup.h", LOOKUP)).chain(files.iter().copied()).collect();
    let summary = run_with_options(
        &root,
        "0",
        &format!("{MOVE}{body}namespace legacy {{ int unrelated() {{ return 0; }} }}\n"),
        "",
        &files,
        &[],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert_eq!(
        get_str(&summary, "stop_reason"),
        Some("refusal_free"),
        "{tag}: {summary:?}\n{patch}"
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{tag}: {summary:?}");
    assert!(!patch.contains("+++ b/shared.h"), "{tag}: {patch}");
    assert!(patch.contains("namespace acme { int unrelated()"), "{tag}: {patch}");
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), tus, &patch);
    for tu in tus {
        assert_eq!(exit_of(&root, tu, false), 0, "{tag}: {tu} before migration");
        assert_eq!(exit_of(&root, tu, true), 0, "{tag}: {tu} after migration\n{patch}");
    }
}

/// (1) Both readers of the shared reference move, but to different
/// namespaces: no single rooted spelling serves both.
#[test]
fn wp227_readers_with_different_moving_targets() {
    same_behaviour(
        "wp227-two-targets",
        "#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n",
        &[
            ("shared.h", "static inline int call() { return detail::f(S{}); }\n"),
            (
                "other.cpp",
                &format!(
                    "{OTHER_HEAD}#include \"shared.h\"\nint main() {{ return call() - 3; }}\n"
                ),
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}

/// (1) The reference is written in a macro body that two TUs expand with
/// different meanings.
#[test]
fn wp227_macro_body_read_differently() {
    same_behaviour(
        "wp227-macro-reader",
        "#include \"shared.h\"\nint main() { return CALL - 1 + marker_8; }\n",
        &[
            ("shared.h", "#define CALL detail::f(S{})\n"),
            (
                "other.cpp",
                &format!("{OTHER_HEAD}#include \"shared.h\"\nint main() {{ return CALL - 3; }}\n"),
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}

/// (1) A using-declaration names the function through the nominated
/// namespace, and another TU reads it as a different function.
#[test]
fn wp227_using_declaration_reader() {
    same_behaviour(
        "wp227-using-decl",
        "#include \"shared.h\"\nint main() { return call() - 1 + marker_8; }\n",
        &[
            ("shared.h", "using detail::f;\nstatic inline int call() { return f(S{}); }\n"),
            (
                "other.cpp",
                &format!(
                    "{OTHER_HEAD}#include \"shared.h\"\nint main() {{ return call() - 3; }}\n"
                ),
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}

/// An instantiated template can read the same qualified source differently.
#[test]
fn wp227_template_reader() {
    same_behaviour(
        "wp227-template-reader",
        "#include \"shared.h\"\nint main() { return call(0) - 1 + marker_8; }\n",
        &[
            ("shared.h", "template<class T> static int call(T) { return detail::f(S{}); }\n"),
            (
                "other.cpp",
                &format!(
                    "{OTHER_HEAD}#include \"shared.h\"\nint main() {{ return call(0) - 3; }}\n"
                ),
            ),
        ],
        &["m.cpp", "other.cpp"],
    );
}
