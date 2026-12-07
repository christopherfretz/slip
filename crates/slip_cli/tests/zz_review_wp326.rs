//! Review probes for WP-326 (call ABI participation and ADL openness in
//! static assertions). Each case qualifies a dependent call whose ADL
//! candidate is lost, in a context Kiln classifies as contributing no ABI
//! signature bytes, and checks that verify does not accept it. A separate
//! client shows the two images differ for one instantiation.

#[path = "../../slip_refactor/tests/relocate_render.rs"]
mod cases;
#[path = "../../../tests/common/executable.rs"]
mod executable;

use std::path::Path;

use cases::common::{self, case_scratch, proc, verify_cli};
#[allow(unused_imports)]
use slip_model::json;
use verify_cli::{Image, Outcome};

fn trees(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> case_scratch::Scratch {
    let root = case_scratch::Scratch::from_root(common::work_root, &format!("zz-review-{name}"))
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

const COMMON: &str = "namespace assoc {
    struct Arg { constexpr operator int() const { return 4; } };
    constexpr bool check(Arg) { return true; }
}
int main() { return 0; }\n";

const CHECK: &str = "constexpr bool check(int) { return false; }";

/// `shape` holds `CALL`, replaced by the call's spelling; `use_` is a
/// constant expression over `legacy::Small` instantiated with `assoc::Arg`.
fn adl_lost(name: &str, shape: &str, use_: &str) -> Outcome {
    let pre = format!("{COMMON}namespace legacy {{ {CHECK}\n{} }}\n", shape.replace("CALL", "check"));
    let post = format!(
        "{COMMON}namespace acme {{ {CHECK} }}\nnamespace legacy {{ {} }}\n",
        shape.replace("CALL", "::acme::check")
    );
    let obs = &[("a.cpp", &[][..])];
    let root = trees(name, &[("a.cpp", &pre)], &[("a.cpp", &post)]);
    for side in ["pre", "post"] {
        assert_eq!(
            cases::clang_image_exit(&root.join(side), &root.join(format!("objs-{side}")), obs),
            Some(0),
            "{name} {side}"
        );
    }
    let outcome = verify(&root, obs, "relocate legacy => :: acme\nkept legacy::Small\n");

    let client = format!("#include \"a.cpp\"\nstatic_assert({use_});\n");
    let croot = trees(
        &format!("{name}-client"),
        &[("a.cpp", &pre), ("client.cpp", &client)],
        &[("a.cpp", &post), ("client.cpp", &client)],
    );
    let (pre_ok, pre_err) = cases::clang_main_syntax(&croot.join("pre"), "client.cpp");
    assert!(pre_ok, "{name}: {pre_err}");
    let (post_ok, post_err) = cases::clang_main_syntax(&croot.join("post"), "client.cpp");
    assert!(!post_ok && post_err.contains("static assertion failed"), "{name}: {post_err}");
    outcome
}

fn assert_not_verified(name: &str, o: Outcome) {
    assert!(!matches!(o, Outcome::Verified), "{name}: verify accepted an ADL-losing image");
}

#[test]
fn zz_wp326_adl_lost_field_initializer() {
    let n = "field";
    assert_not_verified(
        n,
        adl_lost(n, "template<class T> struct Small { bool v = CALL(T{}); };", "legacy::Small<assoc::Arg>{}.v"),
    );
}

#[test]
fn zz_wp326_adl_lost_static_member() {
    let n = "static-member";
    assert_not_verified(
        n,
        adl_lost(
            n,
            "template<class T> struct Small { static constexpr bool v = CALL(T{}); };",
            "legacy::Small<assoc::Arg>::v",
        ),
    );
}

#[test]
fn zz_wp326_adl_lost_enumerator() {
    let n = "enumerator";
    assert_not_verified(
        n,
        adl_lost(
            n,
            "template<class T> struct Small { enum { v = CALL(T{}) }; };",
            "legacy::Small<assoc::Arg>::v",
        ),
    );
}

#[test]
fn zz_wp326_adl_lost_variable_template() {
    let n = "variable-template";
    assert_not_verified(
        n,
        adl_lost(n, "template<class T> constexpr bool Small = CALL(T{});", "legacy::Small<assoc::Arg>"),
    );
}

#[test]
fn zz_wp326_adl_lost_local_variable() {
    let n = "local-variable";
    assert_not_verified(
        n,
        adl_lost(
            n,
            "template<class T> constexpr bool Small() { bool v = CALL(T{}); return v; }",
            "legacy::Small<assoc::Arg>()",
        ),
    );
}

#[test]
fn zz_wp326_adl_lost_default_argument() {
    let n = "default-argument";
    assert_not_verified(
        n,
        adl_lost(
            n,
            "template<class T> constexpr bool Small(bool v = CALL(T{})) { return v; }",
            "legacy::Small<assoc::Arg>()",
        ),
    );
}

#[test]
fn zz_wp326_adl_lost_default_template_argument() {
    let n = "default-template-argument";
    assert_not_verified(
        n,
        adl_lost(
            n,
            "template<class T, bool V = CALL(T{})> struct Small { static constexpr bool v = V; };",
            "legacy::Small<assoc::Arg>::v",
        ),
    );
}

#[test]
fn zz_wp326_adl_lost_local_static_assert() {
    let n = "local-static-assert";
    assert_not_verified(
        n,
        adl_lost(
            n,
            "template<class T> constexpr bool Small() { static_assert(CALL(T{}) || true); return CALL(T{}); }",
            "legacy::Small<assoc::Arg>()",
        ),
    );
}

const POW2: &str = "constexpr bool isPow2(unsigned long long v) { return v && !(v & (v - 1)); }";

fn twins(name: &str, pre_body: &str, post_body: &str, extra: &str) -> Outcome {
    let pre = format!(
        "{extra}namespace legacy {{\n{POW2}\ntemplate<unsigned N> struct Small {{ {pre_body} int a[N]; }};\n}}\n\
         int main() {{ legacy::Small<4> s{{}}; return s.a[0]; }}\n"
    );
    let post = format!(
        "{extra}namespace acme {{ {POW2} }}\nnamespace legacy {{\n\
         template<unsigned N> struct Small {{ {post_body} int a[N]; }};\n}}\n\
         int main() {{ legacy::Small<4> s{{}}; return s.a[0]; }}\n"
    );
    let obs = &[("a.cpp", &[][..])];
    let root = trees(name, &[("a.cpp", &pre)], &[("a.cpp", &post)]);
    for side in ["pre", "post"] {
        assert_eq!(
            cases::clang_image_exit(&root.join(side), &root.join(format!("objs-{side}")), obs),
            Some(0),
            "{name} {side}"
        );
    }
    verify(&root, obs, "relocate legacy => :: acme\nkept legacy::Small\n")
}

/// Two assertions in one class whose keys become equal after the
/// binding-preserving respelling: both bind `isPow2` in each image.
#[test]
fn zz_wp326_twin_assertions_same_binding() {
    let o = twins(
        "twins-same",
        "static_assert(isPow2(N)); static_assert(::legacy::isPow2(N), \"m\");",
        "static_assert(::acme::isPow2(N)); static_assert(::acme::isPow2(N), \"m\");",
        "",
    );
    assert!(matches!(o, Outcome::Verified), "{o:?}");
}

/// Twins again, but the second now binds a different function: the
/// changed condition must not keep its key or hide behind its twin.
#[test]
fn zz_wp326_twin_assertions_one_rebound() {
    let alt = "namespace alt { constexpr bool isPow2(unsigned v) { return v == 4; } }\n";
    let o = twins(
        "twins-rebound",
        "static_assert(isPow2(N)); static_assert(::legacy::isPow2(N));",
        "static_assert(::acme::isPow2(N)); static_assert(::alt::isPow2(N));",
        alt,
    );
    assert!(!matches!(o, Outcome::Verified), "{o:?}");
}
