//! Review 231 d probes (not for merge). Q2: an alias template whose
//! dependent default (or right-hand side) the rename re-binds, reached
//! by every route that specialises the alias without alias CTAD (so G1
//! does not fire). A verified pair is a candidate wrong image; clang 19
//! decides (`ZZ_DUMP=<dir>` writes `<dir>/<name>.cpp` with `VT(...)`).

#![allow(clippy::too_many_lines, missing_docs, dead_code, reason = "probe")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{Case, Nope};
use head231r::{ALIAS_CTAD, SPEC_MISS, pair};
use slip_model::verdict::VerdictKind;

const AD: &str = "template <class T, class U = void_t<typename T::X>> using AD = int;\n";
const AN: &str = "template <class T, int N = sizeof(void_t<typename T::X> *)> using AN = int;\n";
const AM: &str = "template <class T> struct M { using type = void_t<typename T::X> *; };\ntemplate <class T, unsigned A = alignof(typename M<T>::type)> using AS = int;\n";

fn c(name: &'static str, body: String) -> (String, &'static str, String) {
    (name.to_owned(), "c++20", body)
}

fn cases() -> Vec<(String, &'static str, String)> {
    vec![
        c("d01_direct", format!("{AD}AD<n::S> v = 0;\n")),
        c("d02_nttp_default", format!("{AN}AN<n::S> v = 0;\n")),
        c("d03_aligned_storage_shape", format!("{AM}AS<n::S> v = 0;\n")),
        c("d04_ttp_only", format!("{AD}template <template <class...> class TT> struct W {{ TT<n::S> v; }};\nW<AD> w;\n")),
        c("d05_ttp_fn", format!("{AD}template <template <class...> class TT> int f() {{ TT<n::S> v = 0; return v; }}\nint u = f<AD>();\n")),
        c("d06_fn_pattern", format!("{AD}template <class T> int f() {{ AD<T> v = 0; return v; }}\nint u = f<n::S>();\n")),
        c("d07_sizeof_ns", format!("{AD}int s = sizeof(AD<n::S>);\n")),
        c("d08_default_targ", format!("{AD}template <class T, class V = AD<T>> struct WD {{}};\nWD<n::S> w;\n")),
        c("d09_requires_typename", format!("{AD}template <class T> concept CK = requires {{ typename AD<T>; }};\nbool b = CK<n::S>;\n")),
        c("d10_alias_of_alias", format!("{AD}template <class T> using AE = AD<T>;\nAE<n::S> v = 0;\n")),
        c("d11_explicit_targ", format!("{AD}template <class T> int g() {{ return 0; }}\nint u = g<AD<n::S>>();\n")),
        c("d12_member_alias", "template <class Q> struct H { template <class T, class = void_t<typename T::X>> using AD = int; };\nH<int>::AD<n::S> v = 0;\n".to_owned()),
        c("d13_nondep_in_pattern", format!("{AD}template <class Q> int f() {{ AD<n::S> v = 0; return v; }}\nint u = f<int>();\n")),
        c("d14_nondep_in_uninst_pattern", format!("{AD}template <class Q> int f() {{ AD<n::S> v = 0; return v; }}\n")),
        c("d15_base", format!("{AD}template <class V> struct Bx {{}};\ntemplate <class T> struct D : Bx<AD<T>> {{}};\nD<n::S> d;\n")),
        c("d16_noexcept", format!("{AD}template <class T> void h() noexcept(sizeof(AD<T>) > 0) {{}}\nvoid k() {{ h<n::S>(); }}\n")),
        c("d17_deduction_sfinae", format!("{AD}template <class T> int g(T, AD<T> * = nullptr) {{ return 0; }}\nint u = g(n::S{{}});\n")),
        c("d18_partial_spec", format!("{AD}template <class T, class = int> struct P {{ static const int v = 0; }};\ntemplate <class T> struct P<T, AD<T>> {{ static const int v = 1; }};\nint u = P<n::S>::v;\n")),
        c("d19_lambda_ns", format!("{AD}inline auto l = [](auto t) {{ AD<decltype(t)> v = 0; return v; }};\nint u = l(n::S{{}});\n")),
        c("d20_rhs_dependent", "template <class T> using AR = void_t<typename T::X>;\nAR<n::S> *v = nullptr;\n".to_owned()),
        c("d21_var_template", format!("{AD}template <class T> AD<T> vt = 0;\nint u = vt<n::S>;\n")),
        c("d22_ttp_default_arg", format!("{AD}template <template <class...> class TT = AD> struct W {{ TT<n::S> v; }};\nW<> w;\n")),
        c("d23_using_decl_alias", format!("namespace q {{ {AD} }}\nnamespace m {{ using q::AD; }}\nm::AD<n::S> v = 0;\n")),
        c("d24_macro", format!("{AD}#define MK(A) A<n::S> v = 0;\nMK(AD)\n")),
        c("d26_noexcept_member", format!("{AD}template <class T> struct W {{ int m() noexcept(sizeof(AD<T>) > 0) {{ return 0; }} }};\nint u = W<n::S>{{}}.m();\n")),
        c("d27_explicit_ctor_tmpl", format!("{AD}struct W {{ template <class T> explicit(sizeof(AD<T>) > 0) W(T) {{}} }};\nW w{{n::S{{}}}};\n")),
        c("d28_nttp_type", format!("{AD}template <class T, AD<T> *P = nullptr> struct DN {{}};\nDN<n::S> x;\n")),
        c("d29_body_sizeof", format!("{AD}template <class T> int f() {{ return sizeof(AD<T>); }}\nint u = f<n::S>();\n")),
        c("d30_return_type", format!("{AD}template <class T> AD<T> f() {{ return 0; }}\nint u = f<n::S>();\n")),
        c("d31_noexcept_operator", format!("{AD}template <class T> struct O {{ void f() noexcept(sizeof(AD<T>) > 0) {{}} }};\nbool b = noexcept(O<n::S>{{}}.f());\n")),
        c("d25_ttp_class_alias_pack", format!("{AD}template <template <class...> class... TT> struct W {{ static int m() {{ return (TT<n::S>{{}} + ...); }} }};\nint u = W<AD>::m();\n")),
    ]
}

fn report(name: &str, std: &'static str, body: &str) -> bool {
    let case = Case { std, ..Case::new("probe", "", Nope::Rejects, body) };
    let p = pair(&case);
    let flag = if p.verdict == VerdictKind::Verified { "  <== VERIFIED" } else { "" };
    println!(
        "PROBE {name}: x_rows={} misses={} verdict={:?} G1={} miss@order={}{flag}\n   pre {:?}\n   post {:?}",
        p.facts.x_rows,
        p.facts.misses,
        p.verdict,
        p.order_has(ALIAS_CTAD),
        p.order_has(SPEC_MISS),
        p.pre_causes,
        p.post_causes
    );
    p.verdict == VerdictKind::Verified
}

#[test]
fn zz_review231d_alias_default() {
    let dump = std::env::var("ZZ_DUMP").ok();
    let only = std::env::var("ZZ_ONLY").ok();
    let mut bad = Vec::new();
    for (name, std, body) in cases() {
        if only.as_deref().is_some_and(|o| !name.contains(o)) {
            continue;
        }
        if let Some(d) = &dump {
            let text = body
                .replace("void_t<typename T::X>", "VT(typename T::X)");
            std::fs::write(format!("{d}/{name}.cpp"), format!("// std: {std}\n#include \"head.h\"\n{text}"))
                .expect("dump");
        }
        match std::panic::catch_unwind(|| report(&name, std, &body)) {
            Ok(true) => bad.push(name.clone()),
            Ok(false) => {}
            Err(_) => println!("PROBE {name}: PANIC (parse error?)"),
        }
    }
    println!("VERIFIED CANDIDATES: {bad:?}");
}
