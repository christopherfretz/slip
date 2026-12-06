//! Review-317 probes (not for landing as-is): end-to-end WA hunt over WP-317's
//! WP-4645 wiring (`respell_out_of_line_in_place`). Each case is converged by
//! the engine, its image built by Clang 19 pre and post and run, and (verify
//! target) checked by `slip verify`. A case fails only on a wrong answer: an
//! image verify accepts whose build fails or whose exit differs.

use super::*;

const GUARD: &str = "namespace legacy::detail {\n#if 1\ninline int fixed() { return 0; }\n#endif\n}\nusing namespace legacy;\nusing namespace detail;\n";
const P15_HEADER: &str = "namespace legacy::detail { struct Number { int n; }; }\n#if 1\nnamespace legacy::detail { inline int fixed() { return 0; } }\n#endif\nusing namespace legacy;\nusing namespace detail;\n";

fn zz_judge(tag: &str, files: &[(&str, &str)], policy: &str) -> Done {
    let obs: Vec<(&str, &[&str])> = vec![("m.cpp", &[][..])];
    let done = converge(tag, files, &obs, policy);
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let (pre, post) = case_exits(&done, &["m.cpp"]);
    let verified = e.verified;
    let rejection =
        e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| format!("{o:?}"));
    let in_place = image.contains("::acme::detail::");
    eprintln!(
        "ZZ317 {tag}: accepted={} edited={} clang_ok={} verified={verified:?} pre={pre:?} post={post:?} in_place_text={in_place}\n  refusals={:?}\n  verify={rejection:?}\n{}\n--- image m.cpp\n{image}\n---",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.refusals,
        done.summary(),
    );
    assert!(pre.is_some(), "{tag}: pre image does not build");
    if e.edited && verified == Some(true) {
        assert!(e.clang_ok, "WA {tag}: verify accepts an image clang rejects\n{image}");
        assert_eq!(post, pre, "WA {tag}: verify accepts an image that exits differently\n{image}");
    }
    done
}

const P15: &str = r#"#include "dep/lookup.h"
#include <cstdio>
namespace legacy::detail { int hash_value(Number); }
int detail::hash_value(Number a) { return a.n; }
namespace legacy { int hash_value(...) { return -1; } }
namespace legacy::detail { inline int use() { Number x{7}; return hash_value(x); } }
int main() { return legacy::detail::use() == 7 ? 0 : 1; }
"#;

fn p15_dependent() -> String {
    P15.replace(
        "inline int use() { Number x{7}; return hash_value(x); }",
        "template<class T> int use(T x) { return hash_value(x); }",
    )
    .replace("legacy::detail::use()", "legacy::detail::use(legacy::detail::Number{7})")
}

/// Q2a: P15 through the engine, no policy.
#[test]
fn zz317_p15_free() {
    zz_judge("zz317_p15_free", &[("m.cpp", P15), ("dep/lookup.h", P15_HEADER)], "");
}

/// Q2a': P15 with the retained opening and the ellipsis overload pinned.
#[test]
fn zz317_p15_pinned() {
    zz_judge(
        "zz317_p15_pinned",
        &[("m.cpp", P15), ("dep/lookup.h", P15_HEADER)],
        "stay legacy::detail::use\nstay legacy::hash_value\n",
    );
}

/// Q2b: the dependent-call twin, pinned.
#[test]
fn zz317_p15_dependent_pinned() {
    let src = p15_dependent();
    zz_judge(
        "zz317_p15_dependent_pinned",
        &[("m.cpp", &src), ("dep/lookup.h", P15_HEADER)],
        "stay legacy::detail::use\nstay legacy::hash_value\n",
    );
}

/// Q2b': the dependent-call twin, no policy.
#[test]
fn zz317_p15_dependent_free() {
    let src = p15_dependent();
    zz_judge("zz317_p15_dependent_free", &[("m.cpp", &src), ("dep/lookup.h", P15_HEADER)], "");
}

/// Q2c: a retained opening whose ordinary (non-ADL: int argument) call
/// found the moving declaration.
#[test]
fn zz317_ordinary_call_in_retained_opening() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(int); }
int detail::hash_value(int a) { return a; }
namespace legacy { inline int hash_value(long) { return -1; } }
namespace legacy::detail { inline int use() { return hash_value(7); } }
int main() { return legacy::detail::use() == 7 ? 0 : 1; }
"#;
    zz_judge(
        "zz317_ordinary_call_in_retained_opening",
        &[("m.cpp", src), ("dep/lookup.h", GUARD)],
        "stay legacy::detail::use\nstay legacy::hash_value\n",
    );
}

/// Q2c': as above with only `use` pinned.
#[test]
fn zz317_ordinary_call_in_retained_opening_use_only() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(int); }
int detail::hash_value(int a) { return a; }
namespace legacy { inline int hash_value(long) { return -1; } }
namespace legacy::detail { inline int use() { return hash_value(7); } }
int main() { return legacy::detail::use() == 7 ? 0 : 1; }
"#;
    zz_judge(
        "zz317_ordinary_call_in_retained_opening_use_only",
        &[("m.cpp", src), ("dep/lookup.h", GUARD)],
        "stay legacy::detail::use\n",
    );
}

/// Q2d: an out-of-line operator whose class moves while a free operator stays.
#[test]
fn zz317_member_operator_class_moves_free_operator_stays() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail {
struct S { int n; S &operator+=(int); };
inline int operator+(S s, int k) { return s.n + k + 100; }
int operator-(S, int);
}
S &detail::S::operator+=(int k) { n += k; return *this; }
int detail::operator-(S s, int k) { return s.n - k; }
int main() { legacy::detail::S s{1}; s += 2; return (s + 0) == 103 && (s - 3) == 0 ? 0 : 1; }
"#;
    zz_judge(
        "zz317_member_operator_class_moves_free_operator_stays",
        &[("m.cpp", src), ("dep/lookup.h", GUARD)],
        "stay legacy::detail::operator+\n",
    );
}

/// Q2d': the free operator moves out of line while the class stays.
#[test]
fn zz317_free_operator_moves_class_stays() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail {
struct S { int n; };
int operator-(S, int);
}
namespace legacy { inline int operator-(S, long) { return -50; } }
int detail::operator-(S s, int k) { return s.n - k; }
namespace legacy::detail { inline int use(S s) { return s - 1; } }
int main() { return legacy::detail::use(legacy::detail::S{1}) == 0 ? 0 : 1; }
"#;
    zz_judge(
        "zz317_free_operator_moves_class_stays",
        &[("m.cpp", src), ("dep/lookup.h", GUARD)],
        "stay legacy::detail::S\nstay legacy::detail::use\n",
    );
}

/// Q2e: a friend declaration re-declared out of line.
#[test]
fn zz317_friend_redeclared_out_of_line() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail {
struct T { int n; friend int peek(T); };
int peek(T);
}
int detail::peek(T t) { return t.n; }
namespace legacy { inline int peek(...) { return -1; } }
int main() { return legacy::detail::peek(legacy::detail::T{0}); }
"#;
    zz_judge("zz317_friend_redeclared_out_of_line", &[("m.cpp", src), ("dep/lookup.h", GUARD)], "");
}

/// Q2e': the class with the friend stays; the function moves.
#[test]
fn zz317_friend_class_stays() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail {
struct T { int n; friend int peek(T); };
}
namespace legacy::detail { int peek(T); }
int detail::peek(T t) { return t.n; }
int main() { return peek(legacy::detail::T{0}); }
"#;
    zz_judge(
        "zz317_friend_class_stays",
        &[("m.cpp", src), ("dep/lookup.h", GUARD)],
        "stay legacy::detail::T\n",
    );
}

/// Q2f: the retained opening is a second opening whose root is renamed but
/// wrapped by a stayer; a declarator spelled in place.
#[test]
fn zz317_stayer_beside_declarator() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(int); inline int keep() { return 3; } }
int detail::hash_value(int a) { return a + keep() - 3; }
int main() { return legacy::detail::hash_value(0); }
"#;
    zz_judge(
        "zz317_stayer_beside_declarator",
        &[("m.cpp", src), ("dep/lookup.h", GUARD)],
        "stay legacy::detail::keep\n",
    );
}

/// Q2g: a new-root namespace a dependency already uses, with a declarator.
#[test]
fn zz317_new_root_exists_in_dependency() {
    let dep = "namespace acme::detail { inline int hash_value(long) { return -9; } }\nnamespace legacy::detail {\n#if 1\ninline int fixed() { return 0; }\n#endif\n}\nusing namespace legacy;\nusing namespace detail;\n";
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(int); }
int detail::hash_value(int a) { return a; }
int main() { return legacy::detail::hash_value(0); }
"#;
    zz_judge("zz317_new_root_exists_in_dependency", &[("m.cpp", src), ("dep/lookup.h", dep)], "");
}

/// The P15 header with the conditional inside the dependency's reopening
/// (the WP-317 guard shape), so whole-namespace spelling refuses.
const P15_GUARD: &str = "namespace legacy::detail {\nstruct Number { int n; };\n#if 1\ninline int fixed() { return 0; }\n#endif\n}\nusing namespace legacy;\nusing namespace detail;\n";

#[test]
fn zz317_p15g_free() {
    zz_judge("zz317_p15g_free", &[("m.cpp", P15), ("dep/lookup.h", P15_GUARD)], "");
}

#[test]
fn zz317_p15g_pinned() {
    zz_judge(
        "zz317_p15g_pinned",
        &[("m.cpp", P15), ("dep/lookup.h", P15_GUARD)],
        "stay legacy::detail::use\nstay legacy::hash_value\n",
    );
}

#[test]
fn zz317_p15g_dependent_pinned() {
    let src = p15_dependent();
    zz_judge(
        "zz317_p15g_dependent_pinned",
        &[("m.cpp", &src), ("dep/lookup.h", P15_GUARD)],
        "stay legacy::detail::use\nstay legacy::hash_value\n",
    );
}

#[test]
fn zz317_p15g_dependent_free() {
    let src = p15_dependent();
    zz_judge("zz317_p15g_dependent_free", &[("m.cpp", &src), ("dep/lookup.h", P15_GUARD)], "");
}

/// The declarator's only use is a dependent ADL call from a retained
/// opening; nothing else in the moving view needs spelling.
#[test]
fn zz317_guard_dependent_adl_only() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(Number); }
int detail::hash_value(Number a) { return a.n; }
namespace legacy { int hash_value(...) { return -1; } }
namespace legacy::detail { template<class T> int use(T x) { return hash_value(x); } }
"#;
    let main_src = "#include \"dep/lookup.h\"\nnamespace legacy::detail { template<class T> int use(T); }\nint main() { return legacy::detail::use(legacy::detail::Number{7}) == 7 ? 0 : 1; }\n";
    let _ = main_src;
    zz_judge(
        "zz317_guard_dependent_adl_only",
        &[("m.cpp", &format!("{src}int main() {{ return legacy::detail::use(legacy::detail::Number{{7}}) == 7 ? 0 : 1; }}\n")), ("dep/lookup.h", P15_GUARD)],
        "stay legacy::detail::use\nstay legacy::hash_value\n",
    );
}

/// An operator declarator in place whose only use is an operator
/// expression in a retained opening (ADL on a dependency's type).
#[test]
fn zz317_guard_operator_used_from_retained_opening() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int operator-(Number, int); }
int detail::operator-(Number a, int k) { return a.n - k; }
namespace legacy { inline int operator-(Number, long) { return -50; } }
namespace legacy::detail { inline int use() { Number x{1}; return x - 1; } }
int main() { return legacy::detail::use() == 0 ? 0 : 1; }
"#;
    zz_judge(
        "zz317_guard_operator_used_from_retained_opening",
        &[("m.cpp", src), ("dep/lookup.h", P15_GUARD)],
        "stay legacy::detail::use\n",
    );
}

/// The same with the use in a template (dependent operator expression).
#[test]
fn zz317_guard_operator_dependent_use() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int operator-(Number, int); }
int detail::operator-(Number a, int k) { return a.n - k; }
namespace legacy::detail { template<class T> int use(T x) { return x - 1; } }
int main() { return legacy::detail::use(legacy::detail::Number{1}) == 0 ? 0 : 1; }
"#;
    zz_judge(
        "zz317_guard_operator_dependent_use",
        &[("m.cpp", src), ("dep/lookup.h", P15_GUARD)],
        "stay legacy::detail::use\n",
    );
}

/// Unpinned: the dependent operator use moves with the declarator.
#[test]
fn zz317_guard_operator_dependent_use_free() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int operator-(Number, int); }
int detail::operator-(Number a, int k) { return a.n - k; }
namespace legacy::detail { template<class T> int use(T x) { return x - 1; } }
int main() { return legacy::detail::use(legacy::detail::Number{1}) == 0 ? 0 : 1; }
"#;
    zz_judge(
        "zz317_guard_operator_dependent_use_free",
        &[("m.cpp", src), ("dep/lookup.h", P15_GUARD)],
        "",
    );
}

/// A renamed root the plan wraps (a stayer beside the owner's opening):
/// `in_place_openings` must decline (M3's guard).
#[test]
fn zz317_wrapped_root_declarator() {
    let src = r#"#include "dep/lookup.h"
namespace legacy { namespace detail { int hash_value(Number); } inline int keep() { return 0; } }
int detail::hash_value(Number a) { return a.n + legacy::keep(); }
int main() { return legacy::detail::hash_value(legacy::detail::Number{0}); }
"#;
    zz_judge(
        "zz317_wrapped_root_declarator",
        &[("m.cpp", src), ("dep/lookup.h", P15_GUARD)],
        "stay legacy::keep\n",
    );
}

/// The same with the stayer in a second opening of the owner namespace.
#[test]
fn zz317_wrapped_owner_opening_declarator() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(Number); }
namespace legacy { namespace detail { inline int keep() { return 0; } } inline int other() { return 0; } }
int detail::hash_value(Number a) { return a.n + legacy::detail::keep(); }
int main() { return legacy::detail::hash_value(legacy::detail::Number{0}) + legacy::other(); }
"#;
    zz_judge(
        "zz317_wrapped_owner_opening_declarator",
        &[("m.cpp", src), ("dep/lookup.h", P15_GUARD)],
        "stay legacy::detail::keep\n",
    );
}

/// The declarator inside an enclosing opening (not at file scope): the
/// wiring's `lexical_ctx == tu` guard (M4).
#[test]
fn zz317_declarator_in_enclosing_opening() {
    let src = r#"#include "dep/lookup.h"
namespace legacy::detail { int hash_value(Number); }
namespace legacy { int detail::hash_value(Number a) { return a.n; } }
namespace legacy { inline int hash_value(...) { return -1; } }
int main() { return legacy::detail::hash_value(legacy::detail::Number{0}); }
"#;
    zz_judge(
        "zz317_declarator_in_enclosing_opening",
        &[("m.cpp", src), ("dep/lookup.h", P15_GUARD)],
        "",
    );
}
