//! Review 231 b probes (not for merge). Per case: the `specs_of` counts of
//! every `REF_DEPENDENT` entry (line:col=rows), the `spec_misses()` count,
//! and the verdict of the wrong image (post renames `n::S::X` (or `Z`) to
//! `h`, so `T::X` finds `Base::X`), with causes on both sides.

#![allow(clippy::too_many_lines, missing_docs, reason = "probe")]

use std::collections::BTreeMap;

use slip_digest::{Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::REF_DEPENDENT;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::VerdictKind;
use slip_verify::compare::{Exemptions, compare_groups, verdict};

fn rename_member_rule(kind: KeyKind, post_member: &str, pre_member: &str) -> RuleTable {
    let ns_key = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"n".to_vec()),
        disc: None,
    }
    .id();
    let cls_key = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key),
        name: Name::Identifier(b"S".to_vec()),
        disc: None,
    }
    .id();
    let rule = Rule {
        parent: Parent::Unit(cls_key),
        kind,
        name: Name::Identifier(post_member.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(cls_key),
        to_name: Name::Identifier(pre_member.as_bytes().to_vec()),
    };
    RuleTable::new(vec![rule]).expect("valid rule table")
}

fn digest_cpp(
    files: &[(&str, &str)],
    rules: &RuleTable,
    counts: Option<&mut (Vec<String>, usize)>,
) -> Result<Output, String> {
    let snippet = Snippet { files, main: "main.cpp", include: &[""], std: "c++20" };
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
                    c.0.push(format!("{}:{}={}", lc.0, lc.1, refs.specs_of(id).count()));
                }
            }
            c.1 = refs.spec_misses().len();
        }
        let ro_fn = |_f: slip_kiln::kiln::source::FileId| false;
        let path = |f: slip_kiln::kiln::source::FileId| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&ro_fn),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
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

fn causes(o: &Output) -> Vec<String> {
    let names: BTreeMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    o.causes
        .iter()
        .map(|(k, c)| format!("{}:{c:?}", names.get(k).copied().unwrap_or("?")))
        .collect()
}

/// Returns `true` when the wrong image verifies.
fn run(name: &str, src: &str, kind: KeyKind, member: &str) -> bool {
    let rule = rename_member_rule(kind, "h", member);
    let pre_s = src.replace("MEMBER", member);
    let post_s = src.replace("MEMBER", "h");
    let mut counts = (Vec::new(), 0);
    let empty = RuleTable::empty();
    let pre = match digest_cpp(&[("main.cpp", &pre_s)], &empty, Some(&mut counts)) {
        Ok(o) => o,
        Err(e) => {
            println!("PROBE {name}: PRE PARSE ERROR {e}");
            return false;
        }
    };
    let post = match digest_cpp(&[("main.cpp", &post_s)], &rule, None) {
        Ok(o) => o,
        Err(e) => {
            println!("PROBE {name}: POST PARSE ERROR {e}");
            return false;
        }
    };
    let pg: Vec<&Group> = pre.digests.groups.iter().collect();
    let qg: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pg, &qg, &Exemptions::default()).expect("comparable");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let names: BTreeMap<Digest, &str> =
        pre.names.iter().chain(post.names.iter()).map(|(k, n)| (*k, n.as_str())).collect();
    let f: Vec<String> = v
        .findings
        .iter()
        .map(|f| {
            format!("{:?} {}", f.kind, f.key.and_then(|k| names.get(&k).copied()).unwrap_or("?"))
        })
        .collect();
    let bad = v.kind == VerdictKind::Verified;
    let has_miss_cause = causes(&pre).iter().any(|c| c.contains("spec-row-miss"));
    let dropped = counts.1 > 0 && !has_miss_cause;
    let flag = match (bad, dropped) {
        (true, true) => "  <== VERIFIED WRONG IMAGE  <== DROPPED MISS",
        (true, false) => "  <== VERIFIED WRONG IMAGE",
        (false, true) => "  <== DROPPED MISS",
        (false, false) => "",
    };
    println!(
        "PROBE {name}: dep-entries [{}] misses {} verdict {:?}{flag}\n   findings {f:?}\n   pre-causes {:?}\n   post-causes {:?}",
        counts.0.join(" "),
        counts.1,
        v.kind,
        causes(&pre),
        causes(&post)
    );
    bad
}

/// `Base::X` / `Base::Z` exist; `n::S` declares `MEMBER` (X or Z) in pre and
/// `h` in post, so the post's `T::X` (`T::template Z`) finds `Base`'s.
const HX: &str = "struct Base { struct X { int m; }; template <class> struct Z { int m; }; };\n\
namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
template <class T, class U> concept C = sizeof(U) > 0;\n\
template <class...> using void_t = void;\n\
template <class> struct AI { using type = int; };\n";

const HZ: &str = "struct Base { struct X { int m; }; template <class> struct Z { int m; }; };\n\
namespace n { struct S : Base { template <class> struct MEMBER { int m; }; }; }\n\
template <class T, class U> concept C = sizeof(U) > 0;\n\
template <class...> using void_t = void;\n";

#[test]
fn zz_review231c_b_probes() {
    // (name, body, uses Z?)
    let cases: &[(&str, &str, bool)] = &[
        // ---- PR #80 V1 (TTP default in alias / concept head) ----
        ("v1_ttp_default_alias",
         "template <class T, template <class> class TT = T::template Z> using TA = int;\nTA<n::S> u = 0;\n", true),
        ("v1_ttp_default_concept",
         "template <class T, template <class> class TT = T::template Z> concept CC = sizeof(T) > 0;\nbool u = CC<n::S>;\n", true),
        ("v1_ttp_default_fn",
         "template <class T, template <class> class TT = T::template Z> int tf() { return 0; }\nint u = tf<n::S>();\n", true),
        ("v1_ttp_default_var",
         "template <class T, template <class> class TT = T::template Z> int tv = 0;\nint u = tv<n::S>;\n", true),
        ("v1_ttp_default_class_unused_member",
         "template <class T, template <class> class TT = T::template Z> struct TC { };\nTC<n::S> u;\n", true),
        ("v1_ttp_default_member_alias",
         "template <class P> struct O { template <class T, template <class> class TT = T::template Z> using TA = int; };\nO<int>::TA<n::S> u = 0;\n", true),
        ("v1_ttp_default_guide",
         "template <class T> struct D { D(T) {} };\ntemplate <class T, template <class> class TT = T::template Z> D(T) -> D<T>;\nD d{n::S{}};\n", true),
        // ---- PR #80 V2 (generic lambda head in templated contexts) ----
        ("v2_glambda_void_t_fn_tmpl",
         "template <class P> int f() { auto g = []<class T, class = void_t<typename T::X>>(T) { return 1; }; return g(n::S{}); }\nint u = f<int>();\n", false),
        ("v2_glambda_ai_fn_tmpl",
         "template <class P> int f() { auto g = []<class T, class = typename AI<typename T::X>::type>(T) { return 1; }; return g(n::S{}); }\nint u = f<int>();\n", false),
        ("v2_glambda_nttp_fn_tmpl",
         "template <class P> int f() { auto g = []<class T, typename T::X *Q = nullptr>(T) { return 0; }; return g(n::S{}); }\nint u = f<int>();\n", false),
        ("v2_glambda_bool_fn_tmpl",
         "template <class P> int f() { auto g = []<class T, bool B = (sizeof(typename T::X) > 0)>(T) { return B; }; return g(n::S{}); }\nint u = f<int>();\n", false),
        ("v2_glambda_class_tmpl",
         "template <class P> struct O { static int f() { auto g = []<class T, class = void_t<typename T::X>>(T) { return 1; }; return g(n::S{}); } };\nint u = O<int>::f();\n", false),
        ("v2_glambda_var_tmpl_init",
         "template <class P> int vf = []<class T, class = void_t<typename T::X>>(T) { return 1; }(n::S{});\nint u = vf<int>;\n", false),
        ("v2_glambda_plain_fn_control",
         "int f() { auto g = []<class T, class = void_t<typename T::X>>(T) { return 1; }; return g(n::S{}); }\nint u = f();\n", false),
        ("v2_glambda_requires_fn_tmpl",
         "template <class P> int f() { auto g = []<class T> requires (sizeof(typename T::X) > 0) (T) { return 1; }; return g(n::S{}); }\nint u = f<int>();\n", false),
        ("v2_glambda_type_constraint_fn_tmpl",
         "template <class P> int f() { auto g = []<C<int> T, C<typename T::X> U = int>(T) { return 1; }; return g(n::S{}); }\nint u = f<int>();\n", false),
        // ---- head kinds: defaults ----
        ("k_class_default_type",
         "template <class T, class U = typename T::X> struct KD { };\nKD<n::S> u;\n", false),
        ("k_class_default_void_t",
         "template <class T, class = void_t<typename T::X>> struct KD { };\nKD<n::S> u;\n", false),
        ("k_fn_default_type",
         "template <class T, class = void_t<typename T::X>> int fd(T) { return 0; }\nint u = fd(n::S{});\n", false),
        ("k_var_default_type",
         "template <class T, class = void_t<typename T::X>> int vd = 0;\nint u = vd<n::S>;\n", false),
        ("k_alias_default_void_t",
         "template <class T, class = void_t<typename T::X>> using AD = int;\nAD<n::S> u = 0;\n", false),
        ("k_concept_default_void_t",
         "template <class T, class = void_t<typename T::X>> concept CD = sizeof(T) > 0;\nbool u = CD<n::S>;\n", false),
        ("k_concept_nttp_default",
         "template <class T, int N = sizeof(typename T::X)> concept CN = N > 0;\nbool u = CN<n::S>;\n", false),
        ("k_alias_nttp_default",
         "template <class T, int N = sizeof(typename T::X)> using AN = int;\nAN<n::S> u = 0;\n", false),
        ("k_concept_body",
         "template <class T> concept CB = sizeof(typename T::X) > 0;\nbool u = CB<n::S>;\n", false),
        ("k_concept_body_requires_expr",
         "template <class T> concept CR = requires { typename T::X; };\nbool u = CR<n::S>;\n", false),
        ("k_concept_used_as_constraint",
         "template <class T> concept CR = requires { typename T::X; };\ntemplate <CR T> int cf(T) { return 0; }\nint u = cf(n::S{});\n", false),
        ("k_class_requires_clause",
         "template <class T> requires (sizeof(typename T::X) > 0) struct RC { };\nRC<n::S> u;\n", false),
        ("k_var_requires_clause",
         "template <class T> requires (sizeof(typename T::X) > 0) int rv = 0;\nint u = rv<n::S>;\n", false),
        ("k_alias_requires_clause",
         "template <class T> requires (sizeof(typename T::X) > 0) using RA = int;\nRA<n::S> u = 0;\n", false),
        ("k_type_constraint_on_type_param_fn",
         "template <class T, C<typename T::X> U = int> int tcf(T) { return 0; }\nint u = tcf(n::S{});\n", false),
        ("k_type_constraint_on_type_param_alias",
         "template <class T, C<typename T::X> U = int> using TCA = int;\nTCA<n::S> u = 0;\n", false),
        ("k_type_constraint_on_type_param_class",
         "template <class T, C<typename T::X> U = int> struct TCC { };\nTCC<n::S> u;\n", false),
        ("k_constrained_auto_nttp_alias",
         "template <class T, C<typename T::X> auto V = 0> using CAA = int;\nCAA<n::S> u = 0;\n", false),
        ("k_constrained_auto_param_fn",
         "template <class T> int caf(T, C<typename T::X> auto) { return 0; }\nint u = caf(n::S{}, 1);\n", false),
        ("k_constrained_auto_var",
         "template <class T> int cav() { C<typename T::X> auto x = 1; return x; }\nint u = cav<n::S>();\n", false),
        ("k_nttp_type_concept",
         "template <class T, typename T::X *P = nullptr> concept NTC = sizeof(T) > 0;\nbool u = NTC<n::S>;\n", false),
        // ---- deduction guides ----
        ("g_user_guide_default",
         "template <class T> struct D { D(T) {} };\ntemplate <class T, class = void_t<typename T::X>> D(T) -> D<T>;\nD d{n::S{}};\n", false),
        ("g_user_guide_requires",
         "template <class T> struct D { D(T) {} };\ntemplate <class T> requires (sizeof(typename T::X) > 0) D(T) -> D<T>;\nD d{n::S{}};\n", false),
        ("g_user_guide_explicit",
         "template <class T> struct DE { T t; };\ntemplate <class T> explicit(sizeof(typename T::X) > 0) DE(T) -> DE<T>;\nDE de{n::S{}};\n", false),
        ("g_implicit_guide_default",
         "template <class T, class = void_t<typename T::X>> struct D { D(T) {} };\nD d{n::S{}};\n", false),
        ("g_implicit_guide_ctor_default",
         "template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} };\nD d{1, n::S{}};\n", false),
        ("g_implicit_guide_explicit_ctor",
         "template <class T> struct G { explicit(sizeof(typename T::X) > 0) G(T) {} };\nG g{n::S{}};\n", false),
        ("g_alias_guide_default",
         "template <class T, class V> struct G2 { G2(T, V) {} };\ntemplate <class T, class V, class = void_t<typename T::X>> G2(T, V) -> G2<T, V>;\ntemplate <class V> using GA = G2<n::S, V>;\nGA ga{n::S{}, 1};\n", false),
        ("g_alias_guide_explicit",
         "template <class T, class V> struct G2 { explicit(sizeof(typename T::X) > 0) G2(T, V) {} };\ntemplate <class V> using GA = G2<n::S, V>;\nGA ga{n::S{}, 1};\n", false),
        ("g_alias_guide_alias_default",
         "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n", false),
        // ---- member templates ----
        ("m_member_fn_default",
         "template <class P> struct O { template <class T, class = void_t<typename T::X>> static int g(T) { return 0; } };\nint u = O<int>::g(n::S{});\n", false),
        ("m_member_alias_default",
         "template <class P> struct O { template <class T, class = void_t<typename T::X>> using A = int; };\nO<int>::A<n::S> u = 0;\n", false),
        ("m_member_var_default",
         "template <class P> struct O { template <class T, class = void_t<typename T::X>> static constexpr int v = 0; };\nint u = O<int>::v<n::S>;\n", false),
        ("m_member_class_default",
         "template <class P> struct O { template <class T, class = void_t<typename T::X>> struct I { }; };\nO<int>::I<n::S> u;\n", false),
        ("m_member_alias_ttp_default",
         "template <class P> struct O { template <class T, template <class> class TT = T::template Z> using A = int; };\nO<int>::A<n::S> u = 0;\n", true),
        ("m_member_alias_nttp_default",
         "template <class P> struct O { template <class T, int N = sizeof(typename T::X)> using A = int; };\nO<int>::A<n::S> u = 0;\n", false),
        ("m_member_fn_requires",
         "template <class P> struct O { template <class T> requires (sizeof(typename T::X) > 0) static int g(T) { return 0; } };\nint u = O<int>::g(n::S{});\n", false),
        ("m_nontemplate_member_requires",
         "template <class T> struct O { static int g() requires (sizeof(typename T::X) > 0) { return 0; } };\nint u = O<n::S>::g();\n", false),
        ("m_member_concept_via_nested",
         "template <class T> concept CR = requires { typename T::X; };\ntemplate <class P> struct O { template <class T> requires requires { requires CR<T>; } static int g(T) { return 0; } };\nint u = O<int>::g(n::S{});\n", false),
        // ---- partial specialisation / misc ----
        ("p_partial_spec_args",
         "template <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\nint u = PS<n::S>::v;\n", false),
        ("p_var_partial_spec_args",
         "template <class T, class = void> constexpr int pv = 0;\ntemplate <class T> constexpr int pv<T, void_t<typename T::X>> = 0;\nint u = pv<n::S>;\n", false),
        ("p_pack_default",
         "template <class... T> struct PK { template <class = void_t<typename T::X...>> static int g() { return 0; } };\nint u = PK<n::S>::g();\n", false),
        ("p_alias_in_alias_default",
         "template <class T, class = void_t<typename T::X>> using AD = int;\ntemplate <class T> using AD2 = AD<T>;\nAD2<n::S> u = 0;\n", false),
        ("p_alias_used_in_fn_tmpl",
         "template <class T, class = void_t<typename T::X>> using AD = int;\ntemplate <class T> int g() { AD<T> a = 0; return a; }\nint u = g<n::S>();\n", false),
        ("p_concept_in_fn_tmpl_body",
         "template <class T, class = void_t<typename T::X>> concept CD = sizeof(T) > 0;\ntemplate <class T> bool g() { return CD<T>; }\nbool u = g<n::S>();\n", false),
        ("p_ttp_default_alias_in_fn_tmpl",
         "template <class T, template <class> class TT = T::template Z> using TA = int;\ntemplate <class T> int g() { TA<T> a = 0; return a; }\nint u = g<n::S>();\n", true),
        // ---- review 231b: other Kiln "check" frames (spec/ast.md 18.9.2 last para) ----
        ("c1_partial_spec_constraint",
         "template <class T> struct PC { static constexpr int v = 0; };\ntemplate <class T> requires (sizeof(typename T::X) > 0) struct PC<T> { static constexpr int v = 0; };\nint u = PC<n::S>::v;\n", false),
        ("c2_partial_spec_args_member_of_class_tmpl",
         "template <class P> struct O { template <class T, class = void> struct PS { static constexpr int v = 0; }; template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; }; };\nint u = O<int>::PS<n::S>::v;\n", false),
        ("c3_partial_spec_args_used_in_fn_tmpl",
         "template <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\ntemplate <class T> int g() { return PS<T>::v; }\nint u = g<n::S>();\n", false),
        ("c4_partial_spec_body_control",
         "template <class T, class = void> struct PS { static constexpr int v = 0; };\ntemplate <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = sizeof(typename T::X); };\nint u = PS<n::S>::v;\n", false),
        ("c5_ttp_arg_matching",
         "template <class T, class = void_t<typename T::X>> struct A2 { };\ntemplate <template <class> class TT> struct W { TT<n::S> m; };\nW<A2> w;\n", false),
        ("c6_alias_ctad_explicit_args_control",
         "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\nGA3<n::S> ga{n::S{}};\n", false),
        ("c7_class_ctad_default_used",
         "template <class T, class = void_t<typename T::X>> struct D { D(T) {} };\nD d{n::S{}};\n", false),
        // ---- review 231b: alias-template CTAD (no row, no miss) ----
        ("ag1_alias_ctad_requires",
         "template <class T> struct G3 { G3(T) {} };\ntemplate <class T> requires (sizeof(typename T::X) > 0) using GA3 = G3<T>;\nGA3 ga{n::S{}};\n", false),
        ("ag2_alias_ctad_nttp_default",
         "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, int N = sizeof(typename T::X)> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n", false),
        ("ag4_alias_ctad_alias_of_alias",
         "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> using GA3 = G3<T>;\ntemplate <class T> using GA4 = GA3<T>;\nGA4 ga{n::S{}};\n", false),
        ("ag6_alias_ctad_rhs_dependent",
         "template <class P1, class P2> struct G4 { G4(P2) {} };\ntemplate <class T> using GA4 = G4<void_t<typename T::X>, T>;\nGA4 g{n::S{}};\n", false),
        ("ag8_alias_rhs_dependent_explicit_args_control",
         "template <class P1, class P2> struct G4 { G4(P2) {} };\ntemplate <class T> using GA4 = G4<void_t<typename T::X>, T>;\nGA4<n::S> g{n::S{}};\n", false),
        ("ag9_user_guide_default_via_alias",
         "template <class T> struct G3 { G3(T) {} };\ntemplate <class T, class = void_t<typename T::X>> G3(T) -> G3<T>;\ntemplate <class T> using GA3 = G3<T>;\nGA3 ga{n::S{}};\n", false),
        // ---- review 231b: implicit guide of a ctor template, miss dropped ----
        ("gic2_implicit_guide_ctor_tmpl_default_nontemplate_ctor_wins",
         "template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} D(int, n::S) {} };\nD d{1, n::S{}};\n", false),
        // ---- spec_misses wiring: macro-written dependent names (row 97) ----
        ("miss_member_fn_of_class_tmpl",
         "#define MX(a) a\ntemplate <class T> struct MS { int g(MX(typename T::X) *) { return 2; } };\nint u = MS<n::S>{}.g(nullptr);\n", false),
        ("miss_fn_tmpl_body",
         "#define MX(a) a\ntemplate <class T> int mf() { MX(typename T::X) *p = nullptr; return p ? 1 : 0; }\nint u = mf<n::S>();\n", false),
        ("miss_fn_tmpl_sizeof",
         "#define MX(a) a\ntemplate <class T> int mf() { return sizeof(MX(typename T::X)); }\nint u = mf<n::S>();\n", false),
        ("miss_alias_tmpl",
         "#define MX(a) a\ntemplate <class T> using AM = void_t<MX(typename T::X)>;\nAM<n::S> *u = nullptr;\n", false),
        ("miss_alias_default",
         "#define MX(a) a\ntemplate <class T, class = void_t<MX(typename T::X)>> using AM = int;\nAM<n::S> u = 0;\n", false),
        ("miss_concept_body",
         "#define MX(a) a\ntemplate <class T> concept CM = sizeof(MX(typename T::X)) > 0;\nbool u = CM<n::S>;\n", false),
        ("miss_var_tmpl",
         "#define MX(a) a\ntemplate <class T> int vm = sizeof(MX(typename T::X));\nint u = vm<n::S>;\n", false),
        ("miss_glambda_in_fn_tmpl",
         "#define MX(a) a\ntemplate <class P> int f() { auto g = [](auto t) { return sizeof(MX(typename decltype(t)::X)); }; return g(n::S{}); }\nint u = f<int>();\n", false),
        ("miss_glambda_plain",
         "#define MX(a) a\nint f() { auto g = [](auto t) { return sizeof(MX(typename decltype(t)::X)); }; return g(n::S{}); }\nint u = f();\n", false),
        ("miss_local_class_in_fn_tmpl",
         "#define MX(a) a\ntemplate <class T> int f() { struct L { static int k() { return sizeof(MX(typename T::X)); } }; return L::k(); }\nint u = f<n::S>();\n", false),
        ("miss_default_arg",
         "#define MX(a) a\ntemplate <class T> int f(int k = sizeof(MX(typename T::X))) { return k; }\nint u = f<n::S>();\n", false),
        ("miss_fn_tmpl_default_tparam",
         "#define MX(a) a\ntemplate <class T, class = void_t<MX(typename T::X)>> int f(T) { return 0; }\nint u = f(n::S{});\n", false),
        ("miss_class_default_tparam",
         "#define MX(a) a\ntemplate <class T, class = void_t<MX(typename T::X)>> struct CDM { };\nCDM<n::S> u;\n", false),
        ("miss_static_member_init",
         "#define MX(a) a\ntemplate <class T> struct SM { static const int v; };\ntemplate <class T> const int SM<T>::v = sizeof(MX(typename T::X));\nint u = SM<n::S>::v;\n", false),
        ("miss_nsdmi",
         "#define MX(a) a\ntemplate <class T> struct NM { int v = sizeof(MX(typename T::X)); };\nint u = NM<n::S>{}.v;\n", false),
        ("miss_guide",
         "#define MX(a) a\ntemplate <class T> struct D { D(T) {} };\ntemplate <class T, class = void_t<MX(typename T::X)>> D(T) -> D<T>;\nD d{n::S{}};\n", false),
        ("miss_implicit_guide",
         "#define MX(a) a\ntemplate <class T, class = void_t<MX(typename T::X)>> struct D { D(T) {} };\nD d{n::S{}};\n", false),
        ("miss_member_tmpl_of_class_tmpl",
         "#define MX(a) a\ntemplate <class P> struct O { template <class T> static int g(T) { return sizeof(MX(typename T::X)); } };\nint u = O<int>::g(n::S{});\n", false),
        ("miss_unused_specialisation_decl",
         "#define MX(a) a\ntemplate <class T> struct MS { MX(typename T::X) *p; };\nMS<n::S> *u = nullptr;\nint k = sizeof(MS<n::S>);\n", false),
        ("p_ttp_default_concept_constraint",
         "template <class T, template <class> class TT = T::template Z> concept CC = sizeof(T) > 0;\ntemplate <CC T> int g(T) { return 0; }\nint u = g(n::S{});\n", true),
    ];
    let mut bad = Vec::new();
    for &(name, body, z) in cases {
        let (h, kind, member) =
            if z { (HZ, KeyKind::ClassTemplate, "Z") } else { (HX, KeyKind::Class, "X") };
        if run(name, &format!("{h}{body}"), kind, member) {
            bad.push(name);
        }
    }
    println!("VERIFIED WRONG IMAGES: {bad:?}");
}

fn dump_misses(name: &str, src: &str) {
    let snippet = Snippet { files: &[("main.cpp", src)], main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let ast = p.ast;
        for m in ast.written_refs.spec_misses() {
            let n = ast.decls.get(m.spec);
            let lc = p.sm.line_col(m.at).map_or((0, 0), |l| (l.line, l.col));
            let from = ast.instantiated_from(m.spec).map(|f| format!("{:?}", ast.decls.get(f).kind()));
            println!(
                "MISS {name}: at {}:{} spec {:?} kind {:?} implicit {} spec_info {} from {from:?}",
                lc.0,
                lc.1,
                m.spec,
                n.kind(),
                n.has(slip_kiln::kiln::ast::decl::DeclFlags::IMPLICIT),
                ast.spec_info(m.spec).is_some()
            );
        }
    })
    .expect("parses");
}

#[test]
fn zz_review231c_b_misses() {
    let h = HX.replace("MEMBER", "X");
    for (name, body) in [
        ("g_implicit_guide_ctor_default", "template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} };\nD d{1, n::S{}};\n"),
        ("g_implicit_guide_ctor_default_nonctad", "template <class T> struct D { template <class U, class = void_t<typename U::X>> D(T, U) {} };\nD<int> d{1, n::S{}};\n"),
        ("miss_guide_ctor_tmpl_macro", "#define MX(a) a\ntemplate <class T> struct D { template <class U, class = void_t<MX(typename U::X)>> D(T, U) {} };\nD d{1, n::S{}};\n"),
    ] {
        dump_misses(name, &format!("{h}{body}"));
    }
}

#[test]
fn zz_review231c_b_one() {
    let Ok(name) = std::env::var("ZZ_ONE") else { return };
    let body = std::env::var("ZZ_BODY").expect("body");
    let z = std::env::var("ZZ_Z").is_ok();
    let (h, kind, member) =
        if z { (HZ, KeyKind::ClassTemplate, "Z") } else { (HX, KeyKind::Class, "X") };
    run(&name, &format!("{h}{body}"), kind, member);
}
