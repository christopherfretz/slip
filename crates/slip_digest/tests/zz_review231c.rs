//! Review 231 c probes (not for merge). Each case is a design-231r style
//! fixture (`head.h` + body; image B is `-DB`, rule `rename n::S::X => h`).
//! Printed per case: G1's two halves, x-rows, misses, verdict, `<order>`
//! causes. `ZZ_DUMP=<dir>` writes each body as `<dir>/<name>.cpp` (with
//! `void_t<` turned into `VT(` for the clang/gcc proof).

#![allow(clippy::too_many_lines, missing_docs, dead_code, reason = "probe")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{Case, Nope};
use head231r::{ALIAS_CTAD, SPEC_MISS, pair};
use slip_model::verdict::VerdictKind;

const G3: &str = "template <class T> struct G3 { G3(T) {} };\n";
const GA3: &str = "template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n";

fn c(name: &'static str, std: &'static str, body: String) -> (String, &'static str, String) {
    (name.to_owned(), std, body)
}

fn g1_cases() -> Vec<(String, &'static str, String)> {
    let base = format!("{G3}{GA3}");
    let q = format!(
        "{G3}namespace q {{ template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }}\n"
    );
    let h_tmpl = format!(
        "{G3}template <class Q> struct H {{ template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }};\n"
    );
    vec![
        c("a01_alias3", "c++20", format!("{base}template <class T> using GA4 = GA3<T>;\ntemplate <class T> using GA5 = GA4<T>;\nGA5 g{{n::S{{}}}};\n")),
        c("a02_using_decl_ns", "c++20", format!("{q}namespace m {{ using q::GA3; }}\nm::GA3 g{{n::S{{}}}};\n")),
        c("a03_using_decl_block", "c++20", format!("{q}void f() {{ using q::GA3; GA3 g{{n::S{{}}}}; (void)g; }}\n")),
        c("a04_ns_alias", "c++20", format!("{q}namespace qa = q;\nqa::GA3 g{{n::S{{}}}};\n")),
        c("a05_dep_member_typename", "c++20", format!("{h_tmpl}template <class Q> void f() {{ typename H<Q>::template GA3 g{{n::S{{}}}}; (void)g; }}\ntemplate void f<int>();\n")),
        c("a06_member_in_pattern", "c++20", format!("{G3}template <class Q> struct H {{ template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; static void m() {{ GA3 g{{n::S{{}}}}; (void)g; }} }};\nvoid k() {{ H<int>::m(); }}\n")),
        c("a07_derived_member", "c++20", format!("{G3}struct H {{ template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }};\nstruct DH : H {{}};\nDH::GA3 g{{n::S{{}}}};\n")),
        c("a08_ttp_default", "c++20", format!("{base}template <template <class...> class TT = GA3> void f() {{ TT g{{n::S{{}}}}; (void)g; }}\ntemplate void f<>();\n")),
        c("a09_ttp_pack", "c++20", format!("{base}template <template <class...> class... TT> void f() {{ ((void)TT{{n::S{{}}}}, ...); }}\ntemplate void f<GA3>();\n")),
        c("a11_requires_expr", "c++20", format!("{base}template <class U> concept CK = requires (U u) {{ GA3{{u}}; }};\nbool b = CK<n::S>;\n")),
        c("a12_decltype", "c++20", format!("{base}using DT = decltype(GA3{{n::S{{}}}});\nDT *p = nullptr;\n")),
        c("a13_sizeof", "c++20", format!("{base}int s = sizeof(GA3{{n::S{{}}}});\n")),
        c("a14_lambda_in_tmpl", "c++20", format!("{base}template <class U> void f(U u) {{ [&] {{ GA3 g{{u}}; (void)g; }}(); }}\ntemplate void f(n::S);\n")),
        c("a15_generic_lambda", "c++20", format!("{base}inline auto l = [](auto u) {{ GA3 g{{u}}; (void)g; return 0; }};\nint k = l(n::S{{}});\n")),
        c("a16_macro_whole", "c++20", format!("{base}#define MK(A) A g{{n::S{{}}}};\nMK(GA3)\n")),
        c("a17_macro_name", "c++20", format!("{base}#define GA GA3\nGA g{{n::S{{}}}};\n")),
        c("a18_static_assert", "c++20", format!("{base}static_assert(sizeof(GA3(n::S{{}})) > 0);\n")),
        c("a19_tparam_default", "c++20", format!("{base}template <class V = decltype(GA3{{n::S{{}}}})> struct WD {{}};\nWD<> wd;\n")),
        c("a20_ttp_class_member", "c++20", format!("{base}template <template <class...> class TT> struct W {{ static void m() {{ TT g{{n::S{{}}}}; (void)g; }} }};\nvoid k() {{ W<GA3>::m(); }}\n")),
        c("a21_alias_of_alias_ttp", "c++20", format!("{base}template <template <class...> class TT> struct W {{ template <class T> using A = TT<T>; static void m() {{ A g{{n::S{{}}}}; (void)g; }} }};\nvoid k() {{ W<GA3>::m(); }}\n")),
        c("a22_ttp_dependent_member", "c++20", format!("{h_tmpl}template <class P> struct W {{ static void m() {{ typename P::template GA3 g{{n::S{{}}}}; (void)g; }} }};\nvoid k() {{ W<H<int>>::m(); }}\n")),
        // C++23 P2582: CTAD from inherited constructors (the "hypothetical alias").
        c("p01_inherit_default", "c++23", "template <class T> struct Bb { Bb(T) {} };\ntemplate <class T, class = void_t<typename T::X>> struct D : Bb<T> { using Bb<T>::Bb; };\nD d{n::S{}};\n".to_owned()),
        c("p02_inherit_requires", "c++23", "template <class T> struct Bb { Bb(T) {} };\ntemplate <class T> requires (sizeof(void_t<typename T::X> *) > 0) struct D : Bb<T> { using Bb<T>::Bb; };\nD d{n::S{}};\n".to_owned()),
        c("p03_inherit_base_guide_default", "c++23", "template <class T> struct Bb { Bb(T) {} };\ntemplate <class T, class = void_t<typename T::X>> Bb(T) -> Bb<T>;\ntemplate <class T> struct D : Bb<T> { using Bb<T>::Bb; };\nD d{n::S{}};\n".to_owned()),
        c("p04_inherit_ctor_tmpl_default", "c++23", "template <class T> struct Bb { template <class U, class = void_t<typename U::X>> Bb(T, U) {} };\ntemplate <class T> struct D : Bb<T> { using Bb<T>::Bb; };\nD d{1, n::S{}};\n".to_owned()),
        c("p05_inherit_nttp_default_unused", "c++23", "template <class T> struct Bb { Bb(T) {} };\ntemplate <class T, int N = sizeof(void_t<typename T::X> *)> struct D : Bb<T> { using Bb<T>::Bb; };\nD d{n::S{}};\n".to_owned()),
    ]
}

fn report(name: &str, std: &'static str, body: &str) -> bool {
    let case = Case { std, ..Case::new("probe", "", Nope::Rejects, body) };
    let p = pair(&case);
    let g1 = p.order_has(ALIAS_CTAD);
    let flag = if p.verdict == VerdictKind::Verified { "  <== VERIFIED" } else { "" };
    println!(
        "PROBE {name}: placeholder={} guide={} x_rows={} misses={} verdict={:?} G1={g1} miss@order={}{flag}\n   pre {:?}\n   post {:?}",
        p.facts.alias_placeholder,
        p.facts.alias_guide,
        p.facts.x_rows,
        p.facts.misses,
        p.verdict,
        p.order_has(SPEC_MISS),
        p.pre_causes,
        p.post_causes
    );
    p.verdict == VerdictKind::Verified
}

fn run_set(set: &[(String, &'static str, String)]) {
    let dump = std::env::var("ZZ_DUMP").ok();
    let only = std::env::var("ZZ_ONLY").ok();
    let mut bad = Vec::new();
    for (name, std, body) in set {
        if only.as_deref().is_some_and(|o| !name.contains(o)) {
            continue;
        }
        if let Some(d) = &dump {
            let text = body.replace("void_t<typename T::X>", "VT(typename T::X)")
                .replace("void_t<typename U::X>", "VT(typename U::X)");
            std::fs::write(format!("{d}/{name}.cpp"), format!("// std: {std}\n#include \"head.h\"\n{text}"))
                .expect("dump");
        }
        let r = std::panic::catch_unwind(|| report(name, std, body));
        match r {
            Ok(true) => bad.push(name.clone()),
            Ok(false) => {}
            Err(_) => println!("PROBE {name}: PANIC (parse error?)"),
        }
    }
    println!("VERIFIED WRONG IMAGES: {bad:?}");
}

#[test]
fn zz_review231c_g1_reach() {
    run_set(&g1_cases());
}

fn miss_cases() -> Vec<(String, &'static str, String)> {
    let mx = "#define MX(a) a\n";
    vec![
        // a miss in a generic lambda at namespace scope (closure: local unit)
        c("m01_glambda_ns", "c++20", format!("{mx}inline auto g = [](auto t) {{ MX(void_t<typename decltype(t)::X>) *a = nullptr; MX(void_t<typename decltype(t)::X>) *b = a; return b ? 1 : 0; }};\nint u = g(n::S{{}});\n")),
        // a miss in a local class member of a function template
        c("m02_local_class_fn_tmpl", "c++20", format!("{mx}template <class T> int f() {{ struct L {{ static int k() {{ MX(void_t<typename T::X>) *a = nullptr; MX(void_t<typename T::X>) *b = a; return b ? 1 : 0; }} }}; return L::k(); }}\nint u = f<n::S>();\n")),
        // a miss in an implicit guide of a member class template
        c("m03_member_class_guide", "c++20", "template <class P> struct O { template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} D(int, n::S) {} }; };\nO<int>::D d{1, n::S{}};\n".to_owned()),
        // a miss in a lambda in a default member initializer of a class template
        c("m04_lambda_nsdmi", "c++20", format!("{mx}template <class T> struct NM {{ int v = [] {{ MX(void_t<typename T::X>) *a = nullptr; MX(void_t<typename T::X>) *b = a; return b ? 1 : 0; }}(); }};\nint u = NM<n::S>{{}}.v;\n")),
        // a miss in a variable template's initializer
        c("m05_var_tmpl", "c++20", format!("{mx}template <class T> int vm = sizeof(MX(void_t<typename T::X>) *) + sizeof(MX(void_t<typename T::X>) *);\nint u = vm<n::S>;\n")),
        // a miss in a concept body
        c("m06_concept", "c++20", format!("{mx}template <class T> concept CM = sizeof(MX(void_t<typename T::X>) *) > 0 && sizeof(MX(void_t<typename T::X>) *) > 0;\nbool u = CM<n::S>;\n")),
        // a miss in an alias template used only via another alias
        c("m07_alias", "c++20", format!("{mx}template <class T> using AM = void_t<MX(typename T::X), MX(typename T::X)>;\nAM<n::S> *u = nullptr;\n")),
        // a miss in a function template's default argument (never a unit of its own?)
        c("m08_default_arg", "c++20", format!("{mx}template <class T> int f(int k = sizeof(MX(void_t<typename T::X>) *) + sizeof(MX(void_t<typename T::X>) *)) {{ return k; }}\nint u = f<n::S>();\n")),
        // two misses, two units
        c("m09_two_units", "c++20", format!("{mx}template <class T> struct CD {{ MX(void_t<typename T::X>) *a; MX(void_t<typename T::X>) *b; }};\ntemplate <class T> int f() {{ MX(void_t<typename T::X>) *a = nullptr; MX(void_t<typename T::X>) *b = a; return b ? 1 : 0; }}\nCD<n::S> x;\nint u = f<n::S>();\n")),
        // misses whose holding chain may reach the TU (no unit): closures
        // owned by a static_assert, an enumerator, a template argument
        c("m10_static_assert_glambda", "c++20", format!("{mx}static_assert([](auto t) {{ MX(void_t<typename decltype(t)::X>) *a = nullptr; MX(void_t<typename decltype(t)::X>) *b = a; return !b; }}(n::S{{}}));\n")),
        c("m11_enum_glambda", "c++20", format!("{mx}enum E {{ e = [](auto t) {{ MX(void_t<typename decltype(t)::X>) *a = nullptr; MX(void_t<typename decltype(t)::X>) *b = a; return b ? 1 : 0; }}(n::S{{}}) }};\n")),
        c("m12_targ_glambda", "c++20", format!("{mx}template <int> struct I {{}};\nI<[](auto t) {{ MX(void_t<typename decltype(t)::X>) *a = nullptr; MX(void_t<typename decltype(t)::X>) *b = a; return b ? 1 : 0; }}(n::S{{}})> i;\n")),
        c("m13_decltype_ns_glambda", "c++20", format!("{mx}using L = decltype([](auto t) {{ MX(void_t<typename decltype(t)::X>) *a = nullptr; MX(void_t<typename decltype(t)::X>) *b = a; return b ? 1 : 0; }});\nint u = L{{}}(n::S{{}});\n")),
        c("m14_static_assert_fn_tmpl", "c++20", format!("{mx}template <class T> constexpr bool fk() {{ MX(void_t<typename T::X>) *a = nullptr; MX(void_t<typename T::X>) *b = a; return !b; }}\nstatic_assert(fk<n::S>());\n")),
    ]
}

#[test]
fn zz_review231c_misses() {
    run_set(&miss_cases());
}
