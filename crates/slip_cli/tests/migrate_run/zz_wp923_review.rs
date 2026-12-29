//! Review probes for WP-923.

use super::wp630_flipped_value::{findings_of, image_report};
use super::*;

const NAMES: &str = "#pragma once
struct V { int a = 0; ~V() { } };
template <class T> using AV = V;
namespace N { template <class T> using A = V; }
struct S { template <class T> using A = V; };
template <class T> T&& dv();
";

/// `f` returns 6 where the substitution of `typename T::X` or `U::X` fails, 50 where it does not.
fn overloads(space: &str, call: &str) -> String {
    format!(
        "#include \"dep/dep.h\"
struct Has {{ using X = int; }};
namespace {space} {{
template <class T, class U> auto f(T* p, U*, int) -> decltype({call}, 1) {{ return 50; }}
template <class T, class U> int f(T*, U*, ...) {{ return 6; }}
inline int k() {{ return f((V*)nullptr, (Has*)nullptr, 1) + 1; }} }}
int main() {{ return {space}::k(); }}
"
    )
}

/// The program returns 7 and its hand image 51 (Clang).
#[test]
fn zz_wp923_an_unused_alias_argument_of_a_prefixed_qualifier_is_compared() {
    let mut accepted = Vec::new();
    for (tag, qualifier) in [
        ("global", "p->::AV"),
        ("global-known", "dv<V*>()->::AV"),
        ("namespace-known", "dv<V*>()->N::A"),
        ("class-known", "dv<V*>()->S::template A"),
    ] {
        let texts = [
            overloads("legacy", &format!("{qualifier}<typename T::X>::~V()")),
            overloads("acme", &format!("{qualifier}<typename U::X>::~V()")),
        ];
        let tag = format!("zz-dtor-prefixed-{tag}");
        let (report, values) = image_report(&[], &tag, "c++17", [&texts[0], &texts[1]], NAMES);
        assert_eq!(values, [51], "{tag}");
        let verdict = get_str(&report, "verdict").map(str::to_owned);
        if verdict.as_deref() != Some("not_verified") {
            accepted.push((tag, verdict, findings_of(&report)));
        }
    }
    assert!(accepted.is_empty(), "{accepted:#?}");
}

/// A right image: only the namespace of the moved declarations changes. Verified at the base.
#[test]
fn zz_wp923_a_right_image_with_a_computed_type_as_qualifier_is_verified() {
    let mut refused = Vec::new();
    for (tag, body) in [
        (
            "decltype",
            "template <class T> struct K { void g(T* p) { using U = decltype(*p); p->U::~T(); } };",
        ),
        (
            "builtin-transform",
            "template <class T> void f(T* p) { typedef __remove_cv(T) U; p->U::~T(); }",
        ),
    ] {
        let program = |space: &str| {
            format!(
                "#include \"dep/dep.h\"\nnamespace {space} {{ inline int k() {{ return 1; }}\n\
                 {body} }}\nint main() {{ return {space}::k(); }}\n"
            )
        };
        let texts = [program("legacy"), program("acme")];
        let tag = format!("zz-dtor-computed-{tag}");
        let (report, _) = image_report(&[], &tag, "c++17", [&texts[0], &texts[1]], NAMES);
        let verdict = get_str(&report, "verdict").map(str::to_owned);
        if verdict.as_deref() != Some("verified") {
            refused.push((tag, verdict, findings_of(&report)));
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

/// The qualifier names `X<U>` where it named `X<T>`. In a body the image does not compile:
/// `template <class T, class U> int f(X<T>* p, U*) { p->A<U>::~X(); return 50; }`.
#[test]
fn zz_wp923_an_alias_before_the_injected_name_is_compared() {
    let dep = "#pragma once
template <class T> struct X { ~X() { } };
template <class T> using A = X<T>;
";
    let program = |space: &str, call: &str| {
        format!(
            "#include \"dep/dep.h\"\nnamespace {space} {{ inline int k() {{ return 1; }}\n\
             template <class T, class U> auto f(X<T>* p, U*) -> decltype({call}, 1); }}\n\
             int main() {{ return {space}::k(); }}\n"
        )
    };
    let texts = [program("legacy", "p->A<T>::~X()"), program("acme", "p->A<U>::~X()")];
    let (report, _) =
        image_report(&[], "zz-dtor-injected-alias", "c++17", [&texts[0], &texts[1]], dep);
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"));
}
