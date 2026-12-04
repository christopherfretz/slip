//! WP-231 merge round probes (not for merge): G1 class (alias CTAD through
//! a written alias template) at Kiln d3d1d6964. Per case: verdict, X rows,
//! misses, causes, and Kiln's error count on the Nope twin. `ZZ_DUMP=<dir>`
//! writes each body (VT-spelled) as `<dir>/<name>.cpp` for clang 19.

#![allow(clippy::too_many_lines, missing_docs, dead_code, reason = "probe")]

#[path = "common/head231r_cases.rs"]
mod cases;
#[path = "common/head231r.rs"]
mod head231r;

use cases::{ALIAS_CTAD, ALIAS_CTAD_SITES, ALIAS_DEFAULT, Case, HEAD, Nope};
use head231r::pair;
use slip_kiln::snippet::{Extra, Snippet, parse_with};
use slip_model::verdict::VerdictKind;

const G3: &str = "template <class T> struct G3 { G3(T) {} };\n";
const GA3: &str = "template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\n";

fn c(name: &str, std: &'static str, body: String) -> (String, &'static str, String) {
    (name.to_owned(), std, body)
}

fn twin_errors(body: &str, std: &str) -> u32 {
    let main = format!("#include \"head.h\"\n{}", body.replace("::X", "::Nope"));
    let files: Vec<(&str, &str)> = vec![("head.h", HEAD), ("main.cpp", &main)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std };
    parse_with(&snippet, &Extra::default(), |p| p.errors).expect("front end runs")
}

fn recheck_c() -> Vec<(String, &'static str, String)> {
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
    ]
}

fn mine() -> Vec<(String, &'static str, String)> {
    let base = format!("{G3}{GA3}");
    let guide = "template <class T, class = void_t<typename T::X>> G3(T) -> G3<T>;\n";
    vec![
        c("v_alias_of_alias_outer_default", "c++20", format!("{G3}template <class T> using GA3 = G3<T>;\ntemplate <class T, class = void_t<typename T::X>> using GA4 = GA3<T>;\nGA4 g{{n::S{{}}}};\n")),
        c("v_alias_of_alias_both_default", "c++20", format!("{base}template <class T, class = void_t<typename T::X>> using GA4 = GA3<T>;\nGA4 g{{n::S{{}}}};\n")),
        c("v_member_alias_plain_class", "c++20", format!("{G3}struct H {{ template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }};\nH::GA3 g{{n::S{{}}}};\n")),
        c("v_member_alias_nested_tmpl", "c++20", format!("{G3}template <class Q> struct H {{ template <class R> struct I {{ template <class T, class = void_t<typename T::X>> using GA3 = G3<T>; }}; }};\nH<int>::I<long>::GA3 g{{n::S{{}}}};\n")),
        c("v_requires_concept", "c++20", format!("{G3}template <class T> concept HX = sizeof(void_t<typename T::X> *) > 0;\ntemplate <class T> requires HX<T> using GA3 = G3<T>;\nGA3 g{{n::S{{}}}};\n")),
        c("v_requires_conj", "c++20", format!("{G3}template <class T> requires (sizeof(T) > 0 && sizeof(void_t<typename T::X> *) > 0) using GA3 = G3<T>;\nGA3 g{{n::S{{}}}};\n")),
        c("v_requires_member_alias", "c++20", format!("{G3}struct H {{ template <class T> requires (sizeof(void_t<typename T::X> *) > 0) using GA3 = G3<T>; }};\nH::GA3 g{{n::S{{}}}};\n")),
        c("v_guide_both", "c++20", format!("{base}{guide}GA3 g{{n::S{{}}}};\n")),
        c("v_guide_added_b", "c++20", format!("{base}#ifdef B\n{guide}#endif\nGA3 g{{n::S{{}}}};\n")),
        c("v_guide_removed_b", "c++20", format!("{base}#ifndef B\n{guide}#endif\nGA3 g{{n::S{{}}}};\n")),
        c("v_guide_plain_added_b", "c++20", format!("{base}#ifdef B\ntemplate <class T> G3(T) -> G3<T>;\n#endif\nGA3 g{{n::S{{}}}};\n")),
        c("v_guide_plain_removed_b", "c++20", format!("{base}#ifndef B\ntemplate <class T> G3(T) -> G3<T>;\n#endif\nGA3 g{{n::S{{}}}};\n")),
        c("v_guide_concrete_added_b", "c++20", format!("{base}#ifdef B\nG3(n::S) -> G3<n::S>;\n#endif\nGA3 g{{n::S{{}}}};\n")),
    ]
}

fn report(name: &str, std: &'static str, body: &str) -> bool {
    let case = Case { std, ..Case::new("probe", "", Nope::Rejects, body) };
    let p = pair(&case);
    let tw = twin_errors(body, std);
    let flag = if p.verdict == VerdictKind::Verified { "  <== VERIFIED" } else { "" };
    println!(
        "PROBE {name}: x_rows={} misses={} verdict={:?} twin_errors={tw}{flag}\n   pre {:?}\n   post {:?}",
        p.facts.x_rows, p.facts.misses, p.verdict, p.pre_causes, p.post_causes
    );
    p.verdict == VerdictKind::Verified
}

#[test]
fn zz_merge231_g1() {
    let mut set = recheck_c();
    set.extend(mine());
    for cs in [ALIAS_CTAD, ALIAS_CTAD_SITES, ALIAS_DEFAULT] {
        for k in cs {
            set.push((format!("case_{}", k.name), if k.std == "c++17" { "c++17" } else { "c++20" }, k.body.to_owned()));
        }
    }
    let dump = std::env::var("ZZ_DUMP").ok();
    let mut bad = Vec::new();
    for (name, std, body) in &set {
        if let Some(d) = &dump {
            let text = body
                .replace("void_t<typename T::X>", "VT(typename T::X)")
                .replace("void_t<typename U::X>", "VT(typename U::X)");
            std::fs::write(format!("{d}/{name}.cpp"), format!("// std: {std}\n#include \"head.h\"\n{text}"))
                .expect("dump");
            std::fs::write(format!("{d}/{name}.raw.cpp"), format!("// std: {std}\n#include \"head.h\"\n{body}"))
                .expect("dump");
        }
        match std::panic::catch_unwind(|| report(name, std, body)) {
            Ok(true) => bad.push(name.clone()),
            Ok(false) => {}
            Err(_) => println!("PROBE {name}: PANIC (parse error?)"),
        }
    }
    println!("CASES {} VERIFIED WRONG IMAGES: {bad:?}", set.len());
}

#[test]
fn zz_merge231_states() {
    use cases::{ALIAS_CONTROLS, FRAMES, K7, K7_CONTROLS, K7_PARTIAL, MISSES, PARTIAL};
    for (set, cs) in [
        ("MISSES", MISSES),
        ("ALIAS_CTAD", ALIAS_CTAD),
        ("SITES", ALIAS_CTAD_SITES),
        ("CONTROLS", ALIAS_CONTROLS),
        ("K7", K7),
        ("K7_PARTIAL", K7_PARTIAL),
        ("K7_CONTROLS", K7_CONTROLS),
        ("PARTIAL", PARTIAL),
        ("ALIAS_DEFAULT", ALIAS_DEFAULT),
        ("FRAMES", FRAMES),
    ] {
        for c in cs {
            let p = pair(c);
            let causes: Vec<String> = p.pre_causes.iter().map(|(n, c)| format!("{n}={c:?}")).collect();
            println!(
                "STATE {set} {}: {:?} rows={} misses={} pre={causes:?}",
                c.name, p.verdict, p.facts.x_rows, p.facts.misses
            );
        }
    }
    let base = "template <class T> struct W {};\n";
    let _ = base;
}

/// The unexpected `<order>` misses of the C++26 expansion fixtures:
/// which specialisation each miss names.
#[test]
fn zz_merge231_expansion_misses() {
    let bodies = [
        ("sel_nontemplate", "int ex(int t) { int n = 0; template for (auto x : {1, 2}) { n += x; } return n; }\nint i = ex(0);\n"),
        ("sel_template", "template<class T> int ex(T t) { int n = 0; template for (auto x : {1, 2}) { n += x; } return n; }\nint i = ex(0);\n"),
        ("destructure", "struct P { int a; int b; };\nint g(int);\nvoid f() { P p{1, 2}; template for (auto e : p) { g(e); } }\n"),
        ("nested", "struct P { int a; int b; };\nint g(int);\nvoid f() { P p{1, 2}; template for (auto e : p) { template for (auto k : p) { g(e + k); } } g(1); }\n"),
        ("overload", "struct X {}; struct Y : X {}; void g(X); void g(Y);\nvoid f() { template for (auto e : {X{}, Y{}}) g(e); }\n"),
    ];
    for (name, body) in bodies {
        let files: Vec<(&str, &str)> = vec![("main.cpp", body)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++26" };
        slip_kiln::snippet::parse_with_tables(&snippet, &Extra::default(), |p| {
            let refs = &p.ast.written_refs;
            println!("EXP {name}: errors={} misses={} specs={}", p.errors, refs.spec_misses().len(), refs.specs().count());
            for m in refs.spec_misses() {
                println!("   miss {m:?} kind={:?} name={:?}", p.ast.decls.get(m.spec).kind(), p.ast.names.view(p.ast.decls.get(m.spec).name()));
            }
        })
        .expect("front end runs");
    }
}

#[test]
fn zz_merge231_c4() {
    use cases::{K7, K7_PARTIAL, PARTIAL, written_times};
    for c in K7.iter().chain(K7_PARTIAL).chain(PARTIAL).chain(ALIAS_DEFAULT) {
        for (n, mx) in [(2, false), (3, false), (2, true), (3, true)] {
            let Some(body) = written_times(c.body, n, mx) else {
                println!("C4 {} x{n} macro={mx}: no variant", c.name);
                continue;
            };
            let p = pair(&Case { body: &body, ..*c });
            println!(
                "C4 {} x{n} macro={mx}: {:?} rows={} misses={} pre={:?}",
                c.name, p.verdict, p.facts.x_rows, p.facts.misses, p.pre_causes
            );
        }
    }
}
