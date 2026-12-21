//! Review probes, round 2: default-argument uses the round-1 probes did not
//! reach, and the first-declaration read. Each `not_accepted` shape changes
//! what clang's program calls (ADL finds the renamed `::fresh(int)` in the
//! post-image), so verify must not accept it.
use super::default_arguments::rename;
use super::{Status, VerdictKind, kind};

const BASE: &str = "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept { return b; }
  template<> long f<A>(A, long b) noexcept { return b; }
}";

fn report(name: &str, source: &str) -> (Status, Option<VerdictKind>, bool) {
    let v = rename(name, source, source);
    let k = v.verdict.as_ref().map(|_| kind(&v));
    let tier = v.by_outcome.is_some();
    eprintln!(
        "PROBE {name}: status {:?} errors {} kind {k:?} by_outcome {tier} causes {:?}",
        v.outcome.status, v.outcome.errors, v.causes
    );
    if let Some(verdict) = &v.verdict {
        for f in &verdict.findings {
            eprintln!("PROBE {name}:   {:?} {} same={}", f.kind, f.name, f.pre == f.post);
        }
    }
    (v.outcome.status, k, tier)
}

fn not_accepted(name: &str, source: &str) {
    let (status, k, tier) = report(name, source);
    assert!(
        status != Status::Ok || (k == Some(VerdictKind::Mismatch) && !tier),
        "{name}: accepted ({status:?}, {k:?}, by_outcome {tier}); clang gives a different program"
    );
}

#[test]
fn zz_wp486r2_nondependent_call_in_instantiated_template() {
    not_accepted(
        "nondep-inst",
        &format!("{BASE}\ntemplate<class U> long g(U) {{ return M::f(A{{}}); }}\nlong use() {{ return g(1); }}"),
    );
}

#[test]
fn zz_wp486r2_nondependent_call_in_uninstantiated_template() {
    // Report only: g is never instantiated, so no program difference.
    let _ = report(
        "nondep-uninst",
        &format!("{BASE}\ntemplate<class U> long g(U) {{ return M::f(A{{}}); }}"),
    );
}

#[test]
fn zz_wp486r2_dependent_call_in_instantiated_template() {
    not_accepted(
        "dep-inst",
        &format!("{BASE}\ntemplate<class U> long g(U) {{ return M::f(U{{}}); }}\nlong use() {{ return g(A{{}}); }}"),
    );
}

#[test]
fn zz_wp486r2_use_inside_another_functions_default() {
    not_accepted(
        "in-default-used",
        &format!("{BASE}\nlong h(long x = M::f(A{{}})) {{ return x; }}\nlong use() {{ return h(); }}"),
    );
}

#[test]
fn zz_wp486r2_use_inside_another_functions_default_uncalled() {
    let _ = report(
        "in-default-uncalled",
        &format!("{BASE}\nlong h(long x = M::f(A{{}})) {{ return x; }}"),
    );
}

#[test]
fn zz_wp486r2_called_lambda_body() {
    not_accepted(
        "lambda-body",
        &format!("{BASE}\nlong use() {{ auto l = [] {{ return M::f(A{{}}); }}; return l(); }}"),
    );
}

#[test]
fn zz_wp486r2_using_declaration_call() {
    not_accepted("using-decl", &format!("{BASE}\nusing M::f;\nlong use() {{ return f(A{{}}); }}"));
}

#[test]
fn zz_wp486r2_split_specialisation_use_after_definition() {
    not_accepted(
        "split-after-def",
        "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept { return b; }
  template<> long f<A>(A, long b) noexcept;
}
template<> long M::f<A>(A, long b) noexcept { return b; }
long use() { return M::f(A{}); }",
    );
}

#[test]
fn zz_wp486r2_three_declarations_use_after_second() {
    not_accepted(
        "three-decls",
        "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept { return b; }
  template<> long f<A>(A, long b) noexcept;
  template<> long f<A>(A, long b) noexcept;
}
long use() { return M::f(A{}); }
template<> long M::f<A>(A, long b) noexcept { return b; }",
    );
}

#[test]
fn zz_wp486r2_member_of_class_template_specialised() {
    not_accepted(
        "member-spec-used",
        "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> struct S { long f(T, long b = fresh(T{})) noexcept { return b; } };
  template<> long S<A>::f(A, long b) noexcept { return b; }
}
long use() { return M::S<A>{}.f(A{}); }",
    );
}

#[test]
fn zz_wp486r2_member_template_specialised() {
    not_accepted(
        "member-template-spec-used",
        "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  struct S { template<class T> long f(T, long b = fresh(T{})) noexcept { return b; } };
  template<> long S::f<A>(A, long b) noexcept { return b; }
}
long use() { return M::S{}.f(A{}); }",
    );
}

#[test]
fn zz_wp486r2_friend_redeclaration_then_use() {
    not_accepted(
        "friend-used",
        "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long b = fresh(T{})) noexcept { return b; }
  template<> long f<A>(A, long b) noexcept;
  struct F { friend long f<A>(A, long) noexcept; };
  template<> long f<A>(A, long b) noexcept { return b; }
}
long use() { return M::f(A{}); }",
    );
}

#[test]
fn zz_wp486r2_two_pending_one_used() {
    not_accepted(
        "two-pending-b-used",
        "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  template<class T> long f(T, long a = 7, long b = fresh(T{})) noexcept { return a + b; }
  template<> long f<A>(A, long a, long b) noexcept { return a + b; }
}
long use() { return M::f(A{}, 1L); }",
    );
}

#[test]
fn zz_wp486r2_namespace_generic_lambda_adl_default_used() {
    not_accepted(
        "glambda-ns",
        "struct A { operator int() const noexcept { return 0; } };
namespace M {
  long fresh(long) noexcept;
  inline auto g = [](auto x, long b = fresh(decltype(x){})) noexcept { return b; };
}
long use() { return M::g(A{}); }",
    );
}

#[test]
fn zz_wp486r2_block_generic_lambda_adl_default_used() {
    not_accepted(
        "glambda-block",
        "struct A { operator int() const noexcept { return 0; } };
namespace M { long fresh(long) noexcept; }
long use() { using M::fresh; auto g = [](auto x, long b = fresh(decltype(x){})) noexcept { return b; }; return g(A{}); }",
    );
}

#[test]
fn zz_wp486r2_discarded_constexpr_if_in_non_template() {
    // Report only: a discarded statement outside a template is still checked.
    let _ = report(
        "discarded",
        &format!("{BASE}\nlong use() {{ if constexpr (false) {{ return M::f(A{{}}); }} return 0; }}"),
    );
}

#[test]
fn zz_wp486r2_unused_controls() {
    // Controls: nothing uses the default, so no program difference.
    let _ = report("ctrl-unused", BASE);
    let _ = report("ctrl-address", &format!("{BASE}\nauto p = &M::f<A>;"));
    let _ = report("ctrl-explicit-arg", &format!("{BASE}\nlong use() {{ return M::f(A{{}}, 2L); }}"));
}
