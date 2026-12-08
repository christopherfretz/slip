//! WP-346 review cases (plan rules for definition lookup through directives and
//! for non-member functions found by argument-dependent lookup). Each states the
//! behaviour a rule must have; the engine's image of each converged plan is
//! checked as well.

use super::{Done, converge, engine};

/// Whatever the engine planned, it must not be a wrong image: no `pin_none`, and an
/// edited image compiles and (on the verify target) verifies.
fn assert_sound(done: &Done) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "pin_none\n{}", done.summary());
    if e.edited {
        assert!(e.clang_ok, "edited image does not compile\n{}", done.summary());
        assert_ne!(e.verified, Some(false), "verify rejects the edited image\n{}", done.summary());
    }
}

/// Rule 2 false negative: an operator template over a class template. Client code
/// comparing an `ErrorOr<int>` with an error enum finds `operator==` by ADL in the
/// namespace of the template `ErrorOr` ([basic.lookup.argdep]/3.2: a specialization's
/// template's namespace is associated whatever its arguments). This is the shape of
/// llvm/Support/ErrorOr.h:265. The class template stays; the operator must stay with
/// it (or the plan must refuse), not move alone.
#[test]
fn wp346_operator_template_of_class_template_stays_with_it() {
    let src = "namespace legacy {
template<class T> class ErrorOr { public: T v; };
template<class T, class E> bool operator==(const ErrorOr<T> &e, E code) { return int(code) == e.v; }
int unrelated() { return 42; }
}
";
    let got =
        converge("wp346r_erroror_op", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::ErrorOr");
    assert!(got.stays("legacy::operator=="), "{}", got.summary());
}

/// Rule 2 as the package brief states it ("a non-member operator or hidden-friend-like
/// free function whose ADL-associated class stays must stay too"): `fromJSON` is found
/// from client code by ADL on `Value` (llvm/Support/JSON.h:223/255 say so). The class
/// stays; the free function must stay with it.
#[test]
fn wp346_adl_free_function_stays_with_its_class() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
inline bool fromJSON(const Value &e, int &out) { out = e.v; return true; }
int unrelated() { return 42; }
} }
";
    let got = converge(
        "wp346r_fromjson",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::Value",
    );
    assert!(got.stays("legacy::json::fromJSON"), "{}", got.summary());
}

/// The requalifier exception of rule 1, verified: the PR's own case under the verify target.
#[test]
fn wp346_requalifiable_directive_call_verifies() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
template<class T> struct Map {
    static constexpr int grow() { using namespace impl; return (distribute)(T::size); }
};
struct S { static constexpr int size = 3; };
int use() { return Map<S>::grow(); }
int unrelated() { return 42; }
}
";
    let got = converge("wp346r_requal", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::Map");
    assert_sound(&got);
}

/// The same call bound at the definition in a non-template (kind 7), with a
/// block-scope directive under `from`: the route to a candidate the move can carry
/// is held (class `h_ent`), so the candidate stays with the staying function, and
/// the image is sound.
#[test]
fn wp346_requalifiable_plain_directive_call_is_held() {
    let src = "namespace legacy {
namespace impl { int distribute(int n) { return n + 1; } }
struct Map { static int grow() { using namespace impl; return (distribute)(3); } };
int unrelated() { return 42; }
}
int main() { return legacy::Map::grow() == 4 ? 0 : 1; }
";
    let got =
        converge("wp346r_requal_plain", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::Map");
    assert!(got.stays("legacy::impl::distribute(int)"), "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    assert_sound(&got);
}

/// A block-scope directive's route to a candidate in read-only text is not held:
/// that candidate never moves. The function that holds the directive moves, and
/// its directive's target is written toward the nominee (WP-343).
#[test]
fn wp346_block_directive_route_to_a_read_only_candidate_is_not_held() {
    let dep = "#pragma once
namespace legacy { namespace sys { namespace fs { inline int stays_fs() { return 3; } } } }
";
    let src = "#include \"dep/keep.h\"
namespace legacy {
namespace sys { int moving_sys() { return 2; } }
int g() { using namespace sys::fs; return (stays_fs)(); }
}
int user() { return legacy::g(); }
";
    let got = converge(
        "wp346r_block_read_only",
        &[("dep/keep.h", dep), ("t.cpp", src)],
        &[("t.cpp", &[])],
        "",
    );
    assert!(!got.stays("legacy::g()"), "{}", got.summary());
    assert_sound(&got);
}

/// The requalifier exception with a mixed found set: the directive brings
/// `impl::distribute(int)` and the enclosing namespace `legacy::distribute(long)`. One
/// qualified name cannot spell both when only one moves: verified or refused with pins.
#[test]
fn wp346_requalifiable_mixed_set_is_sound() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
constexpr int distribute(long n) { return 100; }
template<class T> struct Map {
    static constexpr int grow() { using namespace impl; return (distribute)(T::size); }
};
struct S { static constexpr long size = 3; };
int use() { return Map<S>::grow(); }
int unrelated() { return 42; }
}
";
    for policy in ["stay legacy::Map", "stay legacy::Map\nstay legacy::distribute", ""] {
        let got = converge("wp346r_requal_mixed", &[("t.cpp", src)], &[("t.cpp", &[])], policy);
        assert_sound(&got);
    }
}

/// Rule 1 by another route: a namespace-scope using-declaration.
#[test]
fn wp346_using_declaration_route_is_sound() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
using impl::distribute;
template<class T> struct Map { static constexpr int grow() { return distribute(T::size); } };
struct S { static constexpr int size = 3; };
int use() { return Map<S>::grow(); }
int unrelated() { return 42; }
}
";
    for policy in ["stay legacy::Map", "stay legacy::impl::distribute", ""] {
        let got = converge("wp346r_usingdecl", &[("t.cpp", src)], &[("t.cpp", &[])], policy);
        assert_sound(&got);
    }
}

/// Rule 1 through a chain of two directives (block scope, then namespace scope).
#[test]
fn wp346_directive_chain_is_sound() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
namespace a { using namespace impl; }
template<class T> struct Map {
    static constexpr int grow() { using namespace a; return distribute(T::size); }
};
struct S { static constexpr int size = 3; };
int use() { return Map<S>::grow(); }
}
namespace other { int unrelated() { return 42; } }
";
    for policy in ["stay legacy::Map", "stay legacy::impl::distribute", ""] {
        let got = converge("wp346r_chain", &[("t.cpp", src)], &[("t.cpp", &[])], policy);
        assert_sound(&got);
        if policy == "stay legacy::Map" {
            assert!(
                got.stays("legacy::impl::distribute(int)") || engine(&got).verified != Some(false),
                "{}",
                got.summary()
            );
        }
    }
}

/// A dependent range-for in a generic lambda inside a non-template function, with the
/// `!=` found through a namespace-scope directive.
#[test]
fn wp346_generic_lambda_range_for_is_sound() {
    let src = "namespace legacy { namespace impl {
struct It { int v; };
inline bool operator!=(It l, It r) { return l.v != r.v; }
} }
namespace legacy { namespace user {
using namespace impl;
inline int total() {
    auto f = [](const auto &c) { int n = 0; for (const auto &x : c) n += x; return n; };
    int a[2] = {1, 2};
    return f(a);
}
} }
namespace legacy { int unrelated() { return 42; } }
";
    for policy in ["stay legacy::user::total", "stay legacy::impl::operator!=", ""] {
        let got = converge("wp346r_lambda_rangefor", &[("t.cpp", src)], &[("t.cpp", &[])], policy);
        assert_sound(&got);
    }
}

/// A friend-first operator later redeclared at namespace scope is not hidden: it stays
/// with its staying class.
#[test]
fn wp346_friend_first_operator_stays_with_class() {
    let src = "namespace legacy { namespace json {
struct Array { int n; friend bool operator==(const Array &l, const Array &r); };
bool operator==(const Array &l, const Array &r);
inline bool operator==(const Array &l, const Array &r) { return l.n == r.n; }
int unrelated() { return 42; }
} }
";
    let got = converge(
        "wp346r_friend_first",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::Array",
    );
    assert!(got.stays("legacy::json::operator=="), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
}
