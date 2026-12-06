//! Review of WP-313 (PR #143): wrong-image twins for Alias, DefaultArg and
//! Satisfaction bindings, end to end through `slip parse/declare/verify`,
//! each proved by Clang 19 (compile, link and run) on a PROOF variant that
//! makes the two candidate entities observably different.

use super::{Fixture, groups, oracle, run_bounded, str_at, wp261_run};

struct Case {
    name: &'static str,
    dep: Option<&'static str>,
    pre: &'static str,
    post: &'static str,
    rule: &'static str,
    /// Replacements applied to dep, pre and post for the Clang proof only.
    proof: &'static [(&'static str, &'static str)],
    witness: &'static str,
    wrong: bool,
}

/// Dependency header that keeps the old root: `legacy::g` is a better ADL
/// match than the global fallback `g(...)`.
const DEP_ADL: &str = "#pragma once\n\
namespace legacy { template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<int N> struct W { static constexpr int n = N; };\n";
const DEP_ADL_PROOF: &[(&str, &str)] = &[("constexpr int g(...) { return 1; }", "constexpr int g(...) { return 2; }")];

/// Dependency header with only the legacy overload (no global fallback).
const DEP_ONLY_LEGACY: &str = "#pragma once\n\
namespace legacy { template<class T> constexpr int g(T) { return 1; } }\n";


fn proof_and_run(f: &Fixture, side: &str, dep: Option<&str>, src: &str, case: &Case) -> Option<i32> {
    let mut dep_text = dep.unwrap_or("").to_owned();
    let mut text = src.to_owned();
    for (from, to) in case.proof {
        dep_text = dep_text.replace(from, to);
        text = text.replace(from, to);
    }
    f.write("proof/dep/d.h", &dep_text);
    let path = f.write(
        &format!("proof/{side}.cpp"),
        &format!("{text}\nint main() {{ return (int)({}); }}\n", case.witness),
    );
    let exe = f.path(&format!("proof/{side}.exe"));
    let mut clang = oracle::oracle().link();
    clang
        .env("TMPDIR", f.path("proof"))
        .args(["-std=c++20", "-I"])
        .arg(f.path("proof/dep"))
        .arg(&path)
        .arg("-o")
        .arg(&exe);
    let out = run_bounded(clang);
    if out.code() != Some(0) {
        eprintln!("{}: clang {side} failed: {out:?}", case.name);
        return None;
    }
    // Slip's own image must also compile (no PROOF edits).
    let plain = f.write(&format!("proof/{side}.plain.cpp"), &format!("{src}\nint main() {{ return 0; }}\n"));
    f.write("proof/plain/d.h", dep.unwrap_or(""));
    let mut syn = oracle::oracle().compile();
    syn.env("TMPDIR", f.path("proof"))
        .args(["-std=c++20", "-fsyntax-only", "-I"])
        .arg(f.path("proof/plain"))
        .arg(&plain);
    let out = run_bounded(syn);
    if out.code() != Some(0) {
        eprintln!("{}: clang plain {side} failed: {out:?}", case.name);
        return None;
    }
    let run = run_bounded(std::process::Command::new(&exe));
    run.code()
}

fn run_case(case: &Case) -> String {
    let f = Fixture::new(&format!("zz313-{}-clang", case.name));
    let pre_code = proof_and_run(&f, "pre", case.dep, case.pre, case);
    let post_code = proof_and_run(&f, "post", case.dep, case.post, case);
    let proved = match (pre_code, post_code) {
        (Some(a), Some(b)) => (a != b) == case.wrong,
        _ => false,
    };
    let (out, report) = wp261_run(
        &format!("zz313-{}", case.name),
        &[("m.cpp", case.pre, case.post)],
        &[("m.cpp", "")],
        case.rule,
        case.dep,
    );
    let verdict = str_at(&report, "verdict").to_owned();
    let gs: Vec<String> = groups(&report).into_iter().map(|(k, n)| format!("{k}:{n}")).collect();
    let line = format!(
        "ZZ313 {} wrong={} clang={:?}/{:?} proved={} verdict={} groups={:?} stderr={}",
        case.name,
        case.wrong,
        pre_code,
        post_code,
        proved,
        verdict,
        gs,
        out.stderr.lines().filter(|l| l.contains("refus") || l.contains("error")).take(5).collect::<Vec<_>>().join(" / ")
    );
    eprintln!("{line}");
    line
}

const CASES: &[Case] = &[
    // ---- Alias: ADL in the alias target rebinds from dependency legacy::g to ::g.
    Case {
        name: "a1-alias-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T> using R = W<g(T{})>;\nR<legacy::S> v;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T> using R = W<g(T{})>;\nR<acme::S> v;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "v.n",
        wrong: true,
    },
    Case {
        name: "a1c-alias-adl-moves-together",
        dep: None,
        pre: "template<int N> struct W { static constexpr int n = N; };\n\
namespace legacy { struct S {}; template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<class T> using R = W<g(T{})>;\nR<legacy::S> v;\n",
        post: "template<int N> struct W { static constexpr int n = N; };\n\
namespace acme { struct S {}; template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<class T> using R = W<g(T{})>;\nR<acme::S> v;\n",
        rule: "relocate legacy => :: acme",
        proof: &[("constexpr int g(...) { return 1; }", "constexpr int g(...) { return 2; }")],
        witness: "v.n",
        wrong: false,
    },
    // ---- Alias: decltype target, result type identical in Slip's images.
    Case {
        name: "a2-alias-decltype-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T> using R = decltype(g(T{}));\nR<legacy::S> v = 0;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T> using R = decltype(g(T{}));\nR<acme::S> v = 0;\n",
        rule: "relocate legacy => :: acme",
        proof: &[
            ("constexpr int g(T) { return 1; }", "constexpr char g(T) { return 1; }"),
            ("constexpr int g(...) { return 1; }", "constexpr long g(...) { return 2; }"),
        ],
        witness: "sizeof(v)",
        wrong: true,
    },
    // ---- Alias: delegating chain A2 -> A1, member rename exposes Base::X.
    Case {
        name: "a3-alias-chain-rename",
        dep: None,
        pre: "template<unsigned long N> struct W { static constexpr unsigned long n = N; };\n\
struct Base { struct X { int m; }; };\n\
namespace legacy { struct S : Base { struct X { int m; }; }; }\n\
template<class T> using A1 = W<sizeof(typename T::X)>;\n\
template<class T> using A2 = A1<T>;\nA2<legacy::S> v;\n",
        post: "template<unsigned long N> struct W { static constexpr unsigned long n = N; };\n\
struct Base { struct X { int m; }; };\n\
namespace legacy { struct S : Base { struct h { int m; }; }; }\n\
template<class T> using A1 = W<sizeof(typename T::X)>;\n\
template<class T> using A2 = A1<T>;\nA2<legacy::S> v;\n",
        rule: "relocate legacy::S::X => legacy::S :: h",
        proof: &[("struct Base { struct X { int m; }; };", "struct Base { struct X { int m[8]; }; };")],
        witness: "v.n",
        wrong: true,
    },
    // ---- Alias: member alias template of a class template.
    Case {
        name: "a4-member-alias-rename",
        dep: None,
        pre: "template<unsigned long N> struct W { static constexpr unsigned long n = N; };\n\
struct Base { struct X { int m; }; };\n\
namespace legacy { struct S : Base { struct X { int m; }; }; }\n\
template<class T> struct O { template<class U> using M = W<sizeof(typename T::X) + sizeof(U)>; };\n\
O<legacy::S>::M<char> v;\n",
        post: "template<unsigned long N> struct W { static constexpr unsigned long n = N; };\n\
struct Base { struct X { int m; }; };\n\
namespace legacy { struct S : Base { struct h { int m; }; }; }\n\
template<class T> struct O { template<class U> using M = W<sizeof(typename T::X) + sizeof(U)>; };\n\
O<legacy::S>::M<char> v;\n",
        rule: "relocate legacy::S::X => legacy::S :: h",
        proof: &[("struct Base { struct X { int m; }; };", "struct Base { struct X { int m[8]; }; };")],
        witness: "v.n",
        wrong: true,
    },
    // ---- Alias: swap of ADL namespaces between two classes (set-equal rows).
    Case {
        name: "a5-alias-swap",
        dep: None,
        pre: "template<int N> struct W { static constexpr int n = N; };\n\
namespace a { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T> using R = W<g(T{})>;\nR<a::S1> x; R<b::S2> y;\n",
        post: "template<int N> struct W { static constexpr int n = N; };\n\
namespace a { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T> using R = W<g(T{})>;\nR<b::S1> x; R<a::S2> y;\n",
        rule: "relocate a::S1 => b :: S1\nrelocate b::S2 => a :: S2",
        proof: &[(
            "namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 2; } }",
        ), (
            "namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 2; } }",
        )],
        witness: "x.n * 10 + y.n",
        wrong: true,
    },
    // ---- DefaultArg (non-type), ADL rebinding through the migration.
    Case {
        name: "d1-default-nttp-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T, int N = g(T{})> struct C { static constexpr int n = N; };\nC<legacy::S> c;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T, int N = g(T{})> struct C { static constexpr int n = N; };\nC<acme::S> c;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "c.n",
        wrong: true,
    },
    Case {
        name: "d1c-default-nttp-moves-together",
        dep: None,
        pre: "namespace legacy { struct S {}; template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<class T, int N = g(T{})> struct C { static constexpr int n = N; };\nC<legacy::S> c;\n",
        post: "namespace acme { struct S {}; template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<class T, int N = g(T{})> struct C { static constexpr int n = N; };\nC<acme::S> c;\n",
        rule: "relocate legacy => :: acme",
        proof: &[("constexpr int g(...) { return 1; }", "constexpr int g(...) { return 2; }")],
        witness: "c.n",
        wrong: false,
    },
    // ---- DefaultArg (type), ADL rebinding.
    Case {
        name: "d2-default-type-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T, class D = W<g(T{})>> struct C { static constexpr int n = D::n; };\nC<legacy::S> c;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T, class D = W<g(T{})>> struct C { static constexpr int n = D::n; };\nC<acme::S> c;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "c.n",
        wrong: true,
    },
    // ---- DefaultArg (type) decltype: identical canonical args in Slip's images.
    Case {
        name: "d2b-default-type-decltype-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T, class D = decltype(g(T{}))> struct C { static constexpr int n = sizeof(D); };\nC<legacy::S> c;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T, class D = decltype(g(T{}))> struct C { static constexpr int n = sizeof(D); };\nC<acme::S> c;\n",
        rule: "relocate legacy => :: acme",
        proof: &[
            ("constexpr int g(T) { return 1; }", "constexpr char g(T) { return 1; }"),
            ("constexpr int g(...) { return 1; }", "constexpr long g(...) { return 2; }"),
        ],
        witness: "c.n",
        wrong: true,
    },
    // ---- DefaultArg through a delegating alias chain.
    Case {
        name: "d3-default-via-alias-chain",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T, int N = g(T{})> using Al = W<N>;\n\
template<class T> using B = Al<T>;\nB<legacy::S> b;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T, int N = g(T{})> using Al = W<N>;\n\
template<class T> using B = Al<T>;\nB<acme::S> b;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "b.n",
        wrong: true,
    },
    // ---- DefaultArg in a member alias template of a class template.
    Case {
        name: "d4-default-member-alias",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T> struct O { template<class U, int N = g(T{})> using M = W<N>; };\n\
O<legacy::S>::M<int> m;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T> struct O { template<class U, int N = g(T{})> using M = W<N>; };\n\
O<acme::S>::M<int> m;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "m.n",
        wrong: true,
    },
    // ---- Position keying: default used in one instantiation, explicit in the other.
    Case {
        name: "d5-position-default-and-explicit",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T, int A = 0, int B = g(T{})> struct C { static constexpr int n = A * 10 + B; };\n\
C<legacy::S> a; C<legacy::S, 1, 5> b;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T, int A = 0, int B = g(T{})> struct C { static constexpr int n = A * 10 + B; };\n\
C<acme::S> a; C<acme::S, 1, 5> b;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "a.n + b.n",
        wrong: true,
    },
    // ---- Two instantiations that differ only in a prior argument; swap.
    Case {
        name: "d6-default-swap",
        dep: None,
        pre: "namespace a { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T, int N = g(T{})> struct C { static constexpr int n = N; };\nC<a::S1> x; C<b::S2> y;\n",
        post: "namespace a { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T, int N = g(T{})> struct C { static constexpr int n = N; };\nC<b::S1> x; C<a::S2> y;\n",
        rule: "relocate a::S1 => b :: S1\nrelocate b::S2 => a :: S2",
        proof: &[(
            "namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 2; } }",
        ), (
            "namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 2; } }",
        )],
        witness: "x.n * 10 + y.n",
        wrong: true,
    },
    // ---- Two instantiations differing only in a *defaulted-from* prior arg (keys distinct).
    Case {
        name: "d7-default-prior-arg-differs",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
struct P {};\n\
template<class T, class U, int N = g(T{}) + g(U{})> struct C { static constexpr int n = N; };\n\
C<legacy::S, P> x; C<P, P> y;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
struct P {};\n\
template<class T, class U, int N = g(T{}) + g(U{})> struct C { static constexpr int n = N; };\n\
C<acme::S, P> x; C<P, P> y;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "x.n * 10 + y.n",
        wrong: true,
    },
    // ---- Satisfaction: constraint's ADL binding changes, both satisfied.
    Case {
        name: "s1-satisfaction-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T> concept G = (g(T{}) == 1);\nconstexpr bool x = G<legacy::S>;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T> concept G = (g(T{}) == 1);\nconstexpr bool x = G<acme::S>;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "x ? 1 : 2",
        wrong: true,
    },
    Case {
        name: "s1c-satisfaction-moves-together",
        dep: None,
        pre: "namespace legacy { struct S {}; template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<class T> concept G = (g(T{}) == 1);\nconstexpr bool x = G<legacy::S>;\n",
        post: "namespace acme { struct S {}; template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<class T> concept G = (g(T{}) == 1);\nconstexpr bool x = G<acme::S>;\n",
        rule: "relocate legacy => :: acme",
        proof: &[("constexpr int g(...) { return 1; }", "constexpr int g(...) { return 2; }")],
        witness: "x ? 1 : 2",
        wrong: false,
    },
    // ---- Satisfaction: the satisfying overload changes (outcome flips).
    Case {
        name: "s2-satisfaction-overload-flips",
        dep: Some(DEP_ONLY_LEGACY),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T> requires requires(T t) { g(t); } constexpr int pick(T) { return 1; }\n\
template<class T> constexpr int pick(T) { return 2; }\n\
constexpr int r = pick(legacy::S{});\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T> requires requires(T t) { g(t); } constexpr int pick(T) { return 1; }\n\
template<class T> constexpr int pick(T) { return 2; }\n\
constexpr int r = pick(acme::S{});\n",
        rule: "relocate legacy => :: acme",
        proof: &[],
        witness: "r",
        wrong: true,
    },
    // ---- Satisfaction: requires-clause on a function, both satisfied, binding rebinds.
    Case {
        name: "s3-requires-clause-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T> requires (g(T{}) == 1) constexpr int pick(T) { return 1; }\n\
constexpr int pick(...) { return 2; }\n\
constexpr int r = pick(legacy::S{});\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T> requires (g(T{}) == 1) constexpr int pick(T) { return 1; }\n\
constexpr int pick(...) { return 2; }\n\
constexpr int r = pick(acme::S{});\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "r",
        wrong: true,
    },
    // ---- Satisfaction through a concept delegation chain C2 -> C1.
    Case {
        name: "s4-concept-chain-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T> concept C1 = (g(T{}) == 1);\n\
template<class T> concept C2 = C1<T> && (sizeof(T) > 0);\n\
constexpr bool x = C2<legacy::S>;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T> concept C1 = (g(T{}) == 1);\n\
template<class T> concept C2 = C1<T> && (sizeof(T) > 0);\n\
constexpr bool x = C2<acme::S>;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "x ? 1 : 2",
        wrong: true,
    },
    // ---- Satisfaction swap (set-equal rows across two keys).
    Case {
        name: "s5-satisfaction-swap",
        dep: None,
        pre: "namespace a { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T> concept G = (g(T{}) == 1);\nconstexpr bool x = G<a::S1>; constexpr bool y = G<b::S2>;\n",
        post: "namespace a { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T> concept G = (g(T{}) == 1);\nconstexpr bool x = G<b::S1>; constexpr bool y = G<a::S2>;\n",
        rule: "relocate a::S1 => b :: S1\nrelocate b::S2 => a :: S2",
        proof: &[(
            "namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 2; } }",
        ), (
            "namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 2; } }",
        )],
        witness: "(x ? 10 : 20) + (y ? 1 : 2)",
        wrong: true,
    },
    // ---- enable_if_t style default on a function template (deduction path).
    Case {
        name: "e1-enable-if-default-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<bool B, class T = void> struct EI {}; template<class T> struct EI<true, T> { using type = T; };\n\
template<bool B, class T = void> using EI_t = typename EI<B, T>::type;\n\
template<class T, EI_t<(g(T{}) == 1), int> = 0> constexpr int k(T) { return 1; }\n\
template<class T, EI_t<(g(T{}) != 1), int> = 0> constexpr int k(T) { return 2; }\n\
constexpr int r = k(legacy::S{});\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<bool B, class T = void> struct EI {}; template<class T> struct EI<true, T> { using type = T; };\n\
template<bool B, class T = void> using EI_t = typename EI<B, T>::type;\n\
template<class T, EI_t<(g(T{}) == 1), int> = 0> constexpr int k(T) { return 1; }\n\
template<class T, EI_t<(g(T{}) != 1), int> = 0> constexpr int k(T) { return 2; }\n\
constexpr int r = k(acme::S{});\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "r",
        wrong: true,
    },
    // ---- NTTP type (unkeyed NttpType mark is not refused by WP-313).
    Case {
        name: "n1-nttp-type-adl-dep",
        dep: Some(DEP_ADL),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\n\
template<class T, decltype(g(T{})) N> struct C { static constexpr int n = sizeof(N); };\nC<legacy::S, 0> c;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\n\
template<class T, decltype(g(T{})) N> struct C { static constexpr int n = sizeof(N); };\nC<acme::S, 0> c;\n",
        rule: "relocate legacy => :: acme",
        proof: &[
            ("constexpr int g(T) { return 1; }", "constexpr char g(T) { return 1; }"),
            ("constexpr int g(...) { return 1; }", "constexpr long g(...) { return 2; }"),
        ],
        witness: "c.n",
        wrong: true,
    },
];


/// Templates live in the read-only dependency (as libstdc++'s do).
const DEP_TEMPLATES: &str = "#pragma once\n\
namespace legacy { template<class T> constexpr int g(T) { return 1; } }\n\
constexpr int g(...) { return 1; }\n\
template<int N> struct W { static constexpr int n = N; };\n\
template<class T> using R = W<g(T{})>;\n\
template<class T> using R2 = R<T>;\n\
template<class T, int N = g(T{})> struct C { static constexpr int n = N; };\n\
template<class T> concept G = (g(T{}) == 1);\n\
template<class T> struct H { using type = R<T>; static constexpr int n = type::n + C<T>::n; };\n\
template<class T, decltype(g(T{})) N> struct NT { static constexpr int n = sizeof(N); };\n";

const MORE: &[Case] = &[
    Case {
        name: "x1-dep-alias",
        dep: Some(DEP_TEMPLATES),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\nR2<legacy::S> v;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\nR2<acme::S> v;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "v.n",
        wrong: true,
    },
    Case {
        name: "x2-dep-default",
        dep: Some(DEP_TEMPLATES),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\nC<legacy::S> v;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\nC<acme::S> v;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "v.n",
        wrong: true,
    },
    Case {
        name: "x3-dep-concept",
        dep: Some(DEP_TEMPLATES),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\nconstexpr bool v = G<legacy::S>;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\nconstexpr bool v = G<acme::S>;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "v ? 1 : 2",
        wrong: true,
    },
    Case {
        name: "x4-dep-nested-instantiation",
        dep: Some(DEP_TEMPLATES),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\nconstexpr int v = H<legacy::S>::n;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\nconstexpr int v = H<acme::S>::n;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "v",
        wrong: true,
    },
    Case {
        name: "x5-dep-nttp-type",
        dep: Some(DEP_TEMPLATES),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; }\nNT<legacy::S, 0> v;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; }\nNT<acme::S, 0> v;\n",
        rule: "relocate legacy => :: acme",
        proof: &[
            ("constexpr int g(T) { return 1; }", "constexpr char g(T) { return 1; }"),
            ("constexpr int g(...) { return 1; }", "constexpr long g(...) { return 2; }"),
        ],
        witness: "v.n",
        wrong: true,
    },
    Case {
        name: "x1c-dep-alias-control",
        dep: Some(DEP_TEMPLATES),
        pre: "#include \"d.h\"\nnamespace legacy { struct S {}; constexpr int g(S) { return 1; } }\nR2<legacy::S> v; C<legacy::S> c; constexpr bool b = G<legacy::S>; constexpr int h = H<legacy::S>::n;\n",
        post: "#include \"d.h\"\nnamespace acme { struct S {}; constexpr int g(S) { return 1; } }\nR2<acme::S> v; C<acme::S> c; constexpr bool b = G<acme::S>; constexpr int h = H<acme::S>::n;\n",
        rule: "relocate legacy => :: acme",
        proof: DEP_ADL_PROOF,
        witness: "v.n + c.n + h",
        wrong: false,
    },
    // NTTP-type swap: set-equal legacy rows across two specialisations.
    Case {
        name: "n2-nttp-type-swap",
        dep: None,
        pre: "namespace a { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T, decltype(g(T{})) N> struct C { static constexpr int n = sizeof(N); };\nC<a::S1, 0> x; C<b::S2, 0> y;\n",
        post: "namespace a { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }\n\
namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }\n\
template<class T, decltype(g(T{})) N> struct C { static constexpr int n = sizeof(N); };\nC<b::S1, 0> x; C<a::S2, 0> y;\n",
        rule: "relocate a::S1 => b :: S1\nrelocate b::S2 => a :: S2",
        proof: &[(
            "namespace b { struct S2 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S2 {}; template<class T> constexpr long g(T) { return 1; } }",
        ), (
            "namespace b { struct S1 {}; template<class T> constexpr int g(T) { return 1; } }",
            "namespace b { struct S1 {}; template<class T> constexpr long g(T) { return 1; } }",
        )],
        witness: "x.n * 10 + y.n",
        wrong: true,
    },
];

const PLAIN: &[Case] = &[
    Case {
        name: "p1-plain-alias",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
R<n1::A> a = 0; R<n1::D> d = 0; R<n2::C> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
R<n2::A> a = 0; R<n1::D> d = 0; R<n2::C> c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "p2-plain-alias-chain",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R0 = decltype(f(mk<T>()));
template <class T> using R = R0<T>;
R<n1::A> a = 0; R<n1::D> d = 0; R<n2::C> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R0 = decltype(f(mk<T>()));
template <class T> using R = R0<T>;
R<n2::A> a = 0; R<n1::D> d = 0; R<n2::C> c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "p3-plain-default-type",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<n1::A>::type a = 0; DD<n1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<n2::A>::type a = 0; DD<n1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "p4-plain-default-nttp",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, int N = sizeof(f(mk<U>()))> struct DD { static constexpr int n = N; };
DD<n1::A> a; DD<n1::D> d; DD<n2::C> c;
using Z = DD<n1::A>;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class U, int N = sizeof(f(mk<U>()))> struct DD { static constexpr int n = N; };
DD<n2::A> a; DD<n1::D> d; DD<n2::C> c;
using Z = DD<n2::A>;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a.n",
        wrong: true,
    },
    Case {
        name: "p5-plain-default-position",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class P = int, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<n1::A>::type a = 0; DD<n1::A, long>::type a2 = 0; DD<n1::D>::type d = 0; DD<n2::C, char>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class P = int, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<n2::A>::type a = 0; DD<n2::A, long>::type a2 = 0; DD<n1::D>::type d = 0; DD<n2::C, char>::type c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a) + 100 * sizeof(a2)",
        wrong: true,
    },
    Case {
        name: "p6-plain-member-alias-default",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class X> struct O { template <class U, class V = decltype(f(mk<U>()))> using M = V; };
O<int>::M<n1::A> a = 0; O<int>::M<n1::D> d = 0; O<int>::M<n2::C> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class X> struct O { template <class U, class V = decltype(f(mk<U>()))> using M = V; };
O<int>::M<n2::A> a = 0; O<int>::M<n1::D> d = 0; O<int>::M<n2::C> c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "p7-plain-default-via-alias",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> using Al = V;
template <class U> using B = Al<U>;
B<n1::A> a = 0; B<n1::D> d = 0; B<n2::C> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> using Al = V;
template <class U> using B = Al<U>;
B<n2::A> a = 0; B<n1::D> d = 0; B<n2::C> c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "p8-plain-concept",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> concept CF = sizeof(f(mk<T>())) <= 4;
constexpr bool a = CF<n1::A>; constexpr bool d = CF<n1::D>; constexpr bool c = CF<n2::C>;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> concept CF = sizeof(f(mk<T>())) <= 4;
constexpr bool a = CF<n2::A>; constexpr bool d = CF<n1::D>; constexpr bool c = CF<n2::C>;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a ? 1 : 2",
        wrong: true,
    },
    Case {
        name: "p9-plain-requires-overload",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> requires (sizeof(f(mk<T>())) <= 4) constexpr int pick(T*) { return 1; }
constexpr int pick(...) { return 2; }
constexpr int a = pick((n1::A*)0); constexpr int d = pick((n1::D*)0); constexpr int c = pick((n2::C*)0);
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> requires (sizeof(f(mk<T>())) <= 4) constexpr int pick(T*) { return 1; }
constexpr int pick(...) { return 2; }
constexpr int a = pick((n2::A*)0); constexpr int d = pick((n1::D*)0); constexpr int c = pick((n2::C*)0);
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "p10-plain-enable-if-default",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <bool B, class T = void> struct EI {}; template <class T> struct EI<true, T> { using type = T; };
template <class T, typename EI<sizeof(f(mk<T>())) <= 4, int>::type = 0> constexpr int k(T*) { return 1; }
constexpr int k(...) { return 2; }
constexpr int a = k((n1::A*)0); constexpr int d = k((n1::D*)0); constexpr int c = k((n2::C*)0);
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <bool B, class T = void> struct EI {}; template <class T> struct EI<true, T> { using type = T; };
template <class T, typename EI<sizeof(f(mk<T>())) <= 4, int>::type = 0> constexpr int k(T*) { return 1; }
constexpr int k(...) { return 2; }
constexpr int a = k((n2::A*)0); constexpr int d = k((n1::D*)0); constexpr int c = k((n2::C*)0);
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "p11-plain-nttp-type",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T, decltype(f(mk<T>())) N> struct NT { static constexpr int n = sizeof(N); };
NT<n1::A, 0> a; NT<n1::D, 0> d; NT<n2::C, 0> c;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T, decltype(f(mk<T>())) N> struct NT { static constexpr int n = sizeof(N); };
NT<n2::A, 0> a; NT<n1::D, 0> d; NT<n2::C, 0> c;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a.n",
        wrong: true,
    },
    Case {
        name: "p12-plain-partial-spec-constraint",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct PS { static constexpr int n = 2; };
template <class T> requires (sizeof(f(mk<T>())) <= 4) struct PS<T> { static constexpr int n = 1; };
constexpr int a = PS<n1::A>::n; constexpr int d = PS<n1::D>::n; constexpr int c = PS<n2::C>::n;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct PS { static constexpr int n = 2; };
template <class T> requires (sizeof(f(mk<T>())) <= 4) struct PS<T> { static constexpr int n = 1; };
constexpr int a = PS<n2::A>::n; constexpr int d = PS<n1::D>::n; constexpr int c = PS<n2::C>::n;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "p13-plain-class-member-alias",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct Tr { using Q = decltype(f(mk<T>())); };
Tr<n1::A>::Q a = 0; Tr<n1::D>::Q d = 0; Tr<n2::C>::Q c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct Tr { using Q = decltype(f(mk<T>())); };
Tr<n2::A>::Q a = 0; Tr<n1::D>::Q d = 0; Tr<n2::C>::Q c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "p14-plain-var-template-default",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> constexpr int VT = sizeof(V);
constexpr int a = VT<n1::A>; constexpr int d = VT<n1::D>; constexpr int c = VT<n2::C>;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> constexpr int VT = sizeof(V);
constexpr int a = VT<n2::A>; constexpr int d = VT<n1::D>; constexpr int c = VT<n2::C>;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "p15-plain-alias-in-class-body",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <class T> struct H { static constexpr int n = sizeof(R<T>); };
constexpr int a = H<n1::A>::n; constexpr int d = H<n1::D>::n; constexpr int c = H<n2::C>::n;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <class T> struct H { static constexpr int n = sizeof(R<T>); };
constexpr int a = H<n2::A>::n; constexpr int d = H<n1::D>::n; constexpr int c = H<n2::C>::n;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
];
const PLAIN_PROOF: &[(&str, &str)] = &[
    ("struct D : Base0 {}; int f(Base0); }", "struct D : Base0 {}; char f(Base0); }"),
    ("struct C : Base0 {}; int f(Base0); }", "struct C : Base0 {}; long f(Base0); }"),
];

const PLAIN2: &[Case] = &[
    Case {
        name: "q16-outer-dependent-member-alias-default",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U, class V = decltype(f(mk<T>()))> using M = V; };
O<n1::A>::M<int> a = 0; O<n1::D>::M<int> d = 0; O<n2::C>::M<int> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U, class V = decltype(f(mk<T>()))> using M = V; };
O<n2::A>::M<int> a = 0; O<n1::D>::M<int> d = 0; O<n2::C>::M<int> c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "q17-outer-dependent-member-alias",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U> using M = decltype(f(mk<T>())); };
O<n1::A>::M<int> a = 0; O<n1::D>::M<int> d = 0; O<n2::C>::M<int> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U> using M = decltype(f(mk<T>())); };
O<n2::A>::M<int> a = 0; O<n1::D>::M<int> d = 0; O<n2::C>::M<int> c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "q18-member-class-template-default",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U, class V = decltype(f(mk<T>()))> struct I { using type = V; }; };
O<n1::A>::I<int>::type a = 0; O<n1::D>::I<int>::type d = 0; O<n2::C>::I<int>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U, class V = decltype(f(mk<T>()))> struct I { using type = V; }; };
O<n2::A>::I<int>::type a = 0; O<n1::D>::I<int>::type d = 0; O<n2::C>::I<int>::type c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
    Case {
        name: "q19-alias-in-function-body",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <class T> constexpr int fn() { using Q = R<T>; return sizeof(Q); }
constexpr int a = fn<n1::A>(); constexpr int d = fn<n1::D>(); constexpr int c = fn<n2::C>();
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <class T> constexpr int fn() { using Q = R<T>; return sizeof(Q); }
constexpr int a = fn<n2::A>(); constexpr int d = fn<n1::D>(); constexpr int c = fn<n2::C>();
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "q20-member-trailing-requires",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { constexpr int m() const requires (sizeof(f(mk<T>())) <= 4) { return 1; } constexpr int m() const { return 2; } };
constexpr int a = O<n1::A>{}.m(); constexpr int d = O<n1::D>{}.m(); constexpr int c = O<n2::C>{}.m();
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { constexpr int m() const requires (sizeof(f(mk<T>())) <= 4) { return 1; } constexpr int m() const { return 2; } };
constexpr int a = O<n2::A>{}.m(); constexpr int d = O<n1::D>{}.m(); constexpr int c = O<n2::C>{}.m();
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "q21-generic-lambda-alias",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
constexpr auto L = [](auto x) { return (int)sizeof(R<decltype(x)>); };
constexpr int a = L(n1::A{}); constexpr int d = L(n1::D{}); constexpr int c = L(n2::C{});
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
constexpr auto L = [](auto x) { return (int)sizeof(R<decltype(x)>); };
constexpr int a = L(n2::A{}); constexpr int d = L(n1::D{}); constexpr int c = L(n2::C{});
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "q22-default-depends-on-prior-default",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>())), class W = V*> struct DD { using type = W; };
DD<n1::A>::type a = 0; DD<n1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>())), class W = V*> struct DD { using type = W; };
DD<n2::A>::type a = 0; DD<n1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(*a)",
        wrong: true,
    },
    Case {
        name: "q23-concept-in-partial-spec-args",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> concept CF = sizeof(f(mk<T>())) <= 4;
template <class T, bool = CF<T>> struct PS { static constexpr int n = 2; };
template <class T> struct PS<T, true> { static constexpr int n = 1; };
constexpr int a = PS<n1::A>::n; constexpr int d = PS<n1::D>::n; constexpr int c = PS<n2::C>::n;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> concept CF = sizeof(f(mk<T>())) <= 4;
template <class T, bool = CF<T>> struct PS { static constexpr int n = 2; };
template <class T> struct PS<T, true> { static constexpr int n = 1; };
constexpr int a = PS<n2::A>::n; constexpr int d = PS<n1::D>::n; constexpr int c = PS<n2::C>::n;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "a",
        wrong: true,
    },
    Case {
        name: "q24-alias-as-ttp-arg",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <template <class> class TT, class X> struct Ap { using type = TT<X>; };
Ap<R, n1::A>::type a = 0; Ap<R, n1::D>::type d = 0; Ap<R, n2::C>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <template <class> class TT, class X> struct Ap { using type = TT<X>; };
Ap<R, n2::A>::type a = 0; Ap<R, n1::D>::type d = 0; Ap<R, n2::C>::type c = 0;
",
        rule: "relocate n1::A => n2 :: A",
        proof: PLAIN_PROOF,
        witness: "sizeof(a)",
        wrong: true,
    },
];

const CONTROLS: &[Case] = &[
    Case {
        name: "c-p1-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
R<n1::A> a = 0; R<n1::D> d = 0; R<n2::C> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
R<m1::A> a = 0; R<m1::D> d = 0; R<n2::C> c = 0;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "sizeof(a)",
        wrong: false,
    },
    Case {
        name: "c-p3-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<n1::A>::type a = 0; DD<n1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<m1::A>::type a = 0; DD<m1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "sizeof(a)",
        wrong: false,
    },
    Case {
        name: "c-p5-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class P = int, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<n1::A>::type a = 0; DD<n1::A, long>::type a2 = 0; DD<n1::D>::type d = 0; DD<n2::C, char>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class P = int, class V = decltype(f(mk<U>()))> struct DD { using type = V; };
DD<m1::A>::type a = 0; DD<m1::A, long>::type a2 = 0; DD<m1::D>::type d = 0; DD<n2::C, char>::type c = 0;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "sizeof(a)",
        wrong: false,
    },
    Case {
        name: "c-p8-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> concept CF = sizeof(f(mk<T>())) <= 4;
constexpr bool a = CF<n1::A>; constexpr bool d = CF<n1::D>; constexpr bool c = CF<n2::C>;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> concept CF = sizeof(f(mk<T>())) <= 4;
constexpr bool a = CF<m1::A>; constexpr bool d = CF<m1::D>; constexpr bool c = CF<n2::C>;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "a ? 1 : 2",
        wrong: false,
    },
    Case {
        name: "c-p12-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct PS { static constexpr int n = 2; };
template <class T> requires (sizeof(f(mk<T>())) <= 4) struct PS<T> { static constexpr int n = 1; };
constexpr int a = PS<n1::A>::n; constexpr int d = PS<n1::D>::n; constexpr int c = PS<n2::C>::n;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct PS { static constexpr int n = 2; };
template <class T> requires (sizeof(f(mk<T>())) <= 4) struct PS<T> { static constexpr int n = 1; };
constexpr int a = PS<m1::A>::n; constexpr int d = PS<m1::D>::n; constexpr int c = PS<n2::C>::n;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "a",
        wrong: false,
    },
    Case {
        name: "c-q16-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U, class V = decltype(f(mk<T>()))> using M = V; };
O<n1::A>::M<int> a = 0; O<n1::D>::M<int> d = 0; O<n2::C>::M<int> c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { template <class U, class V = decltype(f(mk<T>()))> using M = V; };
O<m1::A>::M<int> a = 0; O<m1::D>::M<int> d = 0; O<n2::C>::M<int> c = 0;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "sizeof(a)",
        wrong: false,
    },
    Case {
        name: "c-q20-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { constexpr int m() const requires (sizeof(f(mk<T>())) <= 4) { return 1; } constexpr int m() const { return 2; } };
constexpr int a = O<n1::A>{}.m(); constexpr int d = O<n1::D>{}.m(); constexpr int c = O<n2::C>{}.m();
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> struct O { constexpr int m() const requires (sizeof(f(mk<T>())) <= 4) { return 1; } constexpr int m() const { return 2; } };
constexpr int a = O<m1::A>{}.m(); constexpr int d = O<m1::D>{}.m(); constexpr int c = O<n2::C>{}.m();
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "a",
        wrong: false,
    },
    Case {
        name: "c-q22-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>())), class W = V*> struct DD { using type = W; };
DD<n1::A>::type a = 0; DD<n1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class U, class V = decltype(f(mk<U>())), class W = V*> struct DD { using type = W; };
DD<m1::A>::type a = 0; DD<m1::D>::type d = 0; DD<n2::C>::type c = 0;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "sizeof(*a)",
        wrong: false,
    },
    Case {
        name: "c-q24-namespace-move",
        dep: None,
        pre: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <template <class> class TT, class X> struct Ap { using type = TT<X>; };
Ap<R, n1::A>::type a = 0; Ap<R, n1::D>::type d = 0; Ap<R, n2::C>::type c = 0;
",
        post: "struct Base0 {};\ntemplate <class T> T mk();\nnamespace m1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\nnamespace n2 { struct C : Base0 {}; int f(Base0); }\ntemplate <class T> using R = decltype(f(mk<T>()));
template <template <class> class TT, class X> struct Ap { using type = TT<X>; };
Ap<R, m1::A>::type a = 0; Ap<R, m1::D>::type d = 0; Ap<R, n2::C>::type c = 0;
",
        rule: "relocate n1 => :: m1",
        proof: CTRL_PROOF,
        witness: "sizeof(a)",
        wrong: false,
    },
];
const CTRL_PROOF: &[(&str, &str)] = &[
    ("struct D : Base0 {}; int f(Base0); }", "struct D : Base0 {}; char f(Base0); }"),
    ("struct C : Base0 {}; int f(Base0); }", "struct C : Base0 {}; long f(Base0); }"),
];

#[test]
fn zz313_wrong_image_twins() {
    let only = std::env::var("ZZ313_ONLY").ok();
    let mut lines = Vec::new();
    for case in CASES.iter().chain(MORE).chain(PLAIN).chain(PLAIN2).chain(CONTROLS) {
        if only.as_deref().is_some_and(|o| !case.name.starts_with(o)) {
            continue;
        }
        lines.push((case, run_case(case)));
    }
    let mut bad = Vec::new();
    for (case, line) in &lines {
        if case.wrong && line.contains(" verdict=verified ") {
            bad.push(line.clone());
        }
    }
    for (_, line) in &lines {
        println!("{line}");
    }
    assert!(bad.is_empty(), "WRONG IMAGES VERIFIED:\n{}", bad.join("\n"));
}

// ---------------------------------------------------------------------------
// Review 313r2: NTTP types that depend on substitution in other constructs.
// Frame of p11: n1::A moves to n2, so ADL for f(A) rebinds n1::f -> n2::f.
// ---------------------------------------------------------------------------

const R2_HEAD_PRE: &str = "struct Base0 {};\ntemplate <class T> T mk();\n\
template <class U> struct Id { using type = U; };\n\
template <unsigned long N> struct W { static constexpr int n = (int)N; };\n\
namespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\n\
namespace n2 { struct C : Base0 {}; int f(Base0); }\n";
const R2_HEAD_POST: &str = "struct Base0 {};\ntemplate <class T> T mk();\n\
template <class U> struct Id { using type = U; };\n\
template <unsigned long N> struct W { static constexpr int n = (int)N; };\n\
namespace n1 { struct D : Base0 {}; int f(Base0); }\n\
namespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\n";

macro_rules! r2 {
    ($name:literal, $tmpl:literal, $pre_use:literal, $post_use:literal, $witness:literal, $wrong:literal) => {
        Case {
            name: $name,
            dep: None,
            pre: concat!(
                "struct Base0 {};\ntemplate <class T> T mk();\n",
                "template <class U> struct Id { using type = U; };\n",
                "template <unsigned long N> struct W { static constexpr int n = (int)N; };\n",
                "namespace n1 { struct A : Base0 {}; struct D : Base0 {}; int f(Base0); }\n",
                "namespace n2 { struct C : Base0 {}; int f(Base0); }\n",
                $tmpl,
                $pre_use
            ),
            post: concat!(
                "struct Base0 {};\ntemplate <class T> T mk();\n",
                "template <class U> struct Id { using type = U; };\n",
                "template <unsigned long N> struct W { static constexpr int n = (int)N; };\n",
                "namespace n1 { struct D : Base0 {}; int f(Base0); }\n",
                "namespace n2 { struct A : Base0 {}; struct C : Base0 {}; int f(Base0); }\n",
                $tmpl,
                $post_use
            ),
            rule: "relocate n1::A => n2 :: A",
            proof: PLAIN_PROOF,
            witness: $witness,
            wrong: $wrong,
        }
    };
}

const R2: &[Case] = &[
    r2!(
        "r2v1-fn-template-nttp",
        "template <class T, decltype(f(mk<T>())) N> constexpr int nt() { return sizeof(N); }\n",
        "constexpr int a = nt<n1::A, 0>(); constexpr int d = nt<n1::D, 0>(); constexpr int c = nt<n2::C, 0>();\n",
        "constexpr int a = nt<n2::A, 0>(); constexpr int d = nt<n1::D, 0>(); constexpr int c = nt<n2::C, 0>();\n",
        "a",
        true
    ),
    r2!(
        "r2v2-var-template-nttp",
        "template <class T, decltype(f(mk<T>())) N> constexpr int vt = sizeof(N);\n",
        "constexpr int a = vt<n1::A, 0>; constexpr int d = vt<n1::D, 0>; constexpr int c = vt<n2::C, 0>;\n",
        "constexpr int a = vt<n2::A, 0>; constexpr int d = vt<n1::D, 0>; constexpr int c = vt<n2::C, 0>;\n",
        "a",
        true
    ),
    r2!(
        "r2v3-alias-template-nttp",
        "template <class T, decltype(f(mk<T>())) N> using AT = W<sizeof(N)>;\n",
        "AT<n1::A, 0> a; AT<n1::D, 0> d; AT<n2::C, 0> c;\n",
        "AT<n2::A, 0> a; AT<n1::D, 0> d; AT<n2::C, 0> c;\n",
        "a.n",
        true
    ),
    r2!(
        "r2v4-pointer-nttp",
        "template <class T, decltype(f(mk<T>())) *P> struct PT { static constexpr int n = sizeof(*P); };\n",
        "PT<n1::A, nullptr> a; PT<n1::D, nullptr> d; PT<n2::C, nullptr> c;\n",
        "PT<n2::A, nullptr> a; PT<n1::D, nullptr> d; PT<n2::C, nullptr> c;\n",
        "a.n",
        true
    ),
    r2!(
        "r2v5-trait-member-nttp",
        "template <class T, typename Id<decltype(f(mk<T>()))>::type N> struct TT { static constexpr int n = sizeof(N); };\n",
        "TT<n1::A, 0> a; TT<n1::D, 0> d; TT<n2::C, 0> c;\n",
        "TT<n2::A, 0> a; TT<n1::D, 0> d; TT<n2::C, 0> c;\n",
        "a.n",
        true
    ),
    r2!(
        "r2v6-member-template-nttp",
        "template <class T> struct O { template <decltype(f(mk<T>())) N> struct I { static constexpr int n = sizeof(N); }; };\n",
        "O<n1::A>::I<0> a; O<n1::D>::I<0> d; O<n2::C>::I<0> c;\n",
        "O<n2::A>::I<0> a; O<n1::D>::I<0> d; O<n2::C>::I<0> c;\n",
        "a.n",
        true
    ),
    r2!(
        "r2v7-defaulted-nttp",
        "template <class T, decltype(f(mk<T>())) N = 0> struct ND { static constexpr int n = sizeof(N); };\n",
        "ND<n1::A> a; ND<n1::D> d; ND<n2::C> c;\n",
        "ND<n2::A> a; ND<n1::D> d; ND<n2::C> c;\n",
        "a.n",
        true
    ),
    r2!(
        "r2v8-pack-nttp",
        "template <class T, decltype(f(mk<T>()))... Ns> struct NP { static constexpr int n = (0 + ... + sizeof(Ns)); };\n",
        "NP<n1::A, 0> a; NP<n1::D, 0> d; NP<n2::C, 0> c;\n",
        "NP<n2::A, 0> a; NP<n1::D, 0> d; NP<n2::C, 0> c;\n",
        "a.n",
        true
    ),
    r2!(
        "r2v9-fn-deduced-from-arg",
        "template <class T, decltype(f(mk<T>())) N> constexpr int dd(T, int (&)[N]) { return sizeof(N); }\nint arr[3];\n",
        "constexpr int a = dd(n1::A{}, arr); constexpr int d = dd(n1::D{}, arr); constexpr int c = dd(n2::C{}, arr);\n",
        "constexpr int a = dd(n2::A{}, arr); constexpr int d = dd(n1::D{}, arr); constexpr int c = dd(n2::C{}, arr);\n",
        "a",
        true
    ),
    // Controls: the NTTP type's call binds the same function before and after.
    r2!(
        "r2c1-qualified-call-no-rebind",
        "template <class T, decltype(n2::f(mk<T>())) N> struct QT { static constexpr int n = sizeof(N); };\n",
        "QT<n1::A, 0> a; QT<n1::D, 0> d; QT<n2::C, 0> c;\n",
        "QT<n2::A, 0> a; QT<n1::D, 0> d; QT<n2::C, 0> c;\n",
        "a.n",
        false
    ),
    r2!(
        "r2c2-nondependent-nttp-type",
        "template <class T, decltype(f(mk<n1::D>())) N> struct DT { static constexpr int n = sizeof(N); };\n",
        "DT<n1::A, 0> a; DT<n1::D, 0> d; DT<n2::C, 0> c;\n",
        "DT<n2::A, 0> a; DT<n1::D, 0> d; DT<n2::C, 0> c;\n",
        "a.n",
        false
    ),
];

#[test]
fn zz313r2_nttp_variants() {
    let _ = (R2_HEAD_PRE, R2_HEAD_POST);
    let only = std::env::var("ZZ313_ONLY").ok();
    let mut lines = Vec::new();
    for case in R2 {
        if only.as_deref().is_some_and(|o| !case.name.starts_with(o)) {
            continue;
        }
        lines.push((case, run_case(case)));
    }
    let mut bad = Vec::new();
    for (case, line) in &lines {
        if case.wrong && line.contains(" verdict=verified ") {
            bad.push(line.clone());
        }
        if !line.contains("proved=true") {
            bad.push(format!("UNPROVED {line}"));
        }
    }
    for (_, line) in &lines {
        println!("{line}");
    }
    assert!(bad.is_empty(), "R2 FAILURES:\n{}", bad.join("\n"));
}
