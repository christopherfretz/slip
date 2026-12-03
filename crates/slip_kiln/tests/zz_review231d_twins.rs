//! Review 231 d probe (not for merge): Kiln's verdict on the Nope twin of
//! the alias-default K7 variants (`::X` -> `::Nope`). clang 19 rejects each.

#![allow(missing_docs, reason = "probe")]

use slip_kiln::snippet::{Extra, Snippet, parse_with};

const HEAD: &str = include_str!("../../../docs/design/notes/231r-cxx/head.h");
const AD: &str = "template <class T, class U = void_t<typename T::Nope>> using AD = int;\n";

#[test]
fn zz_review231d_twins() {
    let bodies = [
        ("d16_noexcept", "template <class T> void h() noexcept(sizeof(AD<T>) > 0) {}\nvoid k() { h<n::S>(); }\n"),
        ("d26_noexcept_member", "template <class T> struct W { int m() noexcept(sizeof(AD<T>) > 0) { return 0; } };\nint u = W<n::S>{}.m();\n"),
        ("d27_explicit_ctor_tmpl", "struct W { template <class T> explicit(sizeof(AD<T>) > 0) W(T) {} };\nW w{n::S{}};\n"),
        ("d28_nttp_type", "template <class T, AD<T> *P = nullptr> struct DN {};\nDN<n::S> x;\n"),
        ("d29_body_sizeof", "template <class T> int f() { return sizeof(AD<T>); }\nint u = f<n::S>();\n"),
        ("d30_return_type", "template <class T> AD<T> f() { return 0; }\nint u = f<n::S>();\n"),
        ("d31_noexcept_operator", "template <class T> struct O { void f() noexcept(sizeof(AD<T>) > 0) {} };\nbool b = noexcept(O<n::S>{}.f());\n"),
        ("d06_fn_pattern", "template <class T> int f() { AD<T> v = 0; return v; }\nint u = f<n::S>();\n"),
    ];
    for (name, body) in bodies {
        let main = format!("#include \"head.h\"\n{AD}{body}");
        let all = [("head.h", HEAD), ("main.cpp", main.as_str())];
        let snippet = Snippet { files: &all, main: "main.cpp", include: &[""], std: "c++20" };
        let errors = parse_with(&snippet, &Extra::default(), |p| p.errors).expect("runs");
        println!("TWIN {name}: kiln errors={errors}");
    }
}
