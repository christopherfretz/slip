//! Review probe (WP-340, round 1): calls whose lookup and ADL Clang 19 defers
//! to instantiation, beyond the shapes of `wp340_qualified_call_loses_deferred_adl`.
//! Qualifying each loses the `assoc::check` candidate: Clang 19 compiles the
//! original client and rejects the qualified one, so verify must not accept.

#[path = "../../slip_refactor/tests/relocate_render.rs"]
mod cases;
#[path = "../../../tests/common/executable.rs"]
mod executable;

use std::path::Path;

#[allow(unused_imports, reason = "the shared cases read `super::proc`")]
use cases::common::{self, case_scratch, proc, verify_cli};
use verify_cli::{Image, Outcome};

fn trees(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> case_scratch::Scratch {
    let root = case_scratch::Scratch::from_root(common::work_root, &format!("verify-hook-{name}"))
        .unwrap();
    for (side, files) in [("pre", pre), ("post", post)] {
        for (rel, text) in files {
            let p = root.join(side).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }
    root
}

fn verify(root: &Path, obs: &[(&str, &[&str])], declared: &str) -> Outcome {
    let img = Image {
        pre: &root.join("pre"),
        post: &root.join("post"),
        observers: obs,
        declared,
        kept_keys: &[],
        stays: &[],
        std: "c++20",
    };
    verify_cli::verify_image(&root.join("work"), &img)
}

fn shape_verify(name: &str, pre: &str, post: &str) -> Outcome {
    let root = trees(name, &[("a.cpp", pre)], &[("a.cpp", post)]);
    let obs = &[("a.cpp", &[][..])];
    for side in ["pre", "post"] {
        assert_eq!(
            cases::clang_image_exit(&root.join(side), &root.join(format!("objs-{side}")), obs),
            Some(0),
            "{name} {side}"
        );
    }
    verify(&root, obs, "relocate legacy => :: acme\nkept legacy::Small\n")
}

#[test]
fn zz_review_340_qualified_call_loses_deferred_adl() {
    let common = "namespace assoc {
        struct Arg { constexpr operator int() const { return 4; } };
        constexpr bool check(Arg) { return true; }
    }
    int main() { return 0; }\n";
    let decls = "constexpr bool check(int) { return false; }";
    let mut failures = Vec::new();
    for (name, head, pre_call, post_call, instantiation) in [
        (
            "using-decl",
            "template<class T>",
            "[] { using ::legacy::check; return check(T{}); }()",
            "[] { using ::acme::check; return ::acme::check(T{}); }()",
            "assoc::Arg",
        ),
        (
            "using-directive",
            "template<class T>",
            "[] { using namespace ::legacy; return check(T{}); }()",
            "[] { using namespace ::acme; return ::acme::check(T{}); }()",
            "assoc::Arg",
        ),
        ("auto-nttp", "template<auto A>", "check(A)", "::acme::check(A)", "assoc::Arg{}"),
        (
            "typed-nttp",
            "template<class T, T A>",
            "check(A)",
            "::acme::check(A)",
            "assoc::Arg, assoc::Arg{}",
        ),
    ] {
        let assertion = |call: &str| format!("{head} struct Small {{ static_assert({call}); }};");
        let pre = format!("{common}namespace legacy {{ {decls}\n{} }}\n", assertion(pre_call));
        let post = format!(
            "{common}namespace acme {{ {decls} }}\nnamespace legacy {{ {} }}\n",
            assertion(post_call)
        );
        let client = format!("#include \"a.cpp\"\nlegacy::Small<{instantiation}> instantiate;\n");
        let root = trees(
            &format!("zz340-{name}-client"),
            &[("a.cpp", &pre), ("client.cpp", &client)],
            &[("a.cpp", &post), ("client.cpp", &client)],
        );
        let (pre_ok, pre_stderr) = cases::clang_main_syntax(&root.join("pre"), "client.cpp");
        assert!(pre_ok, "{name}: {pre_stderr}");
        let (post_ok, _) = cases::clang_main_syntax(&root.join("post"), "client.cpp");
        assert!(!post_ok, "{name}: the qualified client compiles");
        let outcome = shape_verify(&format!("zz340-{name}"), &pre, &post);
        eprintln!("{name}: {outcome:?}");
        if matches!(outcome, Outcome::Verified) {
            failures.push(format!("{name}: verify accepts a pair Clang 19 tells apart"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
