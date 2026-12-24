//! Permanent tests for WP-231: template-head, alias-template, and
//! placeholder-constraint entries read Kiln's per-specialisation `SpecRef`
//! rows (`specs_of(entry)`) instead of failing closed on unused or unrowed
//! entries, backed by Kiln's `WrittenRefs::spec_misses()` completeness
//! backstop (WP-3919/WP-3920 at pin `ad39b2f43`). Kiln ledger row 78
//! (synthesized alias deduction guide whose dependent `explicit(expr)`
//! became non-dependent during synthesis) had a guard, G1, until Kiln
//! WP-4189 rowed it (deleted at WP-231's merge round).

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "integration test suite with multi-case C++ fixtures"
)]

mod common;

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::REF_DEPENDENT;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

const SPEC_MISS_CAUSE: Cause = Cause::Unsupported("kiln/spec-row-miss");
const LOCAL_SATISFACTION: (&str, Cause) =
    ("<substitution local>", Cause::Unaccounted("substitution/local"));
/// Kiln WP-5087 (Kiln `spec/ast.md` §18.14.12) gives a substitution row
/// recorded with no key to link to its `unkeyed` mark: the NTTP
/// placeholder constraint's satisfaction charges one on both sides.
const UNKEYED_SATISFACTION: (&str, Cause) =
    ("<substitution unkeyed satisfaction>", Cause::Unaccounted("substitution/unkeyed"));
/// The same for the NTTP type of a template template parameter's head.
const UNKEYED_NTTP_TYPE: (&str, Cause) =
    ("<substitution unkeyed nttp_type>", Cause::Unaccounted("substitution/unkeyed"));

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

fn rename_member_template_rule(
    ns: &str,
    cls: &str,
    post_member: &str,
    pre_member: &str,
) -> RuleTable {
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
        kind: KeyKind::ClassTemplate,
        name: Name::Identifier(post_member.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(cls_key),
        to_name: Name::Identifier(pre_member.as_bytes().to_vec()),
    };
    RuleTable::new(vec![rule]).expect("valid rule table")
}

fn relocate_ns_rule(post_ns: &str, pre_ns: &str) -> RuleTable {
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(post_ns.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(pre_ns.as_bytes().to_vec()),
    };
    RuleTable::new(vec![rule]).expect("valid rule table")
}

fn digest_cpp(
    files: &[(&str, &str)],
    main: &str,
    rules: &RuleTable,
    read_only_files: &[&str],
) -> Output {
    let snippet = Snippet { files, main, include: &[""], std: "c++20" };
    let mut out = None;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "parse errors in {main}: {}", p.diagnostics);
        let ro_set: Vec<String> = read_only_files.iter().map(|s| (*s).to_owned()).collect();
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
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        out = Some(digest(&input, &opts));
    })
    .expect("snippet parses");
    out.expect("digest produced")
}

#[derive(Debug)]
struct PairResult {
    verdict_kind: VerdictKind,
    finding_kinds: Vec<(FindingKind, String)>,
    pre_causes: Vec<(String, Cause)>,
    post_causes: Vec<(String, Cause)>,
}

fn compare_pair(
    pre_files: &[(&str, &str)],
    post_files: &[(&str, &str)],
    main: &str,
    rules: &RuleTable,
    ro: &[&str],
) -> PairResult {
    let empty = RuleTable::empty();
    let pre = digest_cpp(pre_files, main, &empty, ro);
    let post = digest_cpp(post_files, main, rules, ro);
    let pre_groups: Vec<&Group> = pre.digests.groups.iter().collect();
    let post_groups: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pre_groups, &post_groups, &Exemptions::default())
        .expect("comparable digests");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let pre_names: BTreeMap<Digest, &str> =
        pre.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    let post_names: BTreeMap<Digest, &str> =
        post.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    let finding_kinds: Vec<_> = v
        .findings
        .iter()
        .map(|f| {
            let n = f
                .key
                .and_then(|k| pre_names.get(&k).or_else(|| post_names.get(&k)).copied())
                .unwrap_or("<unnamed>")
                .to_owned();
            (f.kind, n)
        })
        .collect();
    let pre_causes: Vec<_> = pre
        .causes
        .iter()
        .map(|(k, c)| (pre_names.get(k).copied().unwrap_or("<unnamed>").to_owned(), *c))
        .collect();
    let post_causes: Vec<_> = post
        .causes
        .iter()
        .map(|(k, c)| (post_names.get(k).copied().unwrap_or("<unnamed>").to_owned(), *c))
        .collect();
    PairResult { verdict_kind: v.kind, finding_kinds, pre_causes, post_causes }
}

fn assert_substitution_causes(
    case: &str,
    got: &PairResult,
    pre: Option<(&str, Cause)>,
    post: Option<(&str, Cause)>,
) {
    assert_substitution_cause_lists(case, got, pre.as_slice(), post.as_slice());
}

fn assert_substitution_cause_lists(
    case: &str,
    got: &PairResult,
    pre: &[(&str, Cause)],
    post: &[(&str, Cause)],
) {
    for (side, actual, expected) in
        [("pre", &got.pre_causes, pre), ("post", &got.post_causes, post)]
    {
        assert!(
            actual.iter().map(|(name, cause)| (name.as_str(), *cause)).eq(expected.iter().copied()),
            "{case} {side}: expected {expected:?}, got {got:?}"
        );
    }
    let mut findings: Vec<_> = got
        .finding_kinds
        .iter()
        .filter(|(kind, _)| {
            matches!(kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
        })
        .map(|(kind, name)| (*kind, name.as_str()))
        .collect();
    findings.sort_unstable_by_key(|&(_, name)| name);
    let mut expected: Vec<_> = pre
        .iter()
        .chain(post)
        .map(|&(name, _)| (FindingKind::DerivedIndeterminate, name))
        .collect();
    expected.sort_unstable_by_key(|&(_, name)| name);
    expected.dedup();
    assert_eq!(findings, expected, "{case}: {got:?}");
}

/// Pins the full WP-231 empirical matrix against Kiln `ad39b2f43`: all
/// head-entry, member-template (WP-3919), deduced-placeholder (WP-3920),
/// enclosing-class, and generic-lambda cases. Asserts exact `specs_of` counts
/// and zero `spec_misses()` on every single case.
#[test]
fn wp231_probe_matrix_all_cases() {
    let cases: &[(&str, &str, &[usize])] = &[
        // 1. NTTP type (top-level used & unused; 2-level member templates)
        (
            "1a_nttp_fn_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, typename T::X *P = nullptr> int f() { return 0; }\n\
             int u = f<n::S>();\n",
            &[1],
        ),
        (
            "1a_nttp_fn_unused",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, typename T::X *P = nullptr> int f() { return 0; }\n",
            &[0],
        ),
        (
            "1b_nttp_fn_adl_used",
            "namespace n { enum E { e0 }; int *mk(E); }\n\
             template <class T, decltype(mk(T{})) *P = nullptr> int np() { return 0; }\n\
             int u = np<n::E>();\n",
            &[1],
        ),
        (
            "1c_nttp_class_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, typename T::X *P = nullptr> struct KN { static constexpr auto p = P; };\n\
             auto u = KN<n::S>::p;\n",
            &[1],
        ),
        (
            "1d_nttp_var_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, typename T::X *P = nullptr> int vn = 0;\n\
             int u = vn<n::S>;\n",
            &[1],
        ),
        (
            "1e_nttp_alias_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, typename T::X *P = nullptr> using AN = int;\n\
             AN<n::S> u = 0;\n",
            &[1],
        ),
        // WP-3919: 2-level member templates now emit SpecRef rows
        (
            "1f_nttp_member_enable_if",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <bool, class = void> struct EI {};\n\
             template <class U> struct EI<true, U> { using type = U; };\n\
             template <class P> struct M2 { template <class T, typename EI<(sizeof(typename T::X) > 0), int>::type = 0> static int g(T) { return 0; } };\n\
             int u = M2<int>::g(n::S{});\n",
            &[1, 1],
        ),
        (
            "1g_nttp_member_fn_simple",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct M3 { template <class T, typename T::X *Q = nullptr> static int g(T) { return 0; } };\n\
             int u = M3<int>::g(n::S{});\n",
            &[1],
        ),
        (
            "1h_nttp_member_class",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct M4 { template <class T, typename T::X *Q = nullptr> struct Inner { int v = 0; }; };\n\
             M4<int>::Inner<n::S> m4;\n",
            &[1],
        ),
        (
            "1i_nttp_member_alias",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct M5 { template <class T, typename T::X *Q = nullptr> using Inner = int; };\n\
             M5<int>::Inner<n::S> m5 = 0;\n",
            &[1],
        ),
        (
            "1j_nttp_member_var",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct M6 { template <class T, typename T::X *Q = nullptr> static inline int inner = 0; };\n\
             int m6 = M6<int>::inner<n::S>;\n",
            &[1],
        ),
        (
            "1k_nttp_member_fn_expr",
            "namespace n { enum E { e0 }; int *mk(E); }\n\
             template <class P> struct M7 { template <class T, decltype(mk(T{})) *Q = nullptr> static int g(T) { return 0; } };\n\
             int m7 = M7<int>::g(n::E::e0);\n",
            &[1],
        ),
        (
            "1l_nttp_member_fn_dep_tmpl",
            "struct Base { template <class> struct Z { int m; }; };\n\
             namespace n { struct S : Base { template <class> struct Z { int m; }; }; }\n\
             template <class P> struct M8 { template <class T, typename T::template Z<int> *Q = nullptr> static int g(T) { return 0; } };\n\
             int m8 = M8<int>::g(n::S{});\n",
            &[1],
        ),
        // 2. NTTP placeholder type-constraint
        (
            "2a_nttp_placeholder_fn",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T, C<typename T::X> auto V = 1> int ntf() { return V; }\n\
             int u = ntf<n::S>();\n",
            &[1],
        ),
        (
            "2b_nttp_placeholder_class",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T, C<typename T::X> auto V = 1> struct K { static constexpr auto v = V; };\n\
             int u = K<n::S>::v;\n",
            &[1],
        ),
        (
            "2c_nttp_placeholder_var",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T, C<typename T::X> auto V = 1> int vk = V;\n\
             int u = vk<n::S>;\n",
            &[1],
        ),
        (
            "2d_nttp_placeholder_alias",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <int...> struct W {};\n\
             template <class T, C<typename T::X> auto V = 1> using AT = W<V>;\n\
             AT<n::S> at;\n",
            &[1],
        ),
        (
            "2e_nttp_placeholder_member_fn",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class P> struct MP { template <class T, C<typename T::X> auto V = 1> static int f(T) { return V; } };\n\
             int u = MP<int>::f(n::S{});\n",
            &[1],
        ),
        // 3. TTP head's NTTP type
        (
            "3a_ttp_nttp_class",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <n::S::X *P> struct TtpArg {};\n\
             template <class T, template <typename T::X *P> class TT> struct TtpHost {};\n\
             TtpHost<n::S, TtpArg> th;\n",
            &[1],
        ),
        (
            "3b_ttp_nttp_fn",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <n::S::X *P> struct TtpArg {};\n\
             template <class T, template <typename T::X *P> class TT> int ttp_fn() { return 0; }\n\
             int u = ttp_fn<n::S, TtpArg>();\n",
            &[1],
        ),
        (
            "3c_ttp_nttp_alias",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <n::S::X *P> struct TtpArg {};\n\
             template <class T, template <typename T::X *P> class TT> using TtpAlias = TT<nullptr>;\n\
             TtpAlias<n::S, TtpArg> ta;\n",
            &[1],
        ),
        (
            "3d_ttp_nttp_var",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <n::S::X *P> struct TtpArg {};\n\
             template <class T, template <typename T::X *P> class TT> int ttp_var = 0;\n\
             int tv = ttp_var<n::S, TtpArg>;\n",
            &[1],
        ),
        (
            "3e_ttp_nttp_member_class",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <n::S::X *P> struct TtpArg {};\n\
             template <class P> struct MTtp { template <class T, template <typename T::X *Q> class TT> struct Inner {}; };\n\
             MTtp<int>::Inner<n::S, TtpArg> mt;\n",
            &[1],
        ),
        // 4. Default template argument of a class template
        (
            "4a_default_class_type_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U = typename T::X> struct DC { U u; };\n\
             DC<n::S> dc;\n",
            &[1],
        ),
        (
            "4b_default_class_nttp_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, int N = sizeof(typename T::X)> struct DCN { static constexpr int v = N; };\n\
             int dcn = DCN<n::S>::v;\n",
            &[1],
        ),
        (
            "4c_default_member_class_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct MDC { template <class T, class U = typename T::X> struct Inner { U u; }; };\n\
             MDC<int>::Inner<n::S> mdc;\n",
            &[1],
        ),
        (
            "4d_default_member_class_expr",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct MDC2 { template <class T, int N = sizeof(typename T::X)> struct Inner { static constexpr int v = N; }; };\n\
             int mdc2 = MDC2<int>::Inner<n::S>::v;\n",
            &[1],
        ),
        // 5. Default template argument of an alias template
        (
            "5a_default_alias_type_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U = typename T::X> using DA = U;\n\
             DA<n::S> da;\n",
            &[1],
        ),
        (
            "5b_default_alias_nttp_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <unsigned long N> struct W {};\n\
             template <class T, unsigned long N = alignof(typename T::X)> using DAN = W<N>;\n\
             DAN<n::S> dan;\n",
            &[1],
        ),
        (
            "5c_default_alias_unused",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <unsigned long N> struct W {};\n\
             template <class T, unsigned long N = alignof(typename T::X)> using DAN = W<N>;\n",
            &[0],
        ),
        (
            "5d_default_member_alias_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct MDA { template <class T, class U = typename T::X> using Inner = U; };\n\
             MDA<int>::Inner<n::S> mda;\n",
            &[1],
        ),
        // 6. Default template argument of a function template
        (
            "6a_default_fn_type_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U = typename T::X> int df(T) { return sizeof(U); }\n\
             int u = df(n::S{});\n",
            &[1],
        ),
        (
            "6b_default_fn_nttp_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, int N = sizeof(typename T::X)> int dfn(T) { return N; }\n\
             int u = dfn(n::S{});\n",
            &[1],
        ),
        (
            "6c_default_member_fn_used",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class P> struct MDF { template <class T, class U = typename T::X> static int g(T) { return sizeof(U); } };\n\
             int u = MDF<int>::g(n::S{});\n",
            &[1],
        ),
        (
            "6d_default_member_fn_adl",
            "namespace n { enum E { e0 }; constexpr int mk(E) { return 1; } }\n\
             template <class P> struct MDF2 { template <class T, int N = mk(T{})> static int g(T) { return N; } };\n\
             int mdf2 = MDF2<int>::g(n::E::e0);\n",
            &[1],
        ),
        // 7. Deferred explicit(expr) on guides, constructors, conversion functions
        (
            "7a_guide_explicit",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T> struct DE { T t; };\n\
             template <class T> explicit(sizeof(typename T::X) > 0) DE(T) -> DE<T>;\n\
             DE de{n::S{}};\n",
            &[1],
        ),
        (
            "7b_ctor_explicit",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T> struct CE { template <class U> explicit(sizeof(typename U::X) > 0) CE(U) {} };\n\
             CE<int> ce{n::S{}};\n",
            &[1],
        ),
        (
            "7c_conv_explicit",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T> struct Conv { template <class U> explicit(sizeof(typename U::X) > 0) operator U() { return {}; } };\n\
             n::S cs = static_cast<n::S>(Conv<int>{});\n",
            &[1],
        ),
        (
            "7d_guide_explicit_oper",
            "namespace n { struct S { int v; }; constexpr bool operator+(S, S) { return true; } }\n\
             template <class T> struct DE2 { T t; };\n\
             template <class T> explicit(T{} + T{}) DE2(T) -> DE2<T>;\n\
             DE2 de2{n::S{1}};\n",
            &[1],
        ),
        (
            "7e_synth_guide_explicit",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T> struct H { explicit(sizeof(typename T::X) > 0) H(T) {} };\n\
             H h{n::S{}};\n",
            &[2],
        ),
        // 8. Deduced placeholder constraints (Kiln WP-3920: now 1 row each!)
        (
            "8a_placeholder_local",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fb() { C<typename T::X> auto v = 0; return v; }\n\
             int u = fb<n::S>();\n",
            &[1],
        ),
        (
            "8b_placeholder_member_return",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> struct G { static C<typename T::X> auto f() { return 0; } };\n\
             int u = G<n::S>::f();\n",
            &[1],
        ),
        (
            "8c_placeholder_var_tmpl",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> C<typename T::X> auto vt = 0;\n\
             int u = vt<n::S>;\n",
            &[1],
        ),
        (
            "8d_placeholder_lambda_local",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fb() { auto g = [] { C<typename T::X> auto v = 0; return v; }; return g(); }\n\
             int u = fb<n::S>();\n",
            &[1, 1],
        ),
        (
            "8e_placeholder_template_name",
            "struct Base { template <class> struct Z { int m; }; };\n\
             namespace n { struct S : Base { template <class> struct Z { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fb() { C<typename T::template Z<int>> auto v = 0; return v; }\n\
             int u = fb<n::S>();\n",
            &[1],
        ),
        // Enclosing-class WP-3919 variants (all 1 row each now!)
        (
            "v1_3level_nttp",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class A> struct O { template <class B> struct M { template <class T, typename T::X *Q = nullptr> static int g(T) { return 0; } }; };\n\
             int u = O<int>::M<long>::g(n::S{});\n",
            &[1],
        ),
        (
            "v2_nontmpl_nested_in_tmpl",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class A> struct O { struct Inner { template <class T, typename T::X *Q = nullptr> static int g(T) { return 0; } }; };\n\
             int u = O<int>::Inner::g(n::S{});\n",
            &[1],
        ),
        (
            "v3_partial_spec_member_tmpl",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class A> struct O {};\n\
             template <class A> struct O<A*> { template <class T, typename T::X *Q = nullptr> static int g(T) { return 0; } };\n\
             int u = O<int*>::g(n::S{});\n",
            &[1],
        ),
        (
            "v4_friend_tmpl_in_class_tmpl",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class A> struct O { template <class T, typename T::X *Q = nullptr> friend int f(O, T) { return 0; } };\n\
             int u = f(O<int>{}, n::S{});\n",
            &[1],
        ),
        // Generic-lambda parameter and deduced return/local (all 1 row each!)
        (
            "v6_generic_lambda_param",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fl() { auto g = [](C<typename T::X> auto p) -> int { return p; }; return g(0); }\n\
             int u = fl<n::S>();\n",
            &[1, 1],
        ),
        // Kiln WP-4146 preserves the generic lambda's deduced return constraint,
        // so the dependent name `X` has a SpecRef with no SpecMiss.
        (
            "v6c_generic_lambda_deduced_ret",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fl() { auto g = [](auto x) -> C<typename T::X> auto { return x; }; return g(0); }\n\
             int u = fl<n::S>();\n",
            &[1, 1],
        ),
        (
            "v6d_generic_lambda_local",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct X { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fl() { auto g = [](auto x) { C<typename T::X> auto v = x; return v; }; return g(0); }\n\
             int u = fl<n::S>();\n",
            &[1, 1],
        ),
    ];

    let mut failures = Vec::new();
    for &(name, src, expected) in cases {
        let files = [("main.cpp", src)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{name}: {}", p.diagnostics);
            let refs = &p.ast.written_refs;
            let got: Vec<usize> = refs
                .iter()
                .filter(|(_, r)| r.flags & REF_DEPENDENT != 0)
                .map(|(id, _)| refs.specs_of(id).count())
                .collect();
            let misses = refs.spec_misses().len();
            if got != expected || misses != 0 {
                failures.push(format!(
                    "{name}: got={got:?} expected={expected:?} misses={misses} expected_misses=0"
                ));
            }
        })
        .expect("parses");
    }
    assert!(failures.is_empty(), "probe matrix mismatches:\n{}", failures.join("\n"));
}

/// An unused alias template with a dependent default argument verifies in both
/// an owned header and a read-only header (no gap for zero `specs_of` rows).
/// Kills Mutant 2 ("an entry with zero rows treated as a gap").
#[test]
fn wp231_unused_alias_template_owned_and_readonly_verify() {
    let hdr = "\
#pragma once
template <unsigned long N> struct W {};
template <class T, unsigned long N = alignof(typename T::X)> using UnusedAlias = W<N>;
template <class P> struct UnusedOuter {
    template <class T, typename T::X *Q = nullptr> using UnusedMemberAlias = int;
};
";
    let pre_main = "\
#include \"hdr.h\"
namespace legacy { int m() { return 2; } }
int u() { return legacy::m(); }
";
    let post_main = "\
#include \"hdr.h\"
namespace acme { int m() { return 2; } }
int u() { return acme::m(); }
";
    let rule = relocate_ns_rule("acme", "legacy");

    // Owned header
    let owned = compare_pair(
        &[("hdr.h", hdr), ("main.cpp", pre_main)],
        &[("hdr.h", hdr), ("main.cpp", post_main)],
        "main.cpp",
        &rule,
        &[],
    );
    assert_eq!(owned.verdict_kind, VerdictKind::Verified, "owned header: {owned:?}");
    assert!(owned.pre_causes.is_empty() && owned.post_causes.is_empty(), "{owned:?}");

    // Read-only header
    let ro = compare_pair(
        &[("hdr.h", hdr), ("main.cpp", pre_main)],
        &[("hdr.h", hdr), ("main.cpp", post_main)],
        "main.cpp",
        &rule,
        &["hdr.h"],
    );
    assert_eq!(ro.verdict_kind, VerdictKind::Verified, "read-only header: {ro:?}");
    assert!(ro.pre_causes.is_empty() && ro.post_causes.is_empty(), "{ro:?}");
}

/// Every head kind (NTTP type, NTTP placeholder constraint, TTP head's NTTP
/// type, default template argument of class/alias/function templates, and
/// guide/constructor `explicit(expr)`):
/// - good relocation verifies wherever Kiln accounts for the substitution;
/// - the wrong image rebinds a dependent head entry and must keep its
///   independent `DerivedChanged` operand finding alongside the keyed result.
///
/// Kills:
/// - Mutant 1 (template-head spec rows skipped in the ledger);
/// - Mutant 3 (alias template's rows attributed to no unit — `alias_default_type`
///   has canonical type `int` so ONLY `DA::<operands>` catches the wrong image);
/// - Mutant 4 (default argument's rows dropped for class templates only —
///   `class_default_type` does not use `U` in its body so ONLY `DC::<operands>`
///   catches the wrong image).
#[test]
fn wp231_every_head_kind_good_outcome_and_wrong_rejection() {
    let move_ns = relocate_ns_rule("acme", "legacy");
    let rename_x = rename_member_rule("n", "S", "h", "X");

    // 1. Right images relocate owned `legacy::S` -> `acme::S` for each head kind.
    let good_cases: &[(&str, &str)] = &[
        (
            "nttp_type",
            "template <class> struct AlwaysInt { using type = int; };\n\
             template <class T, typename AlwaysInt<typename T::X>::type V = 0> int f(T) { return V; }\n\
             namespace NS { struct S { struct X { int m; }; }; }\n\
             int u = f(NS::S{});\n",
        ),
        (
            "nttp_placeholder_constraint",
            "template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T, C<typename T::X> auto V = 1> int ntf() { return V; }\n\
             namespace NS { struct S { struct X { int m; }; }; }\n\
             int u = ntf<NS::S>();\n",
        ),
        (
            "ttp_head_nttp_type",
            "template <class T, template <typename T::X *P> class TT> int ttp_fn() { return 0; }\n\
             namespace NS { struct S { struct X { int m; }; }; template <S::X *P> struct Arg {}; }\n\
             int u = ttp_fn<NS::S, NS::Arg>();\n",
        ),
        (
            "class_default_arg",
            "template <class T, class U = typename T::X> struct DC { int v = 0; };\n\
             namespace NS { struct S { struct X { int m; }; }; }\n\
             DC<NS::S> dc;\n",
        ),
        (
            "alias_default_arg_owned_and_ro",
            "template <class T, class U = typename T::X> using DA = int;\n\
             template <unsigned long N> struct W {};\n\
             template <class T, unsigned long N = alignof(typename T::X)> using DAN = W<N>;\n\
             namespace NS { struct S { struct X { int m; }; }; }\n\
             DA<NS::S> da = 0;\n\
             DAN<NS::S> dan;\n",
        ),
        (
            "function_default_arg",
            "template <class T, class U = typename T::X> int df(T) { return 0; }\n\
             namespace NS { struct S { struct X { int m; }; }; }\n\
             int u = df(NS::S{});\n",
        ),
        (
            "guide_explicit_expr",
            "template <class T> struct DE { T t; };\n\
             template <class T> explicit(sizeof(typename T::X) > 0) DE(T) -> DE<T>;\n\
             namespace NS { struct S { struct X { int m; }; }; }\n\
             DE de{NS::S{}};\n",
        ),
        (
            "ctor_explicit_expr",
            "template <class T> struct CE { template <class U> explicit(sizeof(typename U::X) > 0) CE(U) {} };\n\
             namespace NS { struct S { struct X { int m; }; }; }\n\
             CE<int> ce{NS::S{}};\n",
        ),
    ];

    for &(name, tmpl) in good_cases {
        let pre = tmpl.replace("NS", "legacy");
        let post = tmpl.replace("NS", "acme");
        let res =
            compare_pair(&[("main.cpp", &pre)], &[("main.cpp", &post)], "main.cpp", &move_ns, &[]);
        if name == "nttp_placeholder_constraint" {
            // Kiln WP-4670 PR4's deduction scope left no unkeyed Satisfaction
            // mark for the NTTP placeholder constraint; since Kiln WP-5087
            // the row is unkeyed, and the unit it charges is the only finding.
            let (unit, cause) = UNKEYED_SATISFACTION;
            assert_eq!(res.verdict_kind, VerdictKind::Mismatch, "good/{name}: {res:?}");
            assert_substitution_causes(name, &res, Some((unit, cause)), Some((unit, cause)));
            assert_eq!(
                res.finding_kinds,
                [(FindingKind::DerivedIndeterminate, unit.to_owned())],
                "good/{name}: {res:?}"
            );
            continue;
        }
        assert_eq!(res.verdict_kind, VerdictKind::Verified, "good/{name}: {res:?}");
        assert_substitution_causes(name, &res, None, None);
        assert!(res.finding_kinds.is_empty(), "good/{name}: {res:?}");
    }

    // 2. Wrong images: renaming `n::S::X` -> `h` makes `typename T::X` silently
    // bind `Base::X` while keeping canonical signatures/types unchanged where
    // possible; every wrong image must retain a changed `<operands>` finding.
    let wrong_cases: &[(&str, &str, &str)] = &[
        (
            "nttp_type_same_canonical",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class T, typename AlwaysInt<typename T::X>::type V = 0> int f(T) { return V; }\n\
             int u = f(n::S{});\n",
            "f<n::S, 0>(n::S)::<operands>",
        ),
        (
            "nttp_placeholder_constraint",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T, C<typename T::X> auto V = 1> int ntf() { return V; }\n\
             int u = ntf<n::S>();\n",
            "template <class, C<typename type-parameter-0-0::X> auto> int ntf()::<operands>",
        ),
        (
            "ttp_head_nttp_type",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <int> struct TtpArg {};\n\
             template <class T, template <typename AlwaysInt<typename T::X>::type P> class TT> struct TtpHost {};\n\
             TtpHost<n::S, TtpArg> th;\n",
            "TtpHost::<operands>",
        ),
        (
            "class_default_arg",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U = typename T::X> struct DC { int v = 0; };\n\
             DC<n::S> dc;\n",
            "DC::<operands>",
        ),
        (
            "alias_default_arg_same_canonical",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U = typename T::X> using DA = int;\n\
             DA<n::S> da = 0;\n",
            "DA::<operands>",
        ),
        (
            "alias_default_arg_alignof",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <unsigned long N> struct W {};\n\
             template <class T, unsigned long N = alignof(typename T::X)> using DAN = W<N>;\n\
             DAN<n::S> dan;\n",
            "DAN::<operands>",
        ),
        (
            "function_default_arg_nttp",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, int N = sizeof(typename T::X)> int dfn(T) { return N; }\n\
             int u = dfn(n::S{});\n",
            "dfn<n::S, 4>(n::S)::<operands>",
        ),
        (
            "function_default_arg_type",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class T, class U = typename AlwaysInt<typename T::X>::type> int df(T) { return 0; }\n\
             int u = df(n::S{});\n",
            "df<n::S, int>(n::S)::<operands>",
        ),
        (
            "guide_explicit_expr",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T> struct DE { T t; };\n\
             template <class T> explicit(sizeof(typename T::X) > 0) DE(T) -> DE<T>;\n\
             DE de{n::S{}};\n",
            "<deduction guide for DE><n::S>(n::S)::<operands>",
        ),
        (
            "ctor_explicit_expr",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T> struct CE { template <class U> explicit(sizeof(typename U::X) > 0) CE(U) {} };\n\
             CE<int> ce{n::S{}};\n",
            "CE<int>::CE<n::S>(n::S)::<operands>",
        ),
        (
            "plain_class_member_tmpl_control",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             struct Plain { template <class T, typename AlwaysInt<typename T::X>::type V = 0> static int g(T) { return V; } };\n\
             int u = Plain::g(n::S{});\n",
            "Plain::g<n::S, 0>(n::S)::<operands>",
        ),
    ];

    for &(name, tmpl, operand) in wrong_cases {
        let pre = tmpl.replace("MEMBER", "X");
        let post = tmpl.replace("MEMBER", "h");
        let res =
            compare_pair(&[("main.cpp", &pre)], &[("main.cpp", &post)], "main.cpp", &rename_x, &[]);
        let keyed = match name {
            "nttp_placeholder_constraint" => Some(
                "bindings in the satisfaction of template <class, C<typename type-parameter-0-0::X> auto> int ntf()<n::S, 1>",
            ),
            "class_default_arg" => Some("bindings in default argument 2 of DC for <n::S>"),
            "alias_default_arg_same_canonical" => {
                Some("bindings in default argument 2 of DA for <n::S>")
            }
            "alias_default_arg_alignof" => Some("bindings in default argument 2 of DAN for <n::S>"),
            _ => None,
        };
        assert_eq!(res.verdict_kind, VerdictKind::Mismatch, "wrong/{name}: {res:?}");
        // Kiln WP-5087: the rows these heads record with no key to link to
        // are unkeyed on both sides.
        let unkeyed = match name {
            "nttp_placeholder_constraint" => Some(UNKEYED_SATISFACTION),
            "ttp_head_nttp_type" => Some(UNKEYED_NTTP_TYPE),
            _ => None,
        };
        assert_substitution_causes(name, &res, unkeyed, unkeyed);
        if let Some(keyed) = keyed {
            assert!(
                res.finding_kinds.contains(&(FindingKind::DerivedChanged, keyed.to_owned())),
                "wrong/{name}: missing `{keyed}`: {res:?}"
            );
        }
        assert!(
            res.finding_kinds.contains(&(FindingKind::DerivedChanged, operand.to_owned())),
            "wrong/{name}: expected DerivedChanged on `{operand}`, got {res:?}"
        );
    }

    // 3. Wrong image for alias template with dependent default argument using an
    // owned type whose ADL call changes under `relocate legacy => :: acme`.
    let pre_alias_adl = "\
namespace legacy { struct S {}; constexpr unsigned long sz(S) { return 4; } }
namespace acme { template <class T> constexpr unsigned long sz(T) { return 4; } }
template <unsigned long N> struct W {};
template <class T, unsigned long N = sz(T{})> using Al = W<N>;
Al<legacy::S> a;
";
    let post_alias_adl = "\
namespace legacy { constexpr unsigned long sz(auto) { return 4; } }
namespace acme { struct S {}; template <class T> constexpr unsigned long sz(T) { return 4; } }
template <unsigned long N> struct W {};
template <class T, unsigned long N = sz(T{})> using Al = W<N>;
Al<acme::S> a;
";
    let res_adl = compare_pair(
        &[("main.cpp", pre_alias_adl)],
        &[("main.cpp", post_alias_adl)],
        "main.cpp",
        &move_ns,
        &[],
    );
    assert_eq!(res_adl.verdict_kind, VerdictKind::Mismatch, "alias_adl wrong: {res_adl:?}");
    assert_substitution_causes("alias_adl", &res_adl, None, None);
    for unit in ["Al::<operands>", "bindings in default argument 2 of Al for <legacy::S>"] {
        assert!(
            res_adl.finding_kinds.contains(&(FindingKind::DerivedChanged, unit.to_owned())),
            "alias_adl: missing `{unit}`: {res_adl:?}"
        );
    }
}

/// Kiln WP-3919 (in `ad39b2f43`): member templates enclosed by a templated
/// class at ANY depth (3-level nesting, non-template class nested inside a
/// class template, class template partial specialisation, friend template
/// defined inside a class template, out-of-line member template, and member
/// class / alias / var / fn templates) now emit per-specialisation `SpecRef`
/// rows. Each wrong image still has a changed operand alongside any changed
/// `DefaultArg` unit (WP-4481) or incomplete Alias account (WP-4479).
/// WP-4720 gives class, alias and variable member NTTPs a complete type
/// substitution key (Kiln §18.14.1). WP-332 reads it, so the changed
/// binding is also a change of that unit (`spec/digest.md` §2.5).
#[test]
fn wp231_wp3919_member_templates_reject_changed_bindings() {
    let rename_x = rename_member_rule("n", "S", "h", "X");
    let rename_z = rename_member_template_rule("n", "S", "h", "Z");

    let cases: &[(&str, &str, &RuleTable, &str)] = &[
        (
            "v1_3level_nesting_same_canonical",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class A> struct O {\n\
               template <class B> struct M {\n\
                 template <class T, typename AlwaysInt<typename T::X>::type V = 0>\n\
                 static int g(T) { return V; }\n\
               };\n\
             };\n\
             int u = O<int>::M<long>::g(n::S{});\n",
            &rename_x,
            "O<int>::M<long>::g<n::S, 0>(n::S)::<operands>",
        ),
        (
            "v2_nontmpl_nested_in_tmpl_same_canonical",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class A> struct O {\n\
               struct Inner {\n\
                 template <class T, typename AlwaysInt<typename T::X>::type V = 0>\n\
                 static int g(T) { return V; }\n\
               };\n\
             };\n\
             int u = O<int>::Inner::g(n::S{});\n",
            &rename_x,
            "O<int>::Inner::g<n::S, 0>(n::S)::<operands>",
        ),
        (
            "v3_partial_spec_member_tmpl_same_canonical",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class A> struct O {};\n\
             template <class A> struct O<A*> {\n\
               template <class T, typename AlwaysInt<typename T::X>::type V = 0>\n\
               static int g(T) { return V; }\n\
             };\n\
             int u = O<int*>::g(n::S{});\n",
            &rename_x,
            "O<int *>::g<n::S, 0>(n::S)::<operands>",
        ),
        (
            "v4_friend_tmpl_in_class_tmpl_same_canonical",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class A> struct O {\n\
               template <class T, typename AlwaysInt<typename T::X>::type V = 0>\n\
               friend int f(O, T) { return V; }\n\
             };\n\
             int u = f(O<int>{}, n::S{});\n",
            &rename_x,
            "f<n::S, 0>(O<int>, n::S)::<operands>",
        ),
        (
            "v5_out_of_line_member_tmpl_same_canonical",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class A> struct O {\n\
               template <class T, typename AlwaysInt<typename T::X>::type V = 0>\n\
               static int g(T);\n\
             };\n\
             template <class A> template <class T, typename AlwaysInt<typename T::X>::type V>\n\
             int O<A>::g(T) { return V; }\n\
             int u = O<int>::g(n::S{});\n",
            &rename_x,
            "O<int>::g<n::S, 0>(n::S)::<operands>",
        ),
        (
            "M4_member_class_nttp",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class P> struct M4 {\n\
               template <class T, typename AlwaysInt<typename T::X>::type V = 0>\n\
               struct Inner { int v = V; };\n\
             };\n\
             M4<int>::Inner<n::S> m4;\n",
            &rename_x,
            "M4<int>::Inner::<operands>",
        ),
        (
            "M5_member_alias_nttp",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class P> struct M5 {\n\
               template <class T, typename T::X *Q = nullptr> using Inner = int;\n\
             };\n\
             M5<int>::Inner<n::S> m5 = 0;\n",
            &rename_x,
            "M5<int>::Inner::<operands>",
        ),
        (
            "M6_member_var_nttp",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class P> struct M6 {\n\
               template <class T, typename AlwaysInt<typename T::X>::type V = 0>\n\
               static inline int inner = V;\n\
             };\n\
             int m6 = M6<int>::inner<n::S>;\n",
            &rename_x,
            "M6<int>::inner::<operands>",
        ),
        (
            "M8_member_fn_dep_tmpl",
            "struct Base { template <class> struct Z { int m; }; };\n\
             namespace n { struct S : Base { template <class> struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class P> struct M8 {\n\
               template <class T, typename AlwaysInt<typename T::template Z<int>>::type V = 0>\n\
               static int g(T) { return V; }\n\
             };\n\
             int m8 = M8<int>::g(n::S{});\n",
            &rename_z,
            "M8<int>::g<n::S, 0>(n::S)::<operands>",
        ),
        (
            "MDC_member_class_default",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class P> struct MDC {\n\
               template <class T, class U = typename T::X> struct Inner { int v = 0; };\n\
             };\n\
             MDC<int>::Inner<n::S> mdc;\n",
            &rename_x,
            "MDC<int>::Inner::<operands>",
        ),
        (
            "MDA_member_alias_default",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class P> struct MDA {\n\
               template <class T, class U = typename T::X> using Inner = int;\n\
             };\n\
             MDA<int>::Inner<n::S> mda = 0;\n",
            &rename_x,
            "MDA<int>::Inner::<operands>",
        ),
        (
            "MDF_member_fn_default",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class> struct AlwaysInt { using type = int; };\n\
             template <class P> struct MDF {\n\
               template <class T, class U = typename AlwaysInt<typename T::X>::type> static int g(T) { return 0; }\n\
             };\n\
             int mdf = MDF<int>::g(n::S{});\n",
            &rename_x,
            "MDF<int>::g<n::S, int>(n::S)::<operands>",
        ),
    ];

    for &(name, tmpl, rules, operand) in cases {
        let pre = tmpl.replace("MEMBER", if name == "M8_member_fn_dep_tmpl" { "Z" } else { "X" });
        let post = tmpl.replace("MEMBER", "h");
        let res =
            compare_pair(&[("main.cpp", &pre)], &[("main.cpp", &post)], "main.cpp", rules, &[]);
        assert_eq!(res.verdict_kind, VerdictKind::Mismatch, "{name}: {res:?}");
        assert_substitution_causes(name, &res, None, None);
        let nttp_type = res.finding_kinds.iter().any(|(kind, unit)| {
            *kind == FindingKind::DerivedChanged
                && unit.starts_with("bindings in a non-type parameter type of ")
        });
        assert_eq!(
            nttp_type,
            matches!(name, "M4_member_class_nttp" | "M5_member_alias_nttp" | "M6_member_var_nttp"),
            "{name}: {res:?}"
        );
        let default = match name {
            "MDC_member_class_default" => {
                Some("bindings in default argument 2 of MDC<int>::Inner for <n::S>")
            }
            "MDA_member_alias_default" => {
                Some("bindings in default argument 2 of MDA<int>::Inner for <n::S>")
            }
            _ => None,
        };
        if let Some(unit) = default {
            assert!(
                res.finding_kinds.contains(&(FindingKind::DerivedChanged, unit.to_owned())),
                "{name}: missing `{unit}`: {res:?}"
            );
        }
        assert!(
            res.finding_kinds.contains(&(FindingKind::DerivedChanged, operand.to_owned())),
            "{name}: expected DerivedChanged on `{operand}`, got {res:?}"
        );
    }
}

/// Kiln WP-3920 (in `ad39b2f43`): deduced placeholder constraints (local,
/// return type, variable template, generic-lambda deduced return & local, and
/// generic-lambda abbreviated `C<...> auto p` parameters) now emit `SpecRef`
/// rows and keep the changed binding in the operand findings. Abbreviated
/// parameters also emit Satisfaction keys with local owners since WP-4483.
#[test]
fn wp231_wp3920_placeholder_constraint_and_generic_lambda() {
    let rename_x = rename_member_rule("n", "S", "h", "X");
    let move_ns = relocate_ns_rule("acme", "legacy");

    let wrong_cases: &[(&str, &str, &str)] = &[
        (
            "generic_lambda_deduced_local",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fl() { auto g = [](auto x) { C<typename T::X> auto v = x; return v; }; return g(0); }\n\
             int u = fl<n::S>();\n",
            "fl<n::S>()::<operands>",
        ),
        (
            "generic_lambda_own_tparam_local",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             int fl() { auto g = []<class U>(U) { C<typename U::X> auto v = 0; return v; }; return g(n::S{}); }\n",
            "fl()::local(0)::operator()<n::S>(n::S) const::<operands>",
        ),
        (
            "generic_lambda_param_outer_t",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             template <class T> int fl() { auto g = [](C<typename T::X> auto p) -> int { return p; }; return g(0); }\n\
             int u = fl<n::S>();\n",
            "fl<n::S>()::<operands>",
        ),
        (
            "generic_lambda_param_own_u",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             int fl() { auto g = []<class U>(U, C<typename U::X> auto p) -> int { return p; }; return g(n::S{}, 0); }\n",
            "fl()::<operands>",
        ),
        (
            "generic_lambda_param_decltype",
            "struct Base { struct X { int m; }; };\n\
             namespace n { struct S : Base { struct MEMBER { int m; }; }; }\n\
             template <class T, class U> concept C = sizeof(U) > 0;\n\
             int fl() { auto g = [](auto x, C<typename decltype(x)::X> auto p) { return p; }; return g(n::S{}, 0); }\n",
            "fl()::<operands>",
        ),
    ];

    for &(name, tmpl, operand) in wrong_cases {
        let pre = tmpl.replace("MEMBER", "X");
        let post = tmpl.replace("MEMBER", "h");
        let res =
            compare_pair(&[("main.cpp", &pre)], &[("main.cpp", &post)], "main.cpp", &rename_x, &[]);
        let cause = match name {
            "generic_lambda_param_outer_t"
            | "generic_lambda_param_own_u"
            | "generic_lambda_param_decltype" => Some(LOCAL_SATISFACTION),
            _ => None,
        };
        assert_eq!(res.verdict_kind, VerdictKind::Mismatch, "{name}: {res:?}");
        assert_substitution_causes(name, &res, cause, cause);
        assert!(
            res.finding_kinds.contains(&(FindingKind::DerivedChanged, operand.to_owned())),
            "{name}: expected DerivedChanged on `{operand}`, got {res:?}"
        );
    }

    // Kiln WP-4146 preserves the return constraint's dependent name. Its
    // resolved binding distinguishes the images, which both deduce `int`.
    let k2_tmpl = "\
struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct MEMBER { int m; }; }; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fl() { auto g = [](auto x) -> C<typename T::X> auto { return x; }; return g(0); }
int u = fl<n::S>();
";
    let k2_res = compare_pair(
        &[("main.cpp", &k2_tmpl.replace("MEMBER", "X"))],
        &[("main.cpp", &k2_tmpl.replace("MEMBER", "h"))],
        "main.cpp",
        &rename_x,
        &[],
    );
    assert_eq!(
        k2_res.verdict_kind,
        VerdictKind::Mismatch,
        "K2 wrong image must NOT verify: {k2_res:?}"
    );
    assert!(k2_res.pre_causes.is_empty() && k2_res.post_causes.is_empty(), "K2: {k2_res:?}");
    assert!(
        k2_res.finding_kinds.iter().any(|(kind, unit)| {
            *kind == FindingKind::DerivedChanged && unit == "fl<n::S>()::<operands>"
        }),
        "K2 must reject the changed binding in fl<n::S>()::<operands>: {k2_res:?}"
    );

    // The right relocation also refuses the local abbreviated-parameter Satisfaction key.
    let param_good = "\
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fl() { auto g = [](C<typename T::X> auto p) -> int { return p; }; return g(0); }
namespace NS { struct S { struct X { int m; }; }; }
int u = fl<NS::S>();
";
    let good = compare_pair(
        &[("main.cpp", &param_good.replace("NS", "legacy"))],
        &[("main.cpp", &param_good.replace("NS", "acme"))],
        "main.cpp",
        &move_ns,
        &[],
    );
    assert_eq!(good.verdict_kind, VerdictKind::Mismatch, "generic lambda param good: {good:?}");
    assert_substitution_causes(
        "generic lambda param good",
        &good,
        Some(LOCAL_SATISFACTION),
        Some(LOCAL_SATISFACTION),
    );
    assert_eq!(good.finding_kinds.len(), 1, "{good:?}");
}

/// Kiln ledger row 78 (deleted; an alias guide's dependent
/// `explicit(expr)` decided during `BuildingDeductionGuides` synthesis
/// had no row until Kiln WP-4189): BOTH the user-written guide and the
/// constructor-synthesized implicit guide variants are a Mismatch, and
/// since G1's removal (WP-231 merge round) no longer through `<order>`:
/// Kiln's row on the written alias template decides them. Also verifies
/// `kiln/spec-row-miss` fires when Kiln records a
/// `WrittenRefs::spec_misses()` entry, at a declarator Kiln WP-4477 still
/// misses; the macro-spelled shape this used is rowed since WP-4477.
#[test]
fn wp231_row78_alias_guide_and_spec_miss_fail_closed() {
    let empty = RuleTable::empty();

    // 1. User-written guide -> alias guide collapsing `explicit(V{} == V{})` to false.
    let pre_user = "\
namespace lib {
struct A {};
template <class T> constexpr int pick(T) { return 1; }
template <class T> constexpr bool operator==(T, T) { return pick(T{}) == 2; }
}
template <class U, class V> struct G2 { constexpr G2(U, V) {} };
template <class U, class V> explicit(V{} == V{}) G2(U, V) -> G2<U, V>;
template <class U> using GA2 = G2<U, lib::A>;
GA2 g2 = {1, lib::A{}};
";
    let post_user = "\
namespace lib {
struct A {};
template <class T> constexpr int pick(T) { return 1; }
template <class T> constexpr bool operator==(T, T) { return pick(T{}) == 2; }
constexpr bool operator==(A, A) { return false; }
}
template <class U, class V> struct G2 { constexpr G2(U, V) {} };
template <class U, class V> explicit(V{} == V{}) G2(U, V) -> G2<U, V>;
template <class U> using GA2 = G2<U, lib::A>;
GA2 g2 = {1, lib::A{}};
";
    let res_user = compare_pair(
        &[("main.cpp", pre_user)],
        &[("main.cpp", post_user)],
        "main.cpp",
        &empty,
        &[],
    );
    assert_eq!(res_user.verdict_kind, VerdictKind::Mismatch, "row78 user: {res_user:?}");
    assert!(
        res_user.pre_causes.iter().all(|(n, _)| n != "<order>::<operands>"),
        "row78 user: decided by Kiln WP-4189's row, not at <order>: {res_user:?}"
    );

    // 2. Constructor -> implicit synthesized alias guide collapsing `explicit(V{} == V{})` to false.
    let pre_ctor = "\
namespace lib {
struct A {};
template <class T> constexpr int pick(T) { return 1; }
template <class T> constexpr bool operator==(T, T) { return pick(T{}) == 2; }
}
template <class U, class V> struct G3 { explicit(V{} == V{}) constexpr G3(U, V) {} };
template <class U> using GA3 = G3<U, lib::A>;
GA3 g3 = {1, lib::A{}};
";
    let post_ctor = "\
namespace lib {
struct A {};
template <class T> constexpr int pick(T) { return 1; }
template <class T> constexpr bool operator==(T, T) { return pick(T{}) == 2; }
constexpr bool operator==(A, A) { return false; }
}
template <class U, class V> struct G3 { explicit(V{} == V{}) constexpr G3(U, V) {} };
template <class U> using GA3 = G3<U, lib::A>;
GA3 g3 = {1, lib::A{}};
";
    let res_ctor = compare_pair(
        &[("main.cpp", pre_ctor)],
        &[("main.cpp", post_ctor)],
        "main.cpp",
        &empty,
        &[],
    );
    assert_eq!(res_ctor.verdict_kind, VerdictKind::Mismatch, "row78 ctor: {res_ctor:?}");
    assert!(
        res_ctor.pre_causes.iter().all(|(n, _)| n != "<order>::<operands>"),
        "row78 ctor: decided by Kiln WP-4189's row, not at <order>: {res_ctor:?}"
    );

    // 3. A macro-spelled dependent type written twice. Kiln WP-4477 gives
    // each writing its own row, so nothing is missed or owed, and the
    // wrong image (`n::S::X` renamed, so `T::X` finds `Base::X`) is a
    // Mismatch.
    let macro_src = "\
#define M(T) typename T::X
struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; }
template <class T> int f(M(T) *, M(T) *) { return 0; }
int u = f<n::S>(nullptr, nullptr);
";
    let out = digest_cpp(&[("main.cpp", macro_src)], "main.cpp", &empty, &[]);
    assert!(
        out.causes.iter().all(|(_, c)| *c != SPEC_MISS_CAUSE),
        "Kiln WP-4477 rows the macro-spelled writings: {:?}",
        out.causes
    );
    let wrong_src = macro_src.replace("struct S : Base { struct X", "struct S : Base { struct h");
    let wrong = compare_pair(
        &[("main.cpp", macro_src)],
        &[("main.cpp", &wrong_src)],
        "main.cpp",
        &rename_member_rule("n", "S", "h", "X"),
        &[],
    );
    assert_eq!(wrong.verdict_kind, VerdictKind::Mismatch, "macro rows: {wrong:?}");
    assert!(
        wrong.finding_kinds.contains(&(
            FindingKind::DerivedChanged,
            "f<n::S>(n::S::X *, n::S::X *)::<operands>".to_owned()
        )),
        "macro rows: the rows' unit changed: {wrong:?}"
    );
    assert!(
        wrong.pre_causes.iter().chain(&wrong.post_causes).all(|(_, c)| *c != SPEC_MISS_CAUSE),
        "macro rows: decided by the rows: {wrong:?}"
    );

    // 4. A declarator Kiln WP-4477 still misses (its
    // `fail_closed_hole_after_outer_event` cell) fails closed with SPEC_MISS.
    let hole_src = "\
struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; }
template <class T> struct CD { void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X); };
CD<n::S> x;
";
    let out = digest_cpp(&[("main.cpp", hole_src)], "main.cpp", &empty, &[]);
    assert!(
        out.causes.iter().any(|(_, c)| *c == SPEC_MISS_CAUSE),
        "spec_miss must fail closed with {SPEC_MISS_CAUSE}: {:?}",
        out.causes
    );
}

/// WP-350: the waivable class of Kiln's spec-row miss.
const SPEC_MISS_DISCARDED: Cause = Cause::Unaccounted("kiln/spec-row-miss");

/// A partial specialisation whose match fails for `P<Derived>` when
/// re-looking up the member qualifier `NoBase::` in `Derived` finds an
/// ambiguous base member (`B1::NoBase` and `B2::NoBase`), poisoning the
/// partial-match key scope (`spec/ast.md` §18.14.2) so Kiln frames the
/// miss as `DiscardedNoKey`. Until Kiln WP-5603 this was
/// `BUILTIN_ARROW_DESTRUCTOR_SRC`.
const DISCARDED_SRC: &str = "\
template <class...> using void_t = void;
template <class T> T &dv();
struct NoBase { int m; };
struct B1 { struct NoBase { int m; }; };
struct B2 { struct NoBase { int m; }; };
struct Derived : B1, B2 {};
template <class T, class = void> struct P { static constexpr int v = 0; };
template <class T> struct P<T, void_t<decltype(dv<T>().NoBase::m)>> { static constexpr int v = 1; };
static_assert(P<Derived>::v == 0);
";

/// `DISCARDED_SRC` until Kiln WP-5603: a pseudo-destructor reached through
/// the builtin `->` on a pointer (`dv<int *>()->~X()`) now records its `->`
/// row and failed root slots on the failed attempt, so nothing is missed.
const BUILTIN_ARROW_DESTRUCTOR_SRC: &str = "\
template <class...> using void_t = void;
template <class T> T &&dv();
struct Agg { using X = Agg; };
template <class T, class = void> struct P { static constexpr int v = 0; };
template <class T> struct P<T, void_t<decltype(dv<T *>()->~X())>> { static constexpr int v = 1; };
static_assert(P<int>::v == 0);
";

/// Kiln WP-5603: a pseudo-destructor reached through the builtin `->` on a
/// pointer that fails in a partial match commits its failed key, so the
/// image owes no spec-row miss, nor any other cause.
#[test]
fn wp350_a_builtin_arrow_pseudo_destructor_is_a_row_of_its_failed_key() {
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", BUILTIN_ARROW_DESTRUCTOR_SRC)], "main.cpp", &empty, &[]);
    assert!(miss_keys(&out).is_empty(), "{:?}", out.all_causes);
    assert!(out.causes.is_empty(), "{:?}", out.causes);
}

/// `DISCARDED_SRC` until Kiln WP-5030: a late `~X` on a scalar object
/// (`dv<int &>().~X()`) reads no class, so the failed attempt commits a
/// complete `Failed` key with an unresolved row for `X`, and nothing is
/// missed.
const LATE_DESTRUCTOR_SRC: &str = "\
template <class...> using void_t = void;
template <class T> T &&dv();
struct Agg { using X = Agg; };
template <class T, class = void> struct P { static constexpr int v = 0; };
template <class T> struct P<T, void_t<decltype(dv<T &>().~X())>> { static constexpr int v = 1; };
static_assert(P<int>::v == 0);
";

/// Kiln WP-5030: a late pseudo-destructor name on a scalar that fails in
/// a partial match commits its failed key, so the image owes no spec-row
/// miss, nor any other cause.
#[test]
fn wp350_a_late_pseudo_destructor_on_a_scalar_is_a_row_of_its_failed_key() {
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", LATE_DESTRUCTOR_SRC)], "main.cpp", &empty, &[]);
    assert!(miss_keys(&out).is_empty(), "{:?}", out.all_causes);
    assert!(out.causes.is_empty(), "{:?}", out.causes);
}

/// The partial match that fails for `PDepAgg<int>` (Kiln WP-4788's own
/// reproducer), `DISCARDED_SRC` until Kiln WP-4979: the failed designator
/// `.a` now has an unresolved row in the attempt's failed key, so nothing
/// is missed.
const FAILED_DESIGNATOR_SRC: &str = "\
template <class...> using void_t = void;
struct Agg { int a; };
template <class T, class = void> struct PDepAgg { static constexpr int v = 0; };
template <class T> struct PDepAgg<T, void_t<decltype(T{.a = 1})>> { static constexpr int v = 1; };
static_assert(PDepAgg<Agg>::v == 1);
static_assert(PDepAgg<int>::v == 0);
";

/// Kiln WP-4979: a dependent field designator that fails in a partial
/// match is a row of the failed key, not a miss, so the image owes no
/// spec-row miss, nor any other cause.
#[test]
fn wp350_a_failed_designator_is_a_row_of_its_failed_key() {
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", FAILED_DESIGNATOR_SRC)], "main.cpp", &empty, &[]);
    assert!(miss_keys(&out).is_empty(), "{:?}", out.all_causes);
    assert!(out.causes.is_empty(), "{:?}", out.causes);
}

/// A declarator Kiln WP-4477 still misses inside the real instantiation
/// `CD<n::S>`: Kiln frames the miss `instantiation`.
const INSTANTIATION_SRC: &str = "\
struct Base { struct X { int m; }; };
namespace n { struct S : Base { struct X { int m; }; }; }
template <class T> struct CD { void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X); };
CD<n::S> x;
";

/// The keys of `out` whose every cause includes Kiln's spec-row miss, with
/// the miss's cause and what the tier reads of the key.
fn miss_keys(out: &Output) -> Vec<(Cause, &slip_digest::OutcomeKey)> {
    out.all_causes
        .iter()
        .zip(&out.outcome_keys)
        .filter_map(|((key, causes), o)| {
            assert_eq!(*key, o.key, "outcome_keys follows all_causes");
            causes
                .iter()
                .find(|c| **c == SPEC_MISS_CAUSE || **c == SPEC_MISS_DISCARDED)
                .map(|c| (*c, o))
        })
        .collect()
}

/// What the tier reads of each indeterminate key of `out`, as the verify
/// job gives it (`slip_cli` `verify_job::key_facts`).
fn key_facts(out: &Output) -> Vec<slip_verify::outcome::KeyFacts> {
    out.all_causes
        .iter()
        .zip(&out.outcome_keys)
        .map(|((key, causes), o)| slip_verify::outcome::KeyFacts {
            key: *key,
            pending_defaults: o.pending_defaults.clone(),
            kinds: o.kinds.clone(),
            causes: causes.iter().map(ToString::to_string).collect(),
            subst_kind: o.subst_kind.to_owned(),
            template: o.template.clone(),
        })
        .collect()
}

/// Step 5 over a pre and a post source, with no rule: the findings are
/// every indeterminate key, and the tier decides them.
fn tier_of(
    pre_src: &str,
    post_src: &str,
) -> Result<slip_model::verdict::ByOutcome, slip_verify::outcome::Refused> {
    tier_of_with(pre_src, post_src, |_| {})
}

/// [`tier_of`], with `edit` applied to each image's key facts before the
/// tier reads them.
fn tier_of_with(
    pre_src: &str,
    post_src: &str,
    edit: impl Fn(&mut [slip_verify::outcome::KeyFacts]),
) -> Result<slip_model::verdict::ByOutcome, slip_verify::outcome::Refused> {
    use slip_verify::outcome::{Image, by_outcome};
    let empty = RuleTable::empty();
    let pre = digest_cpp(&[("main.cpp", pre_src)], "main.cpp", &empty, &[]);
    let post = digest_cpp(&[("main.cpp", post_src)], "main.cpp", &empty, &[]);
    let pre_groups: Vec<&Group> = pre.digests.groups.iter().collect();
    let post_groups: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pre_groups, &post_groups, &Exemptions::default())
        .expect("comparable digests");
    let (mut pre_keys, mut post_keys) = (key_facts(&pre), key_facts(&post));
    edit(&mut pre_keys);
    edit(&mut post_keys);
    let pre_image = Image { keys: &pre_keys, groups: &pre_groups, counters: &pre.counters };
    let post_image = Image { keys: &post_keys, groups: &post_groups, counters: &post.counters };
    by_outcome(
        &cmp.findings,
        &pre_image,
        &post_image,
        cmp.accepted.len(),
        &cmp.indeterminate_attempts,
    )
}

/// WP-350: a miss Kiln frames as a discarded substitution with no key is
/// owed as the waivable class, on an operand unit, and the tier waives
/// it: the observer whose only finding it is is `verified-by-outcome`,
/// with the miss in its census under kind `operands`.
#[test]
fn wp350_a_miss_in_a_discarded_substitution_is_waived_on_its_operand_unit() {
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", DISCARDED_SRC)], "main.cpp", &empty, &[]);
    let misses = miss_keys(&out);
    assert!(!misses.is_empty(), "Kiln misses a row here: {:?}", out.all_causes);
    for (cause, o) in &misses {
        assert_eq!(*cause, SPEC_MISS_DISCARDED, "{o:?}");
        assert_eq!(o.kinds, [KeyKind::Operands], "an operand unit owes it: {o:?}");
        assert_eq!(o.subst_kind, slip_verify::outcome::OPERANDS, "{o:?}");
        assert!(!o.template.is_empty(), "the census names its entity: {o:?}");
    }
    let b = tier_of(DISCARDED_SRC, DISCARDED_SRC).expect("in the tier");
    assert!(
        b.waived.iter().any(|w| w.cause == "kiln/spec-row-miss" && w.kind == "operands"),
        "{b:?}"
    );
}

/// WP-350: a miss Kiln frames as a real instantiation stays the gate
/// class, and the observer stays out of the tier at R2.
#[test]
fn wp350_a_miss_in_a_real_instantiation_keeps_the_observer_out() {
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", INSTANTIATION_SRC)], "main.cpp", &empty, &[]);
    let misses = miss_keys(&out);
    assert!(!misses.is_empty(), "Kiln misses a row here: {:?}", out.all_causes);
    for (cause, o) in &misses {
        assert_eq!(*cause, SPEC_MISS_CAUSE, "{o:?}");
    }
    let refused = tier_of(INSTANTIATION_SRC, INSTANTIATION_SRC).expect_err("out of the tier");
    assert_eq!(refused.rule(), "r2", "{refused}");
}

/// WP-350: the frame is read per miss: in one translation unit with both,
/// the discarded miss stays the waivable class and the instantiation's
/// the gate, and the gate keeps the observer out.
#[test]
fn wp350_each_miss_keeps_its_own_class_and_a_gate_keeps_the_observer_out() {
    let both = format!("{DISCARDED_SRC}{INSTANTIATION_SRC}");
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", &both)], "main.cpp", &empty, &[]);
    let causes: Vec<Cause> = miss_keys(&out).into_iter().map(|(c, _)| c).collect();
    assert!(causes.contains(&SPEC_MISS_CAUSE), "{causes:?}");
    assert!(causes.contains(&SPEC_MISS_DISCARDED), "{causes:?}");
    assert_eq!(tier_of(&both, &both).map_err(|r| r.rule()), Err("r2"));
}

/// WP-350: the census names an operand unit's entity only on a key the
/// tier can waive. A key a gate-class miss keeps out still reads as an
/// operand unit's, but is not named: a name prints the entity's
/// signature, which nested alias templates can make exponential
/// (`depth_dag` `mf1_alias_cold_first`).
#[test]
fn wp350_an_operand_key_the_tier_cannot_waive_is_not_named() {
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", INSTANTIATION_SRC)], "main.cpp", &empty, &[]);
    let misses = miss_keys(&out);
    assert!(!misses.is_empty(), "Kiln misses a row here: {:?}", out.all_causes);
    for (_, o) in &misses {
        assert_eq!(o.kinds, [KeyKind::Operands], "an operand unit owes it: {o:?}");
        assert_eq!(o.subst_kind, slip_verify::outcome::OPERANDS, "{o:?}");
        assert!(o.template.is_empty(), "a key the tier cannot waive is not named: {o:?}");
    }
}

/// An implicit deduction guide's specialisation that Kiln misses a row in
/// (the real instantiation for `n::S`) and that no unit decides: the miss
/// is `<order>`'s to pay (design 231r §4 point 3), on its operand unit.
/// Since Kiln WP-4850 a default template argument (`class =
/// void_t<typename U::X>`) has its row, so the miss is a parameter's
/// declarator Kiln still misses (head coverage's `bg_hole_param`).
const ORDER_MISS_SRC: &str = "\
template <class...> using void_t = void;
namespace n { struct S { struct X {}; }; }
template <class T> struct D { template <class U> D(T, U, \
void (*(*)(int (*[sizeof(void_t<typename U::X> *)])(int)))(typename U::X) = nullptr) {} \
D(int, n::S) {} };
D d{1, n::S{}};
";

/// The key of `<order>`'s operand unit (`spec/digest.md` §2.4): kind
/// `operands` under the order unit's key. Formed from the key, not read
/// from the unit's name, which an entity would change.
fn order_operands_key() -> Digest {
    let order = Key { kind: KeyKind::Order, parent: Parent::Root, name: Name::Order, disc: None };
    Key {
        kind: KeyKind::Operands,
        parent: Parent::Unit(order.id()),
        name: Name::Operands,
        disc: None,
    }
    .id()
}

/// WP-355 (`spec/verify.md` §4 step 5 R2: `<order>` stays out whatever
/// the class of its miss). `<order>`'s operand unit is of key kind 35,
/// like an entity's, but has no entity and no read: what the tier reads
/// of its key carries no `operands` word and names nothing, so R2 never
/// admits it. Pins the walk (`outcome_keys`) and the unit (`<order>`'s
/// operand unit built with neither an entity nor a read).
#[test]
fn wp355_order_operand_key_carries_no_operands_word() {
    let empty = RuleTable::empty();
    let out = digest_cpp(&[("main.cpp", ORDER_MISS_SRC)], "main.cpp", &empty, &[]);
    let order = order_operands_key();
    let causes = out.all_causes.iter().find(|(k, _)| *k == order).map(|(_, c)| c);
    assert_eq!(causes, Some(&vec![SPEC_MISS_CAUSE]), "<order> pays the miss: {:?}", out.all_causes);
    let o = out.outcome_keys.iter().find(|o| o.key == order).expect("an indeterminate key");
    assert_eq!(o.kinds, [KeyKind::Operands], "an operand unit's key: {o:?}");
    assert_eq!(o.subst_kind, "", "<order> is not an entity's operand unit: {o:?}");
    assert_eq!(o.template, "", "<order>'s operand unit names no entity: {o:?}");
    let refused = tier_of(ORDER_MISS_SRC, ORDER_MISS_SRC).expect_err("out of the tier");
    assert_eq!(refused, slip_verify::outcome::Refused::Kind { key: order }, "{refused}");
}

/// WP-355: the waivable class does not admit `<order>` either. Every miss
/// `<order>` pays in a discarded substitution makes it owe
/// `unaccounted kiln/spec-row-miss` (`Ledger::order_gaps`, its unit test
/// `wp350_a_debtor_owes_the_discarded_class_only_if_every_miss_is`); no
/// Kiln record found reaches that today, so the miss of
/// [`ORDER_MISS_SRC`] is given that class here, on the facts the walk
/// gives. The tier still refuses the key at R2: with the `operands` word
/// it would pass R2 and R3 and the observer would be `verified-by-outcome`.
#[test]
fn wp355_order_stays_out_of_the_tier_whatever_the_class_of_its_miss() {
    let order = order_operands_key();
    let discarded = |keys: &mut [slip_verify::outcome::KeyFacts]| {
        let k = keys.iter_mut().find(|k| k.key == order).expect("<order>'s key");
        assert_eq!(k.causes, [SPEC_MISS_CAUSE.to_string()], "{k:?}");
        k.causes = vec![SPEC_MISS_DISCARDED.to_string()];
    };
    let refused = tier_of_with(ORDER_MISS_SRC, ORDER_MISS_SRC, discarded).expect_err("out");
    assert_eq!(refused, slip_verify::outcome::Refused::Kind { key: order }, "{refused}");
    // Control: the same facts with the word an entity's operand unit
    // carries are waived, so R2 is what keeps `<order>` out.
    let as_entity = |keys: &mut [slip_verify::outcome::KeyFacts]| {
        discarded(keys);
        let k = keys.iter_mut().find(|k| k.key == order).expect("<order>'s key");
        k.subst_kind = slip_verify::outcome::OPERANDS.to_owned();
    };
    let b = tier_of_with(ORDER_MISS_SRC, ORDER_MISS_SRC, as_entity).expect("the word admits it");
    assert!(
        b.waived.iter().any(|w| w.cause == "kiln/spec-row-miss" && w.kind == "operands"),
        "{b:?}"
    );
}
