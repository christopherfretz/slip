//! Review-316 probes (not for landing as-is): end-to-end WA hunt over WP-316's
//! definition-time ordinary candidate rule. Each case is converged by the
//! engine, its image built by Clang 19 pre and post and run, and (verify
//! target) checked by `slip verify`. A case fails only on a wrong answer: an
//! image verify accepts whose build fails or whose exit differs from the pre
//! image's.

use super::*;

fn zz_judge(tag: &str, files: &[(&str, &str)], policy: &str) -> Done {
    let obs: Vec<(&str, &[&str])> = vec![("m.cpp", &[][..])];
    let done = converge(tag, files, &obs, policy);
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let others: Vec<String> = files
        .iter()
        .filter(|(rel, _)| *rel != "m.cpp")
        .map(|(rel, _)| format!("--- {rel}\n{}", engine_text(&done, rel)))
        .collect();
    let (pre, post) = case_exits(&done, &["m.cpp"]);
    let verified = e.verified;
    let rejection =
        e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| format!("{o:?}"));
    eprintln!(
        "ZZ316 {tag}: accepted={} edited={} clang_ok={} verified={verified:?} pre={pre:?} post={post:?}\n  refusals={:?}\n  verify={rejection:?}\n{}\n--- image m.cpp\n{image}\n{}\n---",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.refusals,
        done.summary(),
        others.join("\n")
    );
    assert!(pre.is_some(), "{tag}: pre image does not build");
    if e.edited && verified == Some(true) {
        assert!(e.clang_ok, "WA {tag}: verify accepts an image clang rejects\n{image}");
        assert_eq!(post, pre, "WA {tag}: verify accepts an image that exits differently\n{image}");
    }
    done
}

/// Q1a: the SwapByteOrder shape. The enum overload is pinned by policy; the
/// scalar overloads and the dependent caller must stay with it.
#[test]
fn zz316_swap_enum_pinned() {
    let src = r"
namespace legacy { namespace sys {
enum class Code { A = 7 };
inline int swapped(int v) { return v + 1; }
inline long swapped(long v) { return v + 2; }
template<class T> T swapped(T v, decltype(T::A) * = nullptr) { return v; }
template<class T> T swap(T v) { return swapped(v); }
} }
int main() {
    int r = legacy::sys::swap(1) + int(legacy::sys::swap(1L));
    return r == 5 && legacy::sys::swap(legacy::sys::Code::A) == legacy::sys::Code::A ? 0 : 1;
}
";
    zz_judge("zz316_swap_enum_pinned", &[("m.cpp", src)], "stay legacy::sys::Code");
}

/// Q1a': one scalar overload pinned by signature; the other overload, the
/// caller and nothing else follow.
#[test]
fn zz316_swap_one_overload_pinned() {
    let src = r"
namespace legacy { namespace sys {
inline int swapped(int v) { return v + 1; }
inline long swapped(long v) { return v + 20; }
template<class T> T swap(T v) { return swapped(v); }
} }
int main() { return legacy::sys::swap(1) + int(legacy::sys::swap(short(1))) == 4 ? 0 : 1; }
";
    zz_judge("zz316_swap_one_overload_pinned", &[("m.cpp", src)], "stay legacy::sys::swapped(long)");
}

/// Q1b: a candidate reached through a using-declaration in the holder's
/// namespace; the target of the using-declaration is pinned.
#[test]
fn zz316_using_declaration_candidate() {
    let src = r"
namespace legacy {
namespace impl { inline int f(int) { return 1; } }
namespace api {
using impl::f;
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
}
}
int main() { return legacy::api::g(1) == 1 && legacy::api::g(1L) == 2 ? 0 : 1; }
";
    zz_judge("zz316_using_declaration_candidate", &[("m.cpp", src)], "stay legacy::impl::f");
}

/// Q1b': the holder is pinned; the using-declaration (no direct route) and
/// the direct overload must stay visible from it.
#[test]
fn zz316_using_declaration_holder_pinned() {
    let src = r"
namespace legacy {
namespace impl { inline int f(int) { return 1; } }
namespace api {
using impl::f;
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
}
}
int main() { return legacy::api::g(1) == 1 && legacy::api::g(1L) == 2 ? 0 : 1; }
";
    zz_judge("zz316_using_declaration_holder_pinned", &[("m.cpp", src)], "stay legacy::api::g");
}

/// Q1b'': the using-declaration's target lives in a read-only dependency.
#[test]
fn zz316_using_declaration_from_dependency() {
    let dep = "namespace legacy { namespace impl { inline int f(int) { return 1; } } }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy { namespace api {
using impl::f;
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
} }
int main() { return legacy::api::g(1) == 1 && legacy::api::g(1L) == 2 ? 0 : 1; }
"#;
    zz_judge("zz316_using_declaration_from_dependency", &[("m.cpp", src), ("dep/old.h", dep)], "");
}

/// Q1c: a function template and a non-template in one set, the template pinned.
#[test]
fn zz316_template_and_nontemplate() {
    let src = r"
namespace legacy {
inline int h(int) { return 1; }
template<class T> int h(T *) { return 2; }
template<class T> int call(T t) { return h(t); }
}
int main() { int x = 0; return legacy::call(1) == 1 && legacy::call(&x) == 2 ? 0 : 1; }
";
    zz_judge("zz316_template_and_nontemplate", &[("m.cpp", src)], "stay legacy::h");
}

/// Q1c': as above with the non-template pinned by signature.
#[test]
fn zz316_template_and_nontemplate_plain_pinned() {
    let src = r"
namespace legacy {
inline int h(int) { return 1; }
template<class T> int h(T) { return 2; }
template<class T> int call(T t) { return h(t); }
}
int main() { return legacy::call(1) == 1 && legacy::call(1L) == 2 ? 0 : 1; }
";
    zz_judge("zz316_template_and_nontemplate_plain_pinned", &[("m.cpp", src)], "stay legacy::h(int)");
}

/// Q1d: ADL would find a moved candidate anyway (the argument's class moves);
/// a staying overload pins the set.
#[test]
fn zz316_adl_finds_moved_candidate() {
    let src = r"
namespace legacy {
struct S { int n; };
inline int f(S s) { return s.n; }
inline int f(int v) { return v + 100; }
template<class T> int g(T t) { return f(t); }
}
int main() { return legacy::g(legacy::S{3}) == 3 && legacy::g(1) == 101 ? 0 : 1; }
";
    zz_judge("zz316_adl_finds_moved_candidate", &[("m.cpp", src)], "stay legacy::f(int)");
}

/// Q1e: the call is in a class template member defined out of line.
#[test]
fn zz316_out_of_line_member() {
    let src = r"
namespace legacy {
inline int h(int) { return 1; }
inline int h(long) { return 2; }
template<class T> struct C { int m(T); };
template<class T> int C<T>::m(T t) { return h(t); }
}
int main() { return legacy::C<int>().m(1) == 1 && legacy::C<long>().m(1L) == 2 ? 0 : 1; }
";
    zz_judge("zz316_out_of_line_member", &[("m.cpp", src)], "stay legacy::h(long)");
}

/// Q1e': the out-of-line member's class is pinned.
#[test]
fn zz316_out_of_line_member_class_pinned() {
    let src = r"
namespace legacy {
inline int h(int) { return 1; }
inline int h(long) { return 2; }
template<class T> struct C { int m(T); };
template<class T> int C<T>::m(T t) { return h(t); }
}
int main() { return legacy::C<int>().m(1) == 1 && legacy::C<long>().m(1L) == 2 ? 0 : 1; }
";
    zz_judge("zz316_out_of_line_member_class_pinned", &[("m.cpp", src)], "stay legacy::C");
}

/// Q1f: the holder is owned and moves; one candidate is declared in a
/// read-only dependency header and stays.
#[test]
fn zz316_candidate_in_dependency() {
    let dep = "namespace legacy { inline int f(int) { return 1; } }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy {
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? 0 : 1; }
"#;
    zz_judge("zz316_candidate_in_dependency", &[("m.cpp", src), ("dep/old.h", dep)], "");
}

/// Q1f': the sole candidate is in the dependency.
#[test]
fn zz316_sole_candidate_in_dependency() {
    let dep = "namespace legacy { inline int f(int v) { return v + 6; } }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy { template<class T> int g(T t) { return f(t); } }
int main() { return legacy::g(1) == 7 ? 0 : 1; }
"#;
    zz_judge("zz316_sole_candidate_in_dependency", &[("m.cpp", src), ("dep/old.h", dep)], "");
}

/// Q1g (my own): a dependent OPERATOR whose definition-time candidate is
/// pinned. Kiln records the set (role Operator); without it the instantiation
/// falls back to the built-in `+` on the promoted enum: a silent meaning change.
#[test]
fn zz316_dependent_operator_candidate_pinned() {
    let src = r"
namespace other { enum E { e1 = 1 }; }
namespace legacy {
inline int operator+(other::E, int) { return 40; }
template<class T> int g(T t) { return t + 1; }
}
int main() { return legacy::g(other::e1) == 40 ? 0 : 1; }
";
    zz_judge("zz316_dependent_operator_candidate_pinned", &[("m.cpp", src)], "stay legacy::operator+");
}

/// Q1g': the same with the holder pinned and the operator free to move.
#[test]
fn zz316_dependent_operator_holder_pinned() {
    let src = r"
namespace other { enum E { e1 = 1 }; }
namespace legacy {
inline int operator+(other::E, int) { return 40; }
template<class T> int g(T t) { return t + 1; }
}
int main() { return legacy::g(other::e1) == 40 ? 0 : 1; }
";
    zz_judge("zz316_dependent_operator_holder_pinned", &[("m.cpp", src)], "stay legacy::g");
}

/// Q1h: a candidate reached through a using-directive, its namespace pinned.
#[test]
fn zz316_using_directive_candidate() {
    let src = r"
namespace legacy {
namespace impl { inline int f(int) { return 1; } }
using namespace impl;
namespace api {
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
}
}
int main() { return legacy::api::g(1) == 2 ? 0 : 1; }
";
    zz_judge("zz316_using_directive_candidate", &[("m.cpp", src)], "stay legacy::impl::f");
}

/// Q1i: a three-link chain of distinct holders pinned at the far end.
#[test]
fn zz316_chain_fixed_point() {
    let src = r"
namespace legacy {
namespace a { template<class T> int w(T) { return 1; } }
namespace b { using legacy::a::w; }
inline int w(long) { return 5; }
template<class T> int r(T t) { return w(t); }
namespace c { template<class T> int q(T t) { return r(t) + 1; } }
template<class T> int p(T t) { return c::q(t); }
}
int main() { return legacy::p(1L) == 6 ? 0 : 1; }
";
    zz_judge("zz316_chain_fixed_point", &[("m.cpp", src)], "stay legacy::w(long)");
}

/// Q2: a non-dependent unqualified call and a qualified dependent call must not
/// propagate: pinning `f(long)` keeps neither `g` nor `k` nor `f(int)`.
#[test]
fn zz316_no_propagation_nondependent_or_qualified() {
    let src = r"
namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
inline int g() { return f(1); }
template<class T> int k(T t) { return legacy::f(t); }
}
int main() { return legacy::g() == 1 && legacy::k(1) == 1 && legacy::k(1L) == 2 ? 0 : 1; }
";
    let done = zz_judge("zz316_no_propagation", &[("m.cpp", src)], "stay legacy::f(long)");
    for n in ["legacy::g", "legacy::k", "legacy::f(int)"] {
        eprintln!("ZZ316 no_propagation {n}: {:?}", done.reasons(n));
    }
}

/// Q1b''': the using-declaration itself is in a read-only dependency (it stays in
/// `legacy`); the owned holder and a direct overload would move. The shadow has
/// no direct route, so kind 35 skips it.
#[test]
fn zz316_using_declaration_in_dependency() {
    let dep = "namespace legacy { namespace impl { inline int f(int) { return 1; } } using impl::f; }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy {
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? legacy::unrelated() : 1; }
"#;
    zz_judge("zz316_using_declaration_in_dependency", &[("m.cpp", src), ("dep/old.h", dep)], "");
}

/// Q1b'''': as above, the only candidate reached through the dependency's
/// using-declaration, and the template never instantiated in the observer
/// (no per-specialization row): only the definition-time set knows.
#[test]
fn zz316_using_declaration_in_dependency_uninstantiated() {
    let dep = "namespace legacy { namespace impl { inline int f(int) { return 1; } } using impl::f; }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy {
template<class T> int g(T t) { return f(t); }
inline int unrelated() { return 0; }
}
template<class T> int h(T t) { return legacy::g(t); }
int main() { return legacy::unrelated(); }
"#;
    zz_judge(
        "zz316_using_declaration_in_dependency_uninstantiated",
        &[("m.cpp", src), ("dep/old.h", dep)],
        "",
    );
}

/// Q1h': a candidate reached through a using-directive in the holder's own
/// namespace, its namespace pinned; another direct overload.
#[test]
fn zz316_using_directive_candidate_in_set() {
    let src = r"
namespace legacy {
namespace impl { inline int f(int) { return 1; } }
using namespace impl;
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? legacy::unrelated() : 1; }
";
    zz_judge("zz316_using_directive_candidate_in_set", &[("m.cpp", src)], "stay legacy::impl::f");
}

/// Q1h'': the directive and its namespace in a read-only dependency.
#[test]
fn zz316_using_directive_in_dependency() {
    let dep = "namespace legacy { namespace impl { inline int f(int) { return 1; } } using namespace impl; }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy {
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? legacy::unrelated() : 1; }
"#;
    zz_judge("zz316_using_directive_in_dependency", &[("m.cpp", src), ("dep/old.h", dep)], "");
}

/// Q1 extra: candidates in the enclosing namespace, holder nested, one pinned;
/// an unrelated mover forces an edit.
#[test]
fn zz316_enclosing_candidates_split() {
    let src = r"
namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
namespace x { template<class T> int g(T t) { return f(t); } }
inline int unrelated() { return 0; }
}
int main() { return legacy::x::g(1) == 1 && legacy::x::g(1L) == 2 ? legacy::unrelated() : 1; }
";
    zz_judge("zz316_enclosing_candidates_split", &[("m.cpp", src)], "stay legacy::f(long)");
}

/// Q1c'': template and non-template, an unrelated mover forces an edit.
#[test]
fn zz316_template_and_nontemplate_edited() {
    let src = r"
namespace legacy {
inline int h(int) { return 1; }
template<class T> int h(T) { return 2; }
template<class T> int call(T t) { return h(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::call(1) == 1 && legacy::call(1L) == 2 ? legacy::unrelated() : 1; }
";
    zz_judge("zz316_template_and_nontemplate_edited", &[("m.cpp", src)], "stay legacy::h(int)");
}

/// Q1e'': out-of-line member, an unrelated mover forces an edit.
#[test]
fn zz316_out_of_line_member_edited() {
    let src = r"
namespace legacy {
inline int h(int) { return 1; }
inline int h(long) { return 2; }
template<class T> struct C { int m(T); };
template<class T> int C<T>::m(T t) { return h(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::C<int>().m(1) == 1 && legacy::C<long>().m(1L) == 2 ? legacy::unrelated() : 1; }
";
    zz_judge("zz316_out_of_line_member_edited", &[("m.cpp", src)], "stay legacy::h(long)");
}

/// Q1e''': the out-of-line member definition is in a different namespace block
/// (a later reopening) from its class.
#[test]
fn zz316_out_of_line_member_other_block() {
    let src = r"
namespace legacy {
inline int h(int) { return 1; }
template<class T> struct C { int m(T); };
}
namespace legacy {
inline int h(long) { return 2; }
template<class T> int C<T>::m(T t) { return h(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::C<int>().m(1) == 1 && legacy::C<long>().m(1L) == 2 ? legacy::unrelated() : 1; }
";
    zz_judge("zz316_out_of_line_member_other_block", &[("m.cpp", src)], "stay legacy::h(int)");
}

/// Q1a'': the SwapByteOrder shape with the scalar overloads in a read-only
/// dependency and the enum wrapper owned.
#[test]
fn zz316_swap_scalars_in_dependency() {
    let dep = "namespace legacy { namespace sys { inline int swapped(int v) { return v + 1; } inline long swapped(long v) { return v + 2; } } }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy { namespace sys {
enum class Code { A = 7 };
template<class T> T swapped(T v, decltype(T::A) * = nullptr) { return v; }
template<class T> T swap(T v) { return swapped(v); }
inline int unrelated() { return 0; }
} }
int main() {
    int r = legacy::sys::swap(1) + int(legacy::sys::swap(1L));
    return r == 5 && legacy::sys::swap(legacy::sys::Code::A) == legacy::sys::Code::A ? legacy::sys::unrelated() : 1;
}
"#;
    zz_judge("zz316_swap_scalars_in_dependency", &[("m.cpp", src), ("dep/old.h", dep)], "");
}

/// Q1 extra: a parenthesized dependent call `(f)(t)` (no ADL; closed set).
#[test]
fn zz316_parenthesized_call_split() {
    let src = r"
namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
template<class T> int g(T t) { return (f)(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? legacy::unrelated() : 1; }
";
    zz_judge("zz316_parenthesized_call_split", &[("m.cpp", src)], "stay legacy::f(long)");
}

/// Q2: the YAMLTraits `IO` shape. Clang's definition-time set of `yamlize` in
/// the in-class member template body is EMPTY (declared after the class).
/// Any S6 stay of `IO` from this call is an over-pin.
#[test]
fn zz316_yaml_io_member_set_is_empty() {
    let src = r"
namespace legacy { namespace yaml {
struct EmptyContext {};
class IO {
public:
  template <typename T> void process(T &Val) { EmptyContext Ctx; yamlize(*this, Val, true, Ctx); }
};
template <typename T> void yamlize(IO &, T &Val, bool, EmptyContext &) { Val += 1; }
inline int unrelated() { return 0; }
} }
int main() { return legacy::yaml::unrelated(); }
";
    let done = zz_judge("zz316_yaml_io_member_set_is_empty", &[("m.cpp", src)], "stay legacy::yaml::yamlize");
    eprintln!("ZZ316 yaml IO reasons: {:?}", done.reasons("legacy::yaml::IO"));
}

/// Q2': as above, with an earlier declaration of `yamlize` before `IO` so the
/// definition-time set is real.
#[test]
fn zz316_yaml_io_member_set_declared_before() {
    let src = r"
namespace legacy { namespace yaml {
struct EmptyContext {};
class IO;
template <typename T> void yamlize(IO &, T &Val, bool, EmptyContext &);
class IO {
public:
  template <typename T> void process(T &Val) { EmptyContext Ctx; yamlize(*this, Val, true, Ctx); }
};
template <typename T> void yamlize(IO &, T &Val, bool, EmptyContext &) { Val += 1; }
inline int unrelated() { return 0; }
} }
int main() { return legacy::yaml::unrelated(); }
";
    let done = zz_judge("zz316_yaml_io_member_set_declared_before", &[("m.cpp", src)], "stay legacy::yaml::yamlize");
    eprintln!("ZZ316 yaml IO reasons (declared before): {:?}", done.reasons("legacy::yaml::IO"));
}

/// Q2 guard (kills M2): a non-dependent unqualified call does not propagate.
#[test]
fn zz316_guard_nondependent_call_does_not_propagate() {
    let src = r"
namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
inline int g() { return f(1); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g() == 1 ? legacy::unrelated() : 1; }
";
    let done = zz_judge("zz316_guard_nondependent", &[("m.cpp", src)], "stay legacy::f(int)");
    assert!(!done.stays("legacy::g"), "non-dependent call propagated\n{}", done.summary());
    assert!(!done.stays("legacy::f(long)"), "non-dependent call propagated\n{}", done.summary());
}

/// Q2 guard (kills M4): a qualified dependent call does not propagate (its split
/// set is the existing `found_split` refusal's business).
#[test]
fn zz316_guard_qualified_dependent_call_does_not_propagate() {
    let src = r"
namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
template<class T> int k(T t) { return legacy::f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::k(1) == 1 ? legacy::unrelated() : 1; }
";
    let obs: Vec<(&str, &[&str])> = vec![("m.cpp", &[][..])];
    let done = converge("zz316_guard_qualified", &[("m.cpp", src)], &obs, "stay legacy::f(long)");
    eprintln!("ZZ316 guard_qualified\n{}", done.summary());
    assert!(!done.stays("legacy::k"), "qualified call propagated\n{}", done.summary());
    assert!(!done.stays("legacy::f(int)"), "qualified call propagated\n{}", done.summary());
}

const ZZ_RBEGIN: &str = r"
#include <utility>
#include <type_traits>
namespace legacy {
namespace detail {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = std::false_type; };
template <template <class...> class Op, class... Args> struct detector<std::void_t<Op<Args...>>, Op, Args...> { using value_t = std::true_type; };
}
template <template <class...> class Op, class... Args>
using is_detected = typename detail::detector<void, Op, Args...>::value_t;
template <class R> auto adl_rbegin(R &r) -> decltype(r.rbegin()) { return r.rbegin(); }
template <class R> auto adl_end(R &r) -> decltype(r.end()) { return r.end(); }
namespace detail {
template <typename Range>
using check_has_free_function_rbegin = decltype(adl_rbegin(std::declval<Range &>()));
template <typename Range>
static constexpr bool HasFreeFunctionRBegin = is_detected<check_has_free_function_rbegin, Range>::value;
}
template <typename C> int reverse(C &&c) {
  if constexpr (detail::HasFreeFunctionRBegin<C>) return *adl_rbegin(c);
  else return *(adl_end(c) - 1);
}
inline int unrelated() { return 0; }
}
struct V { int a[2] = {3, 4}; const int *end() const { return a + 2; } };
struct W { int a[2] = {5, 6}; const int *rbegin() const { return a; } };
int main() { V v; W w; return legacy::reverse(v) == 4 && legacy::reverse(w) == 5 ? legacy::unrelated() : 1; }
";

/// gpt's round-3 `h_violation: broken basis (RQ-1)` shape (VirtualFileSystem.cpp,
/// `llvm::detail::HasFreeFunctionRBegin`, π move / σ stay): pin `adl_rbegin`.
#[test]
fn zz316_rbegin_pin_candidate() {
    zz_judge("zz316_rbegin_pin_candidate", &[("m.cpp", ZZ_RBEGIN)], "stay legacy::adl_rbegin");
}

/// The same with the alias-template holder's user `reverse` pinned.
#[test]
fn zz316_rbegin_pin_reverse() {
    zz_judge("zz316_rbegin_pin_reverse", &[("m.cpp", ZZ_RBEGIN)], "stay legacy::reverse");
}

/// The same with the alias template pinned.
#[test]
fn zz316_rbegin_pin_alias() {
    zz_judge(
        "zz316_rbegin_pin_alias",
        &[("m.cpp", ZZ_RBEGIN)],
        "stay legacy::detail::check_has_free_function_rbegin",
    );
}

/// RQ-1 isolation: the TU-local (`static`) variable template itself pinned by
/// policy, with no kind-35 edge involved.
#[test]
fn zz316_rbegin_pin_static_var_template() {
    zz_judge(
        "zz316_rbegin_pin_static_var_template",
        &[("m.cpp", ZZ_RBEGIN)],
        "stay legacy::detail::HasFreeFunctionRBegin",
    );
}

/// RQ-1 isolation with the pin landing as a round-1 refusal pin would: a
/// static variable template in a header, pinned, used by a moving template.
#[test]
fn zz316_static_var_template_in_header_pinned() {
    let hdr = r"
namespace legacy { namespace detail {
template <typename T> static constexpr bool IsBig = sizeof(T) > 4;
}
template <typename T> int big(T) { return detail::IsBig<T> ? 1 : 2; }
inline int unrelated() { return 0; }
}
";
    let src = r#"
#include "h.h"
int main() { return legacy::big(1L) + legacy::big(1) == 3 ? legacy::unrelated() : 1; }
"#;
    zz_judge(
        "zz316_static_var_template_in_header_pinned",
        &[("m.cpp", src), ("h.h", hdr)],
        "stay legacy::detail::IsBig",
    );
}

const ZZ_SIZE_IMPL: &str = r"
#include <iterator>
#include <utility>
FALLBACK
namespace legacy {
namespace adl_detail {
using std::size;
template <typename R> constexpr auto size_impl(R &&r) -> decltype(size(std::forward<R>(r))) { return size(std::forward<R>(r)); }
}
template <typename R> constexpr auto adl_size(R &&r) -> decltype(adl_detail::size_impl(std::forward<R>(r))) { return adl_detail::size_impl(std::forward<R>(r)); }
inline int unrelated() { return 0; }
}
int main() { int a[3] = {}; return legacy::adl_size(a) == 3 ? legacy::unrelated() : 1; }
";

/// The corpus's ADL.h `size_impl` shape (103 verify `changed` observers on
/// the head): the holder stays, its only definition-time candidate is a
/// using-shadow (`using std::size;`) whose declaration moves.
#[test]
fn zz316_size_impl_shadow_holder_pinned() {
    let src = ZZ_SIZE_IMPL.replace("FALLBACK", "");
    zz_judge("zz316_size_impl_shadow_holder_pinned", &[("m.cpp", &src)], "stay legacy::adl_detail::size_impl\nstay legacy::adl_size");
}

/// The same with a global fallback `size` that the split set would silently
/// select (a meaning change that compiles).
#[test]
fn zz316_size_impl_shadow_fallback() {
    let src = ZZ_SIZE_IMPL.replace(
        "FALLBACK",
        "template <class T, unsigned N> constexpr int size(T (&)[N]) { return 99; }",
    );
    zz_judge("zz316_size_impl_shadow_fallback", &[("m.cpp", &src)], "stay legacy::adl_detail::size_impl\nstay legacy::adl_size");
}

/// The corpus ADL.h shape exactly: no instantiation selects the shadow's
/// target (ADL finds the range's own `size`), so no kind-7 route pins the
/// using-declaration; only the definition-time set (a using-shadow, which
/// kind 35 skips) ties it to the staying holder.
#[test]
fn zz316_size_impl_shadow_not_selected() {
    let src = r"
#include <iterator>
#include <utility>
namespace legacy {
namespace adl_detail {
using std::size;
template <typename R> constexpr auto size_impl(R &&r) -> decltype(size(std::forward<R>(r))) { return size(std::forward<R>(r)); }
}
template <typename R> constexpr auto adl_size(R &&r) -> decltype(adl_detail::size_impl(std::forward<R>(r))) { return adl_detail::size_impl(std::forward<R>(r)); }
struct Box {};
inline int size(const Box &) { return 7; }
inline int unrelated() { return 0; }
}
int main() { return legacy::adl_size(legacy::Box{}) == 7 ? legacy::unrelated() : 1; }
";
    let done = zz_judge(
        "zz316_size_impl_shadow_not_selected",
        &[("m.cpp", src)],
        "stay legacy::adl_detail::size_impl\nstay legacy::adl_size",
    );
    eprintln!("ZZ316 size_impl shadow stays: {:?}", done.reasons("legacy::adl_detail::size"));
}

// ---- 8dfbc7039 (RQ-1 fix) probes ----

/// (4) Implicit class instance: the pinned class template is instantiated
/// from a moving sibling in the same wrapped opening.
#[test]
fn zz316_rq1_implicit_class_instance() {
    let src = r"
namespace legacy {
namespace detail { template <class T> struct Box { static constexpr int v = sizeof(T); }; }
inline int other() { return 0; }
template <class T> int boxed(T) { return detail::Box<T>::v; }
}
int main() { return legacy::boxed(1) + legacy::boxed('c') == 5 ? legacy::other() : 1; }
";
    zz_judge("zz316_rq1_implicit_class_instance", &[("m.cpp", src)], "stay legacy::detail::Box");
}

/// (4) Implicit function instance: the pinned function template is
/// instantiated from a moving sibling in the same wrapped opening.
#[test]
fn zz316_rq1_implicit_function_instance() {
    let src = r"
namespace legacy {
namespace detail { template <class T> constexpr int width(T) { return sizeof(T); } }
inline int other() { return 0; }
template <class T> int wide(T t) { return detail::width(t); }
inline int direct() { return detail::width(2L); }
}
int main() { return legacy::wide(1) + legacy::direct() == 12 ? legacy::other() : 1; }
";
    zz_judge("zz316_rq1_implicit_function_instance", &[("m.cpp", src)], "stay legacy::detail::width");
}

/// Variable template pattern in one opening of the root, instantiated from
/// a second (reopened) opening that also wraps.
#[test]
fn zz316_rq1_var_template_reopened() {
    let src = r"
namespace legacy {
namespace detail { template <class T> static constexpr bool IsBig = sizeof(T) > 4; }
inline int a() { return 0; }
}
namespace legacy {
inline int b() { return 1; }
template <class T> int big(T) { return detail::IsBig<T> ? 1 : 2; }
inline int c() { return detail::IsBig<char> ? 5 : 0; }
}
int main() { return legacy::big(1L) + legacy::big(1) + legacy::c() == 3 ? legacy::a() : 1; }
";
    zz_judge("zz316_rq1_var_template_reopened", &[("m.cpp", src)], "stay legacy::detail::IsBig");
}

/// Same, with the reopening repeating `namespace detail`.
#[test]
fn zz316_rq1_var_template_reopened_detail() {
    let src = r"
namespace legacy {
namespace detail { template <class T> static constexpr bool IsBig = sizeof(T) > 4; }
inline int a() { return 0; }
}
namespace legacy {
namespace detail { inline int pad() { return 0; } }
inline int b() { return 1; }
template <class T> int big(T) { return detail::IsBig<T> ? 1 : 2; }
}
int main() { return legacy::big(1L) + legacy::big(1) + legacy::detail::pad() == 3 ? legacy::a() : 1; }
";
    zz_judge("zz316_rq1_var_template_reopened_detail", &[("m.cpp", src)], "stay legacy::detail::IsBig");
}

/// Partial specialization written in another segment than the pinned
/// primary; the instance comes from the partial specialization.
#[test]
fn zz316_rq1_var_template_partial_spec() {
    let src = r"
namespace legacy {
template <class T> constexpr int Rank = 0;
inline int a() { return 0; }
template <class T> constexpr int Rank<T *> = 1 + Rank<T>;
template <class T> int rank(T) { return Rank<T>; }
}
int main() { return legacy::rank((int **)nullptr) == 2 ? legacy::a() : 1; }
";
    zz_judge("zz316_rq1_var_template_partial_spec", &[("m.cpp", src)], "stay legacy::Rank");
}

/// Explicit specialization written in another segment than the pinned
/// primary (it has text; the fix must not touch it).
#[test]
fn zz316_rq1_var_template_explicit_spec() {
    let src = r"
namespace legacy {
template <class T> constexpr int Tag = 0;
inline int a() { return 0; }
template <> constexpr int Tag<char> = 3;
template <class T> int tag(T) { return Tag<T>; }
}
int main() { return legacy::tag('c') + legacy::tag(1) == 3 ? legacy::a() : 1; }
";
    zz_judge("zz316_rq1_var_template_explicit_spec", &[("m.cpp", src)], "stay legacy::Tag");
}

/// A moving variable template whose implicit instance is used by a pinned
/// caller (the mirror image: pattern M, use S).
#[test]
fn zz316_rq1_var_template_moving_pattern() {
    let src = r"
namespace legacy {
namespace detail { template <class T> inline constexpr bool IsBig = sizeof(T) > 4; }
inline int a() { return 0; }
template <class T> int big(T) { return detail::IsBig<T> ? 1 : 2; }
}
int main() { return legacy::big(1L) + legacy::big(1) == 3 ? legacy::a() : 1; }
";
    zz_judge("zz316_rq1_var_template_moving_pattern", &[("m.cpp", src)], "stay legacy::big");
}

/// (4) Implicit function instances reaching H: the pinned function template
/// is instantiated (from outside the root) while a sibling moves.
#[test]
fn zz316_rq1_implicit_function_instance_outside() {
    let src = r"
namespace legacy {
namespace detail { template <class T> constexpr int width(T) { return sizeof(T); } }
inline int other() { return 0; }
}
static_assert(legacy::detail::width(1) == 4);
int main() { return legacy::detail::width(2L) + legacy::detail::width('c') == 9 ? legacy::other() : 1; }
";
    zz_judge("zz316_rq1_implicit_function_instance_outside", &[("m.cpp", src)], "stay legacy::detail::width");
}

/// (4) Implicit class instances reaching H, instantiated from outside.
#[test]
fn zz316_rq1_implicit_class_instance_outside() {
    let src = r"
namespace legacy {
namespace detail { template <class T> struct Box { static constexpr int v = sizeof(T); }; }
inline int other() { return 0; }
}
static_assert(legacy::detail::Box<int>::v == 4);
int main() { return legacy::detail::Box<long>::v == 8 ? legacy::other() : 1; }
";
    zz_judge("zz316_rq1_implicit_class_instance_outside", &[("m.cpp", src)], "stay legacy::detail::Box");
}

/// A static data member of a class template (a Var with an implicit
/// instantiation record, not a variable template), pinned with its class.
#[test]
fn zz316_rq1_static_member_instance() {
    let src = r"
namespace legacy {
template <class T> struct Holder { static const int v; };
inline int other() { return 0; }
template <class T> const int Holder<T>::v = sizeof(T);
}
int main() { return legacy::Holder<long>::v == 8 ? legacy::other() : 1; }
";
    zz_judge("zz316_rq1_static_member_instance", &[("m.cpp", src)], "stay legacy::Holder");
}

/// Out-of-line static data member definition of a pinned class template,
/// written in another segment, never instantiated.
#[test]
fn zz316_rq1_static_member_no_use() {
    let src = r"
namespace legacy {
template <class T> struct Holder { static const int v; };
inline int other() { return 0; }
template <class T> const int Holder<T>::v = sizeof(T);
}
int main() { return legacy::other(); }
";
    zz_judge("zz316_rq1_static_member_no_use", &[("m.cpp", src)], "stay legacy::Holder");
}

/// Same, instantiated, with no segment between the class and the member.
#[test]
fn zz316_rq1_static_member_adjacent() {
    let src = r"
namespace legacy {
inline int other() { return 0; }
template <class T> struct Holder { static const int v; };
template <class T> const int Holder<T>::v = sizeof(T);
}
int main() { return legacy::Holder<long>::v == 8 ? legacy::other() : 1; }
";
    zz_judge("zz316_rq1_static_member_adjacent", &[("m.cpp", src)], "stay legacy::Holder");
}
