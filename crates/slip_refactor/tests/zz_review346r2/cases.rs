//! Review probes, round 2, for WP-346 (plan rules for definition lookup through
//! directives and for non-member functions found by argument-dependent lookup).
//! Each test states the behaviour the rule should have; a failing one is a finding.

use super::{Done, converge, engine};

/// Whatever the engine planned, it must not be a wrong image: no pin_none, and an
/// edited image compiles and (on the verify target) verifies.
fn assert_sound(done: &Done) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "pin_none\n{}", done.summary());
    if e.edited {
        assert!(e.clang_ok, "edited image does not compile\n{}", done.summary());
        assert_ne!(e.verified, Some(false), "verify rejects the edited image\n{}", done.summary());
    }
}

/// The narrowed exception keeps a block-scope directive's route to a read-only
/// candidate unheld. Mixed found set: the read-only candidate through the
/// directive, an editable one from the enclosing namespace.
#[test]
fn zz_r346r2_mixed_set_read_only_directive_candidate_is_sound() {
    let dep = "#pragma once
namespace legacy { namespace impl { constexpr int distribute(int n) { return n + 1; } } }
";
    let src = "#include \"dep/keep.h\"
namespace legacy {
constexpr int distribute(long n) { return 100; }
template<class T> struct Map {
    static constexpr int grow() { using namespace impl; return (distribute)(T::size); }
};
struct S { static constexpr long size = 3; };
int use() { return Map<S>::grow(); }
int unrelated() { return 42; }
}
int main() { return legacy::use() == 100 ? 0 : 1; }
";
    for policy in ["stay legacy::Map", "stay legacy::distribute", ""] {
        let got = converge(
            "zz_r346r2_mixed_ro",
            &[("dep/keep.h", dep), ("t.cpp", src)],
            &[("t.cpp", &[])],
            policy,
        );
        assert_sound(&got);
    }
}

/// Rule 1 by a block-scope using-declaration (not a directive), parenthesized call.
#[test]
fn zz_r346r2_block_using_declaration_call_is_sound() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
template<class T> struct Map {
    static constexpr int grow() { using impl::distribute; return (distribute)(T::size); }
};
struct S { static constexpr int size = 3; };
int use() { return Map<S>::grow(); }
int unrelated() { return 42; }
}
";
    for policy in ["stay legacy::Map", "stay legacy::impl::distribute", ""] {
        let got =
            converge("zz_r346r2_block_usingdecl", &[("t.cpp", src)], &[("t.cpp", &[])], policy);
        assert_sound(&got);
    }
}

/// F3 by another spelling: the class template named through an alias template.
/// `BoxRef<T>` is `Box<T>`, so its namespace is associated in every specialization.
#[test]
fn zz_r346r2_operator_template_through_alias_template_stays() {
    let src = "namespace legacy {
template<class T> struct Box { T v; };
template<class T> using BoxRef = Box<T>;
template<class T> bool operator==(const BoxRef<T> &l, int r) { return l.v == r; }
int unrelated() { return 42; }
}
";
    let got =
        converge("zz_r346r2_alias_tmpl", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::Box");
    assert!(got.stays("legacy::operator=="), "{}", got.summary());
}

/// Control: a concrete class in an inline namespace brings an operator of the
/// enclosing namespace ([basic.lookup.argdep]/3: an inline namespace adds its
/// enclosing namespace). Kiln's AssocSet answers it.
#[test]
fn zz_r346r2_operator_of_inline_namespace_class_stays() {
    let src = "namespace legacy {
inline namespace v1 { struct Val { int v; }; }
inline bool operator==(const Val &l, int r) { return l.v == r; }
int unrelated() { return 42; }
}
";
    let got = converge(
        "zz_r346r2_inline_concrete",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::v1::Val",
    );
    assert!(got.stays("legacy::operator=="), "{}", got.summary());
}

/// F3's interim read with an inline namespace: the class template is in
/// `legacy::v1` (inline), the operator in `legacy`. ADL on `Box<T>` looks in both,
/// as for the concrete control above.
#[test]
fn zz_r346r2_operator_template_of_inline_namespace_class_template_stays() {
    let src = "namespace legacy {
inline namespace v1 { template<class T> struct Box { T v; }; }
template<class T> bool operator==(const Box<T> &l, int r) { return l.v == r; }
int unrelated() { return 42; }
}
";
    let got = converge(
        "zz_r346r2_inline_tmpl",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::v1::Box",
    );
    assert!(got.stays("legacy::operator=="), "{}", got.summary());
}

/// Rule 2 for a named function with a defaulted class parameter: client
/// `fromJSON(v, out)` associates only `Value`'s namespace. With the function and
/// `Path` staying, `Value` must stay too (or the plan refuses): "at least one
/// bringer" is satisfied by `Path`, which a call that omits the default argument
/// does not associate.
#[test]
fn zz_r346r2_defaulted_parameter_is_not_a_bringer() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
struct Path { int p = 0; };
inline bool fromJSON(const Value &e, int &out, Path p = Path{}) { out = e.v + p.p; return true; }
int unrelated() { return 42; }
} }
";
    let got = converge(
        "zz_r346r2_default_arg",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::Path\nstay legacy::json::fromJSON",
    );
    assert!(got.stays("legacy::json::Value"), "{}", got.summary());
}
