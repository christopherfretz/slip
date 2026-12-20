//! Review probes (review-307): which using-declarators lose their anchor key.
#![allow(dead_code)]
use super::*;

fn show(s: &Seen) -> String {
    let mut out = String::new();
    for c in s.claims() {
        let _ = writeln!(
            out,
            "{:?} {:?} keyed={:?} image={:?} tiers={}",
            c.text, c.stance, c.anchor_keyed, c.image, c.tiers
        );
    }
    out
}

/// Using-directives, a using-enum-declarator, a scoped enumerator, a class
/// template, an alias template, a variable template, a namespace alias and an
/// operator using-declaration: none names an overload set of functions, so
/// each keeps the anchor main gives it (an operator's piece is keyed).
const USINGS: &str = "namespace legacy { namespace a {\n\
    enum class C { x, y };\ntemplate <class T> struct CT { T v{}; };\n\
    template <class T> using AT = CT<T>;\ntemplate <class T> inline T vt = T(3);\n\
    struct S { int k = 1; };\ninline bool operator==(S, S) { return true; }\n\
    inline bool operator==(S, int) { return false; }\n\
    } }\n\
    namespace client {\nusing namespace legacy::a;\nusing legacy::a::CT;\nusing legacy::a::AT;\n\
    using legacy::a::vt;\nusing legacy::a::operator==;\nusing enum legacy::a::C;\n\
    inline int h() {\n  using namespace legacy;\n  AT<int> a0; CT<int> c0; S s;\n\
    return a0.v + c0.v + vt<int> + int(x) + (s == s) + (s == 1);\n}\n}\n\
    int main() { return client::h(); }\n";

#[test]
fn zz_review307_directives_templates_and_operators_keep_their_key() {
    let s = one("zz307-usings", &[("a.cpp", USINGS)], None, "");
    let d = dump(&s);
    eprintln!("{}", show(&s));
    for text in ["legacy::a::CT", "legacy::a::AT", "legacy::a::vt", "legacy::a::C"] {
        let c = s.claim("a.cpp", text);
        assert_eq!(c.stance, Stance::Replace, "{text}: {c:?}\n{d}");
        assert_eq!(c.anchor_keyed, Some(true), "{text}: {c:?}\n{d}");
    }
    // The using-directives' rows have the `using-directive` role, not
    // `UsingDecl`: their `legacy` claims are namespace anchors, as on main.
    assert!(d.contains("`legacy::a` role=using-directive"), "{d}");
    assert!(d.contains("`legacy` role=using-directive"), "{d}");
    // `using enum` has the `using-decl` role and keeps its key (above).
}

/// A using-declaration of ONE function in a namespace that also has a
/// same-named type in a nested scope (not part of the set), and a
/// using-declaration in a block scope: the function clause applies.
#[test]
fn zz_review307_single_function_and_block_scope_are_unkeyed() {
    let a = "namespace legacy { namespace a { inline int g() { return 3; } inline int f(int) { return 1; } inline int f(long) { return 2; } } }\n\
             namespace client {\nusing legacy::a::g;\ninline int h() {\n  using legacy::a::f;\n  return g() + f(1L);\n}\n}\n\
             int main() { return client::h(); }\n";
    let s = one("zz307-block", &[("a.cpp", a)], None, "");
    let d = dump(&s);
    eprintln!("{}", show(&s));
    for text in ["legacy::a::g", "legacy::a::f"] {
        let c = s.claim("a.cpp", text);
        assert_eq!(c.stance, Stance::Replace, "{text}: {c:?}\n{d}");
        assert_eq!(c.anchor_keyed, Some(false), "{text}: {c:?}\n{d}");
    }
}

/// A using-declaration of an overload set written as a macro ARGUMENT (not a
/// macro body): the macro-body exception is for tier 2 only.
#[test]
fn zz_review307_macro_argument_using_declarator() {
    let a = "#define USE(x) using x;\n\
             namespace legacy { namespace a { inline int f() { return 1; } inline int f(int) { return 2; } } }\n\
             namespace client { USE(legacy::a::f) inline int h() { return f() + f(1); } }\n\
             int main() { return client::h(); }\n";
    let s = one("zz307-macro-arg", &[("a.cpp", a)], None, "");
    eprintln!("{}", show(&s));
    eprintln!("{:#?}", s.claim("a.cpp", "legacy::a::f"));
    eprintln!("{}", dump(&s));
}

/// The same set named through an identity macro's argument (tier 1).
#[test]
fn zz_review307_macro_argument_identity() {
    let a = "#define ID(x) x\n\
             namespace legacy { namespace a { inline int f() { return 1; } inline int f(int) { return 2; } } }\n\
             namespace client { using ID(legacy::a::f); inline int h() { return f() + f(1); } }\n\
             int main() { return client::h(); }\n";
    let s = one("zz307-macro-id", &[("a.cpp", a)], None, "");
    eprintln!("{}", show(&s));
    let c = s.claim("a.cpp", "legacy::a::f");
    eprintln!("{c:#?}");
    if c.stance == Stance::Replace {
        assert_eq!(c.anchor_keyed, Some(false), "{c:?}");
    }
}
