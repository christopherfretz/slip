//! Review 231 probes (not for merge). Prints, per case: the `specs_of`
//! counts of every `REF_DEPENDENT` entry (with line:col), and the verdict of
//! the wrong image (`rename n::S::X -> h` in the post, so `T::X` finds
//! `Base::X`), with the causes on both sides.

#![allow(clippy::too_many_lines, reason = "probe")]

mod common;

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::REF_DEPENDENT;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::VerdictKind;
use slip_verify::compare::{Exemptions, compare_groups, verdict};

fn rename_member_rule(ns: &str, cls: &str, post_member: &str, pre_member: &str) -> RuleTable {
    let ns_key = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(ns.as_bytes().to_vec()),
        disc: None,
    }
    .id();
    let cls_key = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key),
        name: Name::Identifier(cls.as_bytes().to_vec()),
        disc: None,
    }
    .id();
    let rule = Rule {
        parent: Parent::Unit(cls_key),
        kind: KeyKind::Class,
        name: Name::Identifier(post_member.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(cls_key),
        to_name: Name::Identifier(pre_member.as_bytes().to_vec()),
    };
    RuleTable::new(vec![rule]).expect("valid rule table")
}

fn digest_cpp(
    files: &[(&str, &str)],
    main: &str,
    rules: &RuleTable,
    ro: &[&str],
    counts: Option<&mut Vec<String>>,
) -> Result<Output, String> {
    let snippet = Snippet { files, main, include: &[""], std: "c++20" };
    let mut out = None;
    let mut err = None;
    let mut counts = counts;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        if p.errors != 0 {
            err = Some(p.diagnostics.clone());
            return;
        }
        if let Some(c) = counts.as_deref_mut() {
            let refs = &p.ast.written_refs;
            for (id, r) in refs.iter() {
                if r.flags & REF_DEPENDENT != 0 {
                    let lc = p.sm.line_col(r.range.lo).map_or((0, 0), |l| (l.line, l.col));
                    c.push(format!("{}:{}={}", lc.0, lc.1, refs.specs_of(id).count()));
                }
            }
        }
        let ro_set: Vec<String> = ro.iter().map(|s| (*s).to_owned()).collect();
        let ro_fn = |f: slip_kiln::kiln::source::FileId| {
            let name = p.sm.file_name(f);
            ro_set.iter().any(|r| name.ends_with(r))
        };
        let path = |f: slip_kiln::kiln::source::FileId| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&ro_fn),
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        out = Some(digest(&input, &opts));
    })
    .map_err(|e| format!("{e:?}"))?;
    if let Some(e) = err {
        return Err(e);
    }
    out.ok_or_else(|| "no output".to_owned())
}

fn causes(o: &Output) -> Vec<(String, Cause)> {
    let names: BTreeMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    o.causes.iter().map(|(k, c)| (names.get(k).copied().unwrap_or("?").to_owned(), *c)).collect()
}

fn run(name: &str, files: &[(&str, &str)], ro: &[&str]) {
    run_with(name, files, ro, &rename_member_rule("n", "S", "h", "X"), "X");
}

fn rename_tmpl_rule() -> RuleTable {
    let ns_key = Key { kind: KeyKind::Namespace, parent: Parent::Root, name: Name::Identifier(b"n".to_vec()), disc: None }.id();
    let cls_key = Key { kind: KeyKind::Class, parent: Parent::Unit(ns_key), name: Name::Identifier(b"S".to_vec()), disc: None }.id();
    let rule = Rule {
        parent: Parent::Unit(cls_key),
        kind: KeyKind::ClassTemplate,
        name: Name::Identifier(b"h".to_vec()),
        disc: None,
        to_parent: Parent::Unit(cls_key),
        to_name: Name::Identifier(b"Z".to_vec()),
    };
    RuleTable::new(vec![rule]).expect("valid rule table")
}

fn run_with(name: &str, files: &[(&str, &str)], ro: &[&str], rule: &RuleTable, pre_name: &str) {
    let rule = rule.clone();
    let pre_f: Vec<(String, String)> =
        files.iter().map(|(n, s)| ((*n).to_owned(), s.replace("MEMBER", pre_name))).collect();
    let post_f: Vec<(String, String)> =
        files.iter().map(|(n, s)| ((*n).to_owned(), s.replace("MEMBER", "h"))).collect();
    let pre_r: Vec<(&str, &str)> = pre_f.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let post_r: Vec<(&str, &str)> = post_f.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut counts = Vec::new();
    let empty = RuleTable::empty();
    let pre = match digest_cpp(&pre_r, "main.cpp", &empty, ro, Some(&mut counts)) {
        Ok(o) => o,
        Err(e) => {
            println!("PROBE {name}: PRE PARSE ERROR {e}");
            return;
        }
    };
    let post = match digest_cpp(&post_r, "main.cpp", &rule, ro, None) {
        Ok(o) => o,
        Err(e) => {
            println!("PROBE {name}: POST PARSE ERROR {e}");
            return;
        }
    };
    let pg: Vec<&Group> = pre.digests.groups.iter().collect();
    let qg: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pg, &qg, &Exemptions::default()).expect("comparable");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let names: BTreeMap<Digest, &str> = pre
        .names
        .iter()
        .chain(post.names.iter())
        .map(|(k, n)| (*k, n.as_str()))
        .collect();
    let f: Vec<String> = v
        .findings
        .iter()
        .map(|f| format!("{:?} {}", f.kind, f.key.and_then(|k| names.get(&k).copied()).unwrap_or("?")))
        .collect();
    let flag = if v.kind == VerdictKind::Verified { "  <== VERIFIED WRONG IMAGE" } else { "" };
    println!(
        "PROBE {name}: dep-entries [{}] verdict {:?}{flag}\n   findings {f:?}\n   pre-causes {:?}\n   post-causes {:?}",
        counts.join(" "),
        v.kind,
        causes(&pre),
        causes(&post)
    );
}

const H: &str = "struct Base { struct X { int m; }; template <class> struct Z { int m; }; };\n\
namespace n { struct S : Base { struct MEMBER { int m; }; }; struct Q : Base { struct X { int m; }; }; }\n\
template <class T, class U> concept C = sizeof(U) > 0;\n";

#[test]
fn zz_review231_probes() {
    let cases: &[(&str, &str)] = &[
        // ---- Q1: 3919's shape escaping the guard ----
        ("q1a_glambda_head_in_fn_tmpl_bool",
         "template <class P> int f() { auto g = []<class T, bool B = (sizeof(typename T::X) > 0)>(T) { return B; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("q1a2_glambda_head_in_fn_tmpl_nttp",
         "template <class P> int f() { auto g = []<class T, typename T::X *Q = nullptr>(T) { return 0; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("q1a3_glambda_head_in_plain_fn_control",
         "int f() { auto g = []<class T, typename T::X *Q = nullptr>(T) { return 0; }; return g(n::S{}); }\nint u = f();\n"),
        ("q1a4_glambda_head_in_fn_tmpl_default_type",
         "template <class P> int f() { auto g = []<class T, class U = typename T::X>(T) { return 0; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("q1b_glambda_head_in_class_tmpl",
         "template <class P> struct O { static int f() { auto g = []<class T, typename T::X *Q = nullptr>(T) { return 0; }; return g(n::S{}); } };\nint u = O<int>::f();\n"),
        ("q1c_glambda_in_local_class_of_fn_tmpl",
         "template <class P> int f() { struct L { static int k() { auto g = []<class T, typename T::X *Q = nullptr>(T) { return 0; }; return g(n::S{}); } }; return L::k(); }\nint u = f<int>();\n"),
        ("q1e_out_of_line",
         "template <class A> struct O { template <class T, typename T::X *Q = nullptr> static int g(T); };\ntemplate <class A> template <class T, typename T::X *Q> int O<A>::g(T) { return 0; }\nint u = O<int>::g(n::S{});\n"),
        ("q1g_explicit_spec_of_enclosing",
         "template <class A> struct O {};\ntemplate <> struct O<int> { template <class T, typename T::X *Q = nullptr> static int g(T) { return 0; } };\nint u = O<int>::g(n::S{});\n"),
        ("q1g2_explicit_spec_member_class",
         "template <class A> struct O { struct I; };\ntemplate <> struct O<int>::I { template <class T, typename T::X *Q = nullptr> static int g(T) { return 0; } };\nint u = O<int>::I::g(n::S{});\n"),
        ("q1g3_explicit_spec_of_enclosing_bool",
         "template <class A> struct O {};\ntemplate <> struct O<int> { template <class T, bool B = (sizeof(typename T::X) > 0)> static int g(T) { return B; } };\nint u = O<int>::g(n::S{});\n"),
        ("q1h_alias_member_of_member_class_tmpl",
         "template <class A> struct O { template <class B> struct M { template <class T, class U = typename T::X> using Al = int; }; };\nO<int>::M<long>::Al<n::S> u = 0;\n"),
        ("q1i_var_tmpl_member",
         "template <class A> struct O { template <class T, typename T::X *Q = nullptr> static constexpr int v = 0; };\nint u = O<int>::v<n::S>;\n"),
        ("q1i2_var_tmpl_member_bool",
         "template <class A> struct O { template <class T, bool B = (sizeof(typename T::X) > 0)> static constexpr bool v = B; };\nbool u = O<int>::v<n::S>;\n"),
        ("q1p_partial_rows_member",
         "template <class P> struct O { template <class T, bool B = (sizeof(typename T::X) > 0)> static int g(T) { return B; } static int k() { return g(n::Q{}); } };\nint u = O<int>::g(n::S{}) + O<int>::k();\n"),
        ("q1p2_partial_rows_member_def_time",
         "template <class P> struct O { template <class T, bool B = (sizeof(typename T::X) > 0)> static int g(T) { return B; } int k = g(n::Q{}); };\nint u = O<int>::g(n::S{}) + O<int>{}.k;\n"),
        ("q1p3_partial_rows_glambda",
         "template <class P> int f() { auto g = []<class T, bool B = (sizeof(typename T::X) > 0)>(T) { return B; }; return g(n::S{}); }\nint f2() { auto g = []<class T, bool B = (sizeof(typename T::X) > 0)>(T) { return B; }; return g(n::Q{}); }\nint u = f<int>() + f2();\n"),
        // CTAD / guide
        ("q1j_ctad_default_bool",
         "template <class T, bool B = (sizeof(typename T::X) > 0)> struct D { D(T) {} };\nD d{n::S{}};\n"),
        ("q1j2_ctad_user_guide_default",
         "template <class T, bool B = (sizeof(typename T::X) > 0)> struct D { D(T) {} };\ntemplate <class T> D(T) -> D<T>;\nD d{n::S{}};\n"),
        ("q1k_ro_header_default",
         "#include \"ro.h\"\nint u = rf(n::S{});\n"),
        ("q1l_alias_dep_args_in_tmpl",
         "template <class T, class U = typename T::X> using Al = int;\ntemplate <class T> int g() { Al<T> a = 0; return a; }\nint u = g<n::S>();\n"),
        ("q1l2_alias_bool_dep_args_in_tmpl",
         "template <class T, bool B = (sizeof(typename T::X) > 0)> using Al = int;\ntemplate <class T> int g() { Al<T> a = 0; return a; }\nint u = g<n::S>();\n"),
        ("q1m_user_guide_explicit",
         "template <class T> struct DE { T t; };\ntemplate <class T> explicit(sizeof(typename T::X) > 0) DE(T) -> DE<T>;\nDE de{n::S{}};\n"),
        ("q1m1_implicit_guide_explicit_ctor",
         "template <class T> struct G { explicit(sizeof(typename T::X) > 0) G(T) {} };\nG g{n::S{}};\n"),
        ("q1m2_member_ctor_tmpl_explicit",
         "template <class P> struct O { template <class U> explicit(sizeof(typename U::X) > 0) O(U) {} };\nO<int> o{n::S{}};\n"),
        ("q1m3_ctor_tmpl_explicit_plain_class_control",
         "struct O { template <class U> explicit(sizeof(typename U::X) > 0) O(U) {} };\nO o{n::S{}};\n"),
        ("q1m4_alias_guide_explicit",
         "template <class T, class V> struct G2 { explicit(sizeof(typename T::X) > 0) G2(T, V) {} };\ntemplate <class V> using GA = G2<n::S, V>;\nGA ga{n::S{}, 1};\n"),
        ("q1m5_member_conv_tmpl_explicit",
         "template <class P> struct Cv { template <class U> explicit(sizeof(typename U::X) > 0) operator U() const { return U{}; } };\nn::S s = static_cast<n::S>(Cv<int>{});\n"),
        ("q1m6_class_tmpl_ctor_explicit_direct",
         "template <class P> struct G { template <class U> G(U, P) {} explicit(sizeof(typename P::X) > 0) G(P) {} };\nG<n::S> g{n::S{}};\n"),
        ("q1n_glambda_param_constraint",
         "template <class T> int fl() { auto g = [](C<typename T::X> auto p) -> int { return p; }; return g(0); }\nint u = fl<n::S>();\n"),
        ("q1n2_glambda_param_constraint_uncalled",
         "template <class T> int fl() { auto g = [](C<typename T::X> auto p) -> int { return p; }; return 0; }\nint u = fl<n::S>();\n"),
        // ---- Q2: other zero-row substitutions ----
        ("q2a_default_via_alias_of_class_tmpl",
         "template <class T, bool B = (sizeof(typename T::X) > 0)> struct D {};\ntemplate <class T> using DA = D<T>;\nDA<n::S> d;\n"),
        ("q2b_concept_head_default",
         "template <class T, class U = typename T::X> concept CC = sizeof(U) > 0;\nbool u = CC<n::S>;\n"),
        ("q2c_requires_clause_top",
         "template <class T> requires (sizeof(typename T::X) > 0) int rq(T) { return 0; }\nint u = rq(n::S{});\n"),
        ("q2c2_requires_clause_member_of_class_tmpl",
         "template <class P> struct O { template <class T> requires (sizeof(typename T::X) > 0) static int g(T) { return 0; } };\nint u = O<int>::g(n::S{});\n"),
        ("q2c3_trailing_requires_member_of_class_tmpl",
         "template <class P> struct O { template <class T> static int g(T) requires (sizeof(typename T::X) > 0) { return 0; } };\nint u = O<int>::g(n::S{});\n"),
        ("q2c4_type_constraint_member_of_class_tmpl",
         "template <class P> struct O { template <C<int> T, class U = T> static int g(T) requires C<T, typename T::X> { return 0; } };\nint u = O<int>::g(n::S{});\n"),
        ("q2d_sfinae_default",
         "template <class T, class = decltype(sizeof(typename T::X))> int sf(T) { return 1; }\nint sf(...) { return 0; }\nint u = sf(n::S{});\n"),
        ("q2d2_sfinae_default_member_of_class_tmpl",
         "template <class P> struct O { template <class T, class = decltype(sizeof(typename T::X))> static int sf(T) { return 1; } static int sf(...) { return 0; } };\nint u = O<int>::sf(n::S{});\n"),
        ("q2e_ttp_default_dependent",
         "template <class T, template <class> class TT = T::template Z> struct TD { TT<int> m; };\nTD<n::S> td;\n"),
        ("q2f_member_default_outer_param",
         "template <class P> struct O { template <class T, bool B = (sizeof(typename P::X) > 0)> static int g(T) { return B; } };\nint u = O<n::S>::g(0);\n"),
        ("q2g_fn_param_default_arg_member",
         "template <class P> struct O { template <class T> static int g(T, int k = sizeof(typename T::X)) { return k; } };\nint u = O<int>::g(n::S{});\n"),
        ("q2h_noexcept_member_tmpl",
         "template <class P> struct O { template <class T> static int g(T) noexcept(sizeof(typename T::X) > 0) { return 0; } };\nint u = O<int>::g(n::S{});\n"),
        ("q2i_return_type_member_tmpl",
         "template <class> struct AI { using type = int; };\ntemplate <class P> struct O { template <class T> static typename AI<typename T::X>::type g(T) { return 0; } };\nint u = O<int>::g(n::S{});\n"),
    ];
    let ro_h = "#pragma once\ntemplate <class T, bool B = (sizeof(typename T::X) > 0)> int rf(T) { return B; }\n";
    for &(name, body) in cases {
        let main = format!("{H}{body}");
        if name.starts_with("q1k") {
            let mainx = format!("{H}{body}");
            run(name, &[("ro.h", ro_h), ("main.cpp", &mainx)], &["ro.h"]);
            // also owned
            run(&format!("{name}_owned"), &[("ro.h", ro_h), ("main.cpp", &mainx)], &[]);
        } else {
            run(name, &[("main.cpp", &main)], &[]);
        }
    }
}

const H2: &str = "struct Base { struct X { int m; }; template <class> struct Z { int m; }; };\n\
namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
template <class> struct AI { using type = int; };\n";

const HZ: &str = "struct Base { struct X { int m; }; template <class> struct Z { int m; }; };\n\
namespace n { struct S : Base { template <class> struct MEMBER { int m; }; }; }\n";

#[test]
fn zz_review231_probes_round2() {
    let cases: &[(&str, &str)] = &[
        ("ctl_body_type",
         "template <class T> int g(T) { return sizeof(typename T::X); }\nint u = g(n::S{});\n"),
        ("ctl_body_type_ai",
         "template <class T> int g(T) { typename AI<typename T::X>::type v = 0; return v; }\nint u = g(n::S{});\n"),
        ("r2j_glambda_fn_tmpl_enable_if_nttp",
         "template <bool, class = void> struct EI {};\ntemplate <class U> struct EI<true, U> { using type = U; };\ntemplate <class P> int f() { auto g = []<class T, typename EI<(sizeof(typename T::X) > 0), int>::type = 0>(T) { return 1; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("r2k_glambda_fn_tmpl_default_type_typename",
         "template <class P> int f() { auto g = []<class T, class U = typename T::X>(T) { return 1; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("r2l_glambda_fn_tmpl_void_t",
         "template <class...> using void_t = void;\ntemplate <class P> int f() { auto g = []<class T, class = void_t<typename T::X>>(T) { return 1; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("r2l2_glambda_plain_fn_void_t_control",
         "template <class...> using void_t = void;\nint f() { auto g = []<class T, class = void_t<typename T::X>>(T) { return 1; }; return g(n::S{}); }\nint u = f();\n"),
        ("r2a_glambda_fn_tmpl_ai_nttp",
         "template <class P> int f() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("r2b_glambda_fn_tmpl_ai_default_type",
         "template <class P> int f() { auto g = []<class T, class U = typename AI<typename T::X>::type>(T) { return U{}; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("r2c_glambda_class_tmpl_ai_nttp",
         "template <class P> struct O { static int f() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); } };\nint u = O<int>::f();\n"),
        ("r2d_glambda_local_class_fn_tmpl_ai_nttp",
         "template <class P> int f() { struct L { static int k() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); } }; return L::k(); }\nint u = f<int>();\n"),
        ("r2e_glambda_nested_lambda_fn_tmpl_ai_nttp",
         "template <class P> int f() { auto o = [] { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); }; return o(); }\nint u = f<int>();\n"),
        ("r2f_glambda_var_tmpl_init_ai_nttp",
         "template <class P> auto vg = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; };\nint u = vg<int>(n::S{});\n"),
        ("r2g_glambda_plain_fn_ai_nttp_control",
         "int f() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); }\nint u = f();\n"),
        ("r2h_explicit_spec_enclosing_ai_nttp",
         "template <class A> struct O {};\ntemplate <> struct O<int> { template <class T, typename AI<typename T::X>::type V = 0> static int g(T) { return V; } };\nint u = O<int>::g(n::S{});\n"),
        ("r2i_glambda_fn_tmpl_ai_nttp_dependent_on_P",
         "template <class P> int f() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(P{}); }\nint u = f<n::S>();\n"),
    ];
    for &(name, body) in cases {
        let main = format!("{H2}{body}");
        run(name, &[("main.cpp", &main)], &[]);
    }
    let zcases: &[(&str, &str)] = &[
        ("r2z1_ttp_default_top",
         "template <class T, template <class> class TT = T::template Z> struct TD { TT<int> m; };\nTD<n::S> td;\n"),
        ("r2z2_ttp_default_fn_top",
         "template <class T, template <class> class TT = T::template Z> int tf(T) { return sizeof(TT<int>); }\nint u = tf(n::S{});\n"),
        ("r2z3_ttp_default_member_of_class_tmpl",
         "template <class P> struct O { template <class T, template <class> class TT = T::template Z> struct I { TT<int> m; }; };\nO<int>::I<n::S> i;\n"),
        ("r2z4_ttp_default_alias",
         "template <class T, template <class> class TT = T::template Z> using TA = int;\nTA<n::S> u = 0;\n"),
    ];
    for &(name, body) in zcases {
        let main = format!("{HZ}{body}");
        run_with(name, &[("main.cpp", &main)], &[], &rename_tmpl_rule(), "Z");
        run_with(&format!("{name}_classkind"), &[("main.cpp", &main)], &[], &rename_member_rule("n", "S", "h", "Z"), "Z");
    }
}

#[test]
fn zz_review231_debug_holders() {
    let cases: &[(&str, &str)] = &[
        ("r2a", "template <class P> int f() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); }\nint u = f<int>();\n"),
        ("r2c", "template <class P> struct O { static int f() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); } };\nint u = O<int>::f();\n"),
        ("top", "template <class T, typename AI<typename T::X>::type V = 0> int g(T) { return V; }\nint u = g(n::S{});\n"),
        ("M3", "template <class P> struct O { template <class T, typename AI<typename T::X>::type V = 0> static int g(T) { return V; } };\nint u = O<int>::g(n::S{});\n"),
    ];
    for &(name, body) in cases {
        let main = format!("{H2}{body}").replace("MEMBER", "X");
        let files = [("main.cpp", main.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            let ast = p.ast;
            let refs = &ast.written_refs;
            for (id, r) in refs.iter() {
                if r.flags & REF_DEPENDENT == 0 || refs.specs_of(id).count() != 0 {
                    continue;
                }
                let lc = p.sm.line_col(r.range.lo).map_or((0, 0), |l| (l.line, l.col));
                println!("DBG {name} entry {}:{} enclosing={:?}", lc.0, lc.1, r.enclosing.map(|e| ast.decls.get(e).kind()));
                for &h in refs.holders(id) {
                    let mut chain = Vec::new();
                    let mut x = Some(h);
                    for _ in 0..8 {
                        let Some(c) = x else { break };
                        chain.push(format!(
                            "{:?}[dctx={} dt={} rec={} lex={:?}]",
                            ast.decls.get(c).kind(),
                            ast.decls.get(c).has(slip_kiln::kiln::ast::decl::DeclFlags::DEPENDENT_CTX),
                            ast.described_template(c).is_some(),
                            ast.decls.record(c).is_some(),
                            ast.decls.lexical_ctx(c).map(|l| ast.decls.get(l).kind())
                        ));
                        x = ast.decls.get(c).ctx();
                    }
                    let spans: Vec<String> = [Some(h), ast.described_template(h)]
                        .into_iter()
                        .flatten()
                        .filter_map(|t| ast.template_info(t))
                        .map(|i| {
                            let l = ast.templates.param_list(i.params);
                            let a = p.sm.line_col(l.l_angle).map_or(0, |x| x.col);
                            let b = p.sm.line_col(l.r_angle).map_or(0, |x| x.col);
                            format!("{a}-{b}")
                        })
                        .collect();
                    println!("   holder chain {} spans {spans:?}", chain.join(" <- "));
                }
            }
            // instances whose instantiated_from chain reaches a holder
            for d in ast.decls.ids() {
                if let Some(pf) = ast.instantiated_from(d) {
                    let k = ast.decls.get(d).kind();
                    if matches!(k, slip_kiln::kiln::ast::decl::DeclKind::CXXMethod | slip_kiln::kiln::ast::decl::DeclKind::FunctionTemplate | slip_kiln::kiln::ast::decl::DeclKind::CXXRecord) {
                        println!("   inst {:?} {:?} <- {:?} {:?}", k, d, ast.decls.get(pf).kind(), pf);
                    }
                }
            }
        })
        .expect("parses");
    }
}

#[test]
fn zz_review231_debug_deptmpl() {
    let hz = "struct Base { template <class> struct Z { int m; }; };\nnamespace n { struct S : Base { template <class> struct Z { int m; }; }; }\ntemplate <class> struct AI { using type = int; };\n";
    let cases: &[(&str, &str)] = &[
        ("nttp_fn", "template <class T, typename AI<typename T::template Z<int>>::type V = 0> int f(T) { return V; }\nint u = f(n::S{});\n"),
        ("default_alias", "template <class T, class U = typename T::template Z<int>> using TA3 = int;\nTA3<n::S> u = 0;\n"),
        ("ttp_default_alias", "template <class T, template <class> class TT = T::template Z> using TA = int;\nTA<n::S> u = 0;\n"),
        ("body_control", "template <class T> int g(T) { typename T::template Z<int> z; return z.m; }\nint u = g(n::S{});\n"),
    ];
    for &(name, body) in cases {
        let main = format!("{hz}{body}");
        let files = [("main.cpp", main.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let ast = p.ast;
            let refs = &ast.written_refs;
            for (id, r) in refs.iter() {
                let lc = p.sm.line_col(r.range.lo).map_or((0, 0), |l| (l.line, l.col));
                if lc.0 < 4 { continue; }
                let ent = r.entity.map(|e| format!("{:?}", ast.decls.get(e).kind()));
                let specs: Vec<String> = refs.specs_of(id).map(|(_, s)| format!("{:?}", s.entity.map(|e| ast.decls.get(e).kind()))).collect();
                println!("DT {name} {}:{} flags={:#x} role={:?} ent={ent:?} specs={specs:?}", lc.0, lc.1, r.flags, r.role);
            }
        })
        .expect("parses");
    }
}
