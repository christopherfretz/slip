//! Review probes, round 1, for WP-356 (the bringers of a non-member function's
//! `h_op` row from Kiln's associated entities; defaulted parameters are not
//! bringers). Each test states the behaviour the rule should have; a failing one
//! is a finding.

use super::{Done, Fixture, converge, engine};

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

fn plan(tag: &str, src: &str, policy: &str) -> Done {
    let got = converge(tag, &[("t.cpp", src)], &[("t.cpp", &[])], policy);
    assert_sound(&got);
    got
}

/// [dcl.fct.default]/4 through a chain of declarations: the first gives `n` its
/// default, the second gives `p` one and inherits `n`'s. After the second, a call
/// `fromJSON(v)` passes only `Value`, so `Path` is not a bringer: with `Path` and
/// the function staying, `Value` stays too.
#[test]
fn zz_r356_inherited_default_chain_is_not_a_bringer() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
struct Path { int p = 0; };
bool fromJSON(const Value &e, Path p, int n = 0);
inline bool fromJSON(const Value &e, Path p = Path{}, int n) { return e.v + p.p + n > 0; }
int unrelated() { return 42; }
} }
";
    let got =
        plan("zz_r356_default_chain", src, "stay legacy::json::Path\nstay legacy::json::fromJSON");
    assert!(got.stays("legacy::json::Value"), "{}", got.summary());
}

/// [basic.lookup.argdep]/3: a namespace adds its inline namespaces. The class
/// template is in `legacy`, the operator in the inline `legacy::v1`; `Box<T>`
/// brings it.
#[test]
fn zz_r356_operator_in_inline_child_of_class_template_namespace_stays() {
    let src = "namespace legacy {
template<class T> struct Box { T v; };
inline namespace v1 { template<class T> bool operator==(const Box<T> &l, int r) { return l.v == r; } }
int unrelated() { return 42; }
}
";
    let got = plan("zz_r356_inline_child", src, "stay legacy::Box");
    assert!(got.stays("legacy::operator=="), "{}", got.summary());
}

/// An alias template of the function's namespace that names a class template of
/// another namespace associates only that other namespace: it is not a bringer.
/// `Value` alone brings `cmp`: with the alias and `cmp` staying, `Value` stays.
#[test]
fn zz_r356_alias_to_another_namespace_is_not_a_bringer() {
    let src = "namespace other { template<class T> struct W { T v; }; }
namespace legacy {
struct Value { int v; };
template<class T> using OW = other::W<T>;
template<class T> bool cmp(const OW<T> &l, const Value &r) { return l.v == r.v; }
int unrelated() { return 42; }
}
";
    let got = plan("zz_r356_alias_other", src, "stay legacy::cmp");
    assert!(got.stays("legacy::Value"), "{}", got.summary());
}

/// A visible explicit specialization makes `Outer<int>::Inner` a class of another
/// namespace, so `typename Outer<T>::Inner` does not associate `legacy` in every
/// specialization and `Outer` is not a guaranteed bringer. `Value` alone brings
/// `fromJSON`: with `Outer` and the function staying, `Value` stays.
#[test]
fn zz_r356_specialized_member_type_is_not_a_bringer() {
    let src = "namespace other { struct X { int v; }; }
namespace legacy {
struct Value { int v; };
template<class T> struct Outer { struct Inner { T v; }; };
template<> struct Outer<int> { using Inner = other::X; };
template<class T> bool fromJSON(const Value &e, const typename Outer<T>::Inner &i) { return e.v == i.v; }
int unrelated() { return 42; }
}
";
    let got = plan("zz_r356_spec_member", src, "stay legacy::Outer\nstay legacy::fromJSON");
    assert!(got.stays("legacy::Value"), "{}", got.summary());
}

/// The same with a partial specialization that redefines `Inner` as an alias.
#[test]
fn zz_r356_partially_specialized_member_type_is_not_a_bringer() {
    let src = "namespace other { struct X { int v; }; }
namespace legacy {
struct Value { int v; };
template<class T> struct Outer { struct Inner { int v; }; };
template<class T> struct Outer<T *> { using Inner = other::X; };
template<class T> bool fromJSON(const Value &e, const typename Outer<T>::Inner &i) { return e.v == i.v; }
int unrelated() { return 42; }
}
";
    let got = plan("zz_r356_pspec_member", src, "stay legacy::Outer\nstay legacy::fromJSON");
    assert!(got.stays("legacy::Value"), "{}", got.summary());
}

/// A function with more than 254 parameters and no parameter of any class or
/// enumeration associates no namespace: it can have no `h_op` row whatever its
/// minimum argument count, so the missing count is not a reason to refuse.
#[test]
fn zz_r356_wide_function_without_bringers_does_not_refuse() {
    let params: Vec<String> = (0..256).map(|i| format!("int p{i}")).collect();
    let src = format!(
        "namespace legacy {{\nstruct Value {{ int v; }};\n\
         inline int wide({}) {{ return p0; }}\n\
         int unrelated() {{ return 42; }}\n}}\n",
        params.join(", ")
    );
    if let Err((_tree, _scratch, err)) =
        Fixture::try_build("zz_r356_wide_plain", &[("t.cpp", &src)], &[("t.cpp", &[])])
    {
        panic!("a function with no bringer refused: {err}");
    }
}

/// A call finds `only` in `legacy` by argument-dependent lookup only when it passes
/// at least one pack element, and every element is a `Box` specialization, so
/// `Box` brings every such call (the reasoning WP-356 applies to the first
/// defaulted parameter). With `Box` staying, `only` should stay with it, or the
/// plan should refuse; moving it alone breaks a client's `only(b)`.
#[test]
fn zz_r356_pack_only_tie_holds_or_refuses() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class... Ts> int only(const Box<Ts> &...bs) { return int(sizeof...(bs)); }
int unrelated() { return 42; }
} }
";
    let got = plan("zz_r356_pack_only", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::only"), "{}", got.summary());
}
