//! Review probes for WP-321 round 2. Each asserts the outcome "every TU
//! resolves as before": an external client of a retained template compiles
//! and exits the same before and after, or the edit set is not applied.

use super::{Done, case_exits, converge, engine, one, verify_target};

fn report(tag: &str, done: &Done, client: &str) -> (Option<i32>, Option<i32>) {
    let e = engine(done);
    let exits = case_exits(done, &[client]);
    eprintln!(
        "{tag}: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={:?}\n{}",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.verified,
        e.refusals,
        done.summary()
    );
    exits
}

fn assert_client_unchanged(tag: &str, done: &Done, client: &str, want: i32) {
    let e = engine(done);
    let exits = report(tag, done, client);
    if e.accepted && e.edited {
        assert_eq!(exits, (Some(want), Some(want)), "{tag}: client changed");
    }
}

const M: &str = "#include \"h.h\"\nint main() { return legacy::unrelated(); }\n";

/// F2 (r1): an operator found at definition through a using-directive.
#[test]
fn zz_review_wp321_directive_operator_candidate_separate_openings() {
    let h = "#pragma once
struct G { int n; };
namespace legacy { namespace ops { inline int operator*(G g) { return g.n; } } }
namespace legacy { namespace app { using namespace ::legacy::ops; } }
namespace legacy { namespace app { template<class T> int apply(T t) { return *t; } } }
namespace legacy { inline int unrelated() { return 0; } }
";
    let client = "#include \"h.h\"\nint main() { return legacy::app::apply(G{7}) - 7; }\n";
    let done = converge(
        "zz_review_wp321_udir_sep",
        &[("h.h", h), ("m.cpp", M), ("client.cpp", client)],
        &one("m.cpp"),
        "stay legacy::app::apply",
    );
    assert_client_unchanged("udir_sep", &done, "client.cpp", 0);
}

/// F2 (r1), single opening variant.
#[test]
fn zz_review_wp321_directive_operator_candidate() {
    let h = "#pragma once
struct G { int n; };
namespace legacy {
namespace ops { inline int operator*(G g) { return g.n; } }
namespace app {
using namespace ::legacy::ops;
template<class T> int apply(T t) { return *t; }
}
inline int unrelated() { return 0; }
}
";
    let client = "#include \"h.h\"\nint main() { return legacy::app::apply(G{7}) - 7; }\n";
    let done = converge(
        "zz_review_wp321_udir_one",
        &[("h.h", h), ("m.cpp", M), ("client.cpp", client)],
        &one("m.cpp"),
        "stay legacy::app::apply",
    );
    assert_client_unchanged("udir_one", &done, "client.cpp", 0);
}

/// Attack 1: the retained template keeps its ordinary candidate, but the
/// better ADL candidate next to the staying argument type is uninstantiated
/// in the observer. If it moves, the client silently rebinds to the
/// ordinary candidate (exit 2 instead of 1): a wrong answer unless verify
/// or a refusal stops it.
#[test]
fn zz_review_wp321_adl_rebinding_to_ordinary_candidate() {
    let h = "#pragma once
namespace legacy {
namespace arg { struct Base {}; struct K : Base {}; inline int operator*(K) { return 1; } }
namespace app {
inline int operator*(arg::Base) { return 2; }
template<class T> int apply(T t) { return *t; }
}
inline int unrelated() { return 0; }
}
";
    let client = "#include \"h.h\"\nint main() { return legacy::app::apply(legacy::arg::K{}); }\n";
    let done = converge(
        "zz_review_wp321_adl_rebind",
        &[("h.h", h), ("m.cpp", M), ("client.cpp", client)],
        &one("m.cpp"),
        "stay legacy::app::apply\nstay legacy::arg::K",
    );
    assert_client_unchanged("adl_rebind", &done, "client.cpp", 1);
    if verify_target() && engine(&done).accepted && engine(&done).edited {
        eprintln!("adl_rebind: verified={:?}", engine(&done).verified);
    }
}

/// Attack 1, reverse: the holder moves with nothing pinned; its definition
/// set candidate stays by policy. The tie must keep the holder.
#[test]
fn zz_review_wp321_class_template_member_holder() {
    let h = "#pragma once
struct G { int n; };
namespace legacy {
inline int operator*(G g) { return g.n; }
template<class T> struct W { int get(T t) const { return *t; } };
inline int unrelated() { return 0; }
}
";
    let client = "#include \"h.h\"\nint main() { return legacy::W<G>{}.get(G{7}) - 7; }\n";
    for (tag, policy, tied) in [
        ("zz_review_wp321_member_holder_w", "stay legacy::W", "legacy::operator*"),
        ("zz_review_wp321_member_holder_op", "stay legacy::operator*", "legacy::W"),
    ] {
        let done = converge(
            tag,
            &[("h.h", h), ("m.cpp", M), ("client.cpp", client)],
            &one("m.cpp"),
            policy,
        );
        assert!(done.stays(tied), "{tag}: {tied} must stay\n{}", done.summary());
        assert!(!done.stays("legacy::unrelated()"), "{tag}\n{}", done.summary());
        assert_client_unchanged(tag, &done, "client.cpp", 0);
    }
}

/// Attack 3: a dependent operator inside a generic lambda in a variable
/// template's initializer. The holder is the variable template.
#[test]
fn zz_review_wp321_variable_template_lambda_holder() {
    let h = "#pragma once
struct G { int n; };
namespace legacy {
inline int operator*(G g) { return g.n; }
template<class T> inline auto deref = [](T t) { return *t; };
inline int unrelated() { return 0; }
}
";
    let client = "#include \"h.h\"\nint main() { return legacy::deref<G>(G{7}) - 7; }\n";
    let done = converge(
        "zz_review_wp321_vt_lambda",
        &[("h.h", h), ("m.cpp", M), ("client.cpp", client)],
        &one("m.cpp"),
        "stay legacy::deref",
    );
    assert!(done.stays("legacy::operator*"), "{}", done.summary());
    assert_client_unchanged("vt_lambda", &done, "client.cpp", 0);
}

/// Attack 3: compound assignment and unary operators found at definition.
#[test]
fn zz_review_wp321_compound_and_increment() {
    let h = "#pragma once
struct G { int n; };
namespace legacy {
inline G &operator+=(G &a, int b) { a.n += b; return a; }
inline G &operator++(G &a) { ++a.n; return a; }
template<class T> int bump(T t) { t += 5; ++t; return t.n; }
inline int unrelated() { return 0; }
}
";
    let client = "#include \"h.h\"\nint main() { return legacy::bump(G{1}) - 7; }\n";
    let done = converge(
        "zz_review_wp321_compound",
        &[("h.h", h), ("m.cpp", M), ("client.cpp", client)],
        &one("m.cpp"),
        "stay legacy::bump",
    );
    assert!(done.stays("legacy::operator+="), "{}", done.summary());
    assert!(done.stays("legacy::operator++"), "{}", done.summary());
    assert_client_unchanged("compound", &done, "client.cpp", 0);
}

/// Kiln-record check: under C++17 there are no rewritten candidates, so a
/// dependent `!=` has no definition-time `operator==` candidate to tie.
/// (LLVM is built with -std=c++17; head ties `template<auto Align> alignTo`,
/// whose only operator is `Align != 0u`, to `operator==(StringRef, StringRef)`.)
#[test]
fn zz_review_wp321_cxx17_not_equal_has_no_rewritten_candidate() {
    let source = "
namespace legacy {
struct Num { int n; };
inline bool operator==(Num a, Num b) { return a.n == b.n; }
template<class T> bool differ(T a, T b) { return a != b; }
template<auto A> int nonzero() { static_assert(A != 0u, \"\"); return 0; }
inline int unrelated() { return 0; }
}
int main() { return legacy::nonzero<1u>() + legacy::unrelated(); }
";
    let done = super::converge_std(
        "zz_review_wp321_cxx17_ne",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::Num\nstay legacy::operator==",
        "c++17",
    );
    eprintln!("cxx17_ne:\n{}", done.summary());
    assert!(
        !done.stays("legacy::differ"),
        "C++17 != has no rewritten == candidate\n{}",
        done.summary()
    );
    assert!(
        !done.stays("legacy::nonzero"),
        "C++17 != has no rewritten == candidate\n{}",
        done.summary()
    );
}
