//! zz review-189 probes (untracked). Based on gpat.rs harness. WP-189 — G-pat: definition-context found sets,
//! the operator join (`PatternNode::Oper`), Option 2 `non_overloadable`, `sel`,
//! conditions 1 & 2 (`scoped`, `hider`), S6 exclusions, cross-observer witness
//! fold, and `pattern_unwitnessed` residue (`spec/digest.md` §8.1;
//! `docs/design/notes/m4-trusted-base-gaps.md` §3, §6.2; `docs/wp/WP-189.md`).

#![allow(
    dead_code, unused_imports, unused_variables,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "integration test suite with multi-case C++ fixtures"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::{
    Detail, Input, Options, Output, ReadOnly, Relax, RelaxTables, digest, digest_relaxed,
};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::agreement::{Binding, RuleUse};
use slip_model::declared::Declared;
use slip_model::digests::{Group, SCHEME, tu_digest};
use slip_model::formats::content_id;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::names::Names;
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::relaxed::Accepted;
use slip_model::result::State as ResultState;
use slip_model::verdict::{FindingKind, Verdict, VerdictKind};
use slip_model::{Counter, Phase, Shard, Status};
use slip_verify::compare::{Comparison, Exemptions, RelaxedContext, compare_groups_full};
use slip_verify::conclude::{Facts, Scan, conclude};
use slip_verify::run::{Header, MapShard, Report};

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

fn ns_rule(post_name: &str, pre_name: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn nested_ns_rule(parent_ns: &str, post_name: &str, pre_name: &str) -> Rule {
    let parent_key = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(parent_ns.as_bytes().to_vec()),
        disc: None,
    }
    .id();
    Rule {
        parent: Parent::Unit(parent_key),
        kind: KeyKind::Namespace,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(parent_key),
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn class_rule(post_name: &str, pre_name: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Class,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn assert_strict_identical(a: &Output, b: &Output, label: &str) {
    assert_eq!(a.digests, b.digests, "{label}: strict digests moved under Relax");
    assert_eq!(a.causes, b.causes, "{label}: causes moved under Relax");
    assert_eq!(a.names, b.names, "{label}: names moved under Relax");
    assert_eq!(a.rule_use, b.rule_use, "{label}: rule_use moved under Relax");
    assert_eq!(a.kept, b.kept, "{label}: kept moved under Relax");
    assert_eq!(a.name_strings, b.name_strings, "{label}: name_strings moved under Relax");
    let non_relax = |o: &Output| -> Vec<_> {
        o.counters.iter().filter(|c| !c.name.starts_with("digest.relax.")).cloned().collect()
    };
    assert_eq!(non_relax(a), non_relax(b), "{label}: strict counters moved under Relax");
}

struct PairSpec<'a> {
    pre_files: &'a [(&'a str, &'a str)],
    post_files: &'a [(&'a str, &'a str)],
    /// Files treated as read-only (dependencies) on the post side.
    read_only_files: &'a [&'a str],
    rules: Vec<Rule>,
    /// Post-image display-name substrings whose keys are added to `Declared.created`.
    created_names: &'a [&'a str],
    /// Post-image display-name substrings whose keys are added to `Declared.changed`.
    changed_names: &'a [&'a str],
    /// Pre-image display-name substrings whose keys are added to `Declared.removed`.
    removed_names: &'a [&'a str],
    /// Whether `post_files` is allowed to have parse errors (e.g. `s12-b-body`).
    allow_post_errors: bool,
    /// Optional explicit override for `RelaxTables` (defaults to `from_written_refs`).
    tables_override: Option<RelaxTables<'static>>,
}

impl PairSpec<'_> {
    fn base() -> Self {
        PairSpec {
            pre_files: &[],
            post_files: &[],
            read_only_files: &[],
            rules: Vec::new(),
            created_names: &[],
            changed_names: &[],
            removed_names: &[],
            allow_post_errors: false,
            tables_override: None,
        }
    }
}

struct PairResult {
    pre_out: Output,
    post_out: Output,
    post_errors: u32,
    comparison: Option<Comparison>,
    ns_used: bool,
}

impl PairResult {
    fn cmp(&self) -> &Comparison {
        self.comparison.as_ref().expect("comparison ran (post parsed cleanly)")
    }

    fn findings(&self) -> &[slip_model::verdict::Finding] {
        &self.cmp().findings
    }

    fn accepted(&self) -> &[Accepted] {
        &self.cmp().accepted
    }

    fn has_finding(&self, kind: FindingKind) -> bool {
        self.findings().iter().any(|f| f.kind == kind)
    }

    fn counter(out: &Output, name: &str) -> u64 {
        out.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
    }
}

fn run_pair(spec: &PairSpec<'_>) -> PairResult {
    let rules_table = RuleTable::new(spec.rules.clone()).expect("valid rule table");
    let has_ns_rule = spec.rules.iter().any(|r| r.kind == KeyKind::Namespace);
    let ro_owned: Vec<Vec<u8>> =
        spec.read_only_files.iter().map(|s| s.as_bytes().to_vec()).collect();

    // Step 1: parse and digest post-image under rules.
    let post_snippet =
        Snippet { files: spec.post_files, main: "main.cpp", include: &[""], std: "c++20" };
    let (post_errors, post_out, post_base) =
        parse_with_tables(&post_snippet, &Extra::default(), |p| {
            if !spec.allow_post_errors {
                assert_eq!(p.errors, 0, "post parse errors:\n{}", p.diagnostics);
            }
            if p.errors > 0 {
                return (p.errors, None, None);
            }
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
            let ro_ids: BTreeSet<slip_kiln::kiln::source::FileId> =
                p.sm.file_ids()
                    .filter(|&f| {
                        let fp = path(f);
                        ro_owned.iter().any(|r| fp.ends_with(r.as_slice()))
                    })
                    .collect();
            let is_ro = |f| ro_ids.contains(&f);
            let read_only =
                if ro_owned.is_empty() { ReadOnly::NO_FILE } else { ReadOnly::new(&is_ro) };
            let opts = Options {
                rules: &rules_table,
                read_only,
                existing: &[],
                existing_local: &[],
                detail: Detail::All,
                names: true,
                rule_use: !spec.rules.is_empty(),
                owned_lists: false,
            };
            let base = digest(&input, &opts);
            let tables = spec
                .tables_override
                .unwrap_or_else(|| RelaxTables::from_written_refs(&p.ast.written_refs, None));
            let out = digest_relaxed(&input, &opts, &[], Relax::production(tables));
            (p.errors, Some(out), Some(base))
        })
        .expect("post snippet runs");

    if post_errors > 0 {
        let dummy = Output {
            digests: slip_model::digests::Digests {
                scheme: SCHEME,
                tu: Digest([0; 32]),
                groups: Vec::new(),
                alt: None,
            },
            counters: Vec::new(),
            causes: Vec::new(),
            names: Vec::new(),
            rule_use: Vec::new(),
            kept: Vec::new(),
            name_strings: Vec::new(),
            namespace_parts: Vec::new(),
            namespace_openings: Vec::new(),
            namespace_surplus: Vec::new(),
            made: Vec::new(),
            fixed: Vec::new(),
            rebuilt: slip_digest::RebuiltOutput::default(),
            existing_use: slip_model::ExistingUse::default(),
            relaxed: Vec::new(),
            relax_missing: Vec::new(),
            relax_scope: None,
            owned_lists: Vec::new(),
            owned_unkeyed: 0,
        };
        return PairResult {
            pre_out: dummy.clone(),
            post_out: dummy,
            post_errors,
            comparison: None,
            ns_used: false,
        };
    }

    let post_out = post_out.expect("post_out");
    let post_base = post_base.expect("post_base");
    assert_strict_identical(&post_base, &post_out, "post");

    let ns_used = post_out.rule_use.iter().any(|u| {
        usize::try_from(u.rule)
            .ok()
            .and_then(|i| rules_table.rules().get(i))
            .is_some_and(|r| r.kind == KeyKind::Namespace)
            && (u.via > 0 || u.direct > 0 || u.kept_via > 0)
    });

    // Step 4: parse and digest pre-image under empty rules with step 1's RelaxScope.
    let pre_snippet =
        Snippet { files: spec.pre_files, main: "main.cpp", include: &[""], std: "c++20" };
    let no_rules = RuleTable::empty();
    let (pre_out, pre_base) = parse_with_tables(&pre_snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "pre parse errors:\n{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
        let opts = Options {
            rules: &no_rules,
            read_only: ReadOnly::EVERY_FILE,
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            owned_lists: false,
        };
        let base = digest(&input, &opts);
        let tables = spec
            .tables_override
            .unwrap_or_else(|| RelaxTables::from_written_refs(&p.ast.written_refs, None));
        let out = match &post_out.relax_scope {
            Some(scope) => digest_relaxed(&input, &opts, &[], Relax::for_pre(tables, scope)),
            None => digest(&input, &opts),
        };
        (out, base)
    })
    .expect("pre snippet runs");
    assert_strict_identical(&pre_base, &pre_out, "pre");

    let find_keys = |names: &[(Digest, String)], needles: &[&str]| -> Vec<Digest> {
        let mut ks = Vec::new();
        for needle in needles {
            let mut hits = 0usize;
            for (k, n) in names {
                if n.contains(needle) {
                    ks.push(*k);
                    hits += 1;
                }
            }
            assert!(hits > 0, "expected unit name matching `{needle}` in {names:?}");
        }
        ks.sort();
        ks.dedup();
        ks
    };

    let created = find_keys(&post_out.names, spec.created_names);
    let changed = find_keys(&post_out.names, spec.changed_names);
    let removed = find_keys(&pre_out.names, spec.removed_names);
    let declared = Declared::new(spec.rules.clone(), changed, created, removed).expect("declared");
    let exemptions = Exemptions::from_declared(&declared);

    let pre_g: Vec<&Group> = pre_out.digests.groups.iter().collect();
    let post_g: Vec<&Group> = post_out.digests.groups.iter().collect();
    let post_alts = post_out.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let claim_holds = |_: u64| false;
    let rcx = RelaxedContext {
        pre: &pre_out.relaxed,
        post: &post_out.relaxed,
        has_namespace_rule: has_ns_rule,
        namespace_rule_used: ns_used,
        claim_holds: &claim_holds,
    };
    let comparison =
        compare_groups_full(&pre_g, &post_g, post_alts, &exemptions, Some(&rcx)).expect("compare");

    PairResult { pre_out, post_out, post_errors, comparison: Some(comparison), ns_used }
}

// ===========================================================================
// review-189 probes
// ===========================================================================

fn show(label: &str, r: &PairResult) {
    println!("=== {label}");
    if r.post_errors > 0 {
        println!("  POST PARSE ERRORS: {}", r.post_errors);
        return;
    }
    let c = r.cmp();
    println!("  ns_used={}", r.ns_used);
    for f in &c.findings {
        println!("  FINDING {:?} {}", f.kind, f.name);
    }
    for a in &c.accepted {
        println!(
            "  ACCEPTED {} changed={:?}",
            a.name,
            a.changed.iter().map(|x| (x.index, x.rows)).collect::<Vec<_>>()
        );
    }
    for (side, out) in [("pre", &r.pre_out), ("post", &r.post_out)] {
        for u in &out.relaxed {
            for (i, s) in u.sites.iter().enumerate() {
                println!(
                    "  {side} unit {} site {i}: rows={} hider={} nonov={} spine={} elems={:?}",
                    u.name,
                    s.rows,
                    s.hider,
                    s.non_overloadable,
                    s.constraint_spine,
                    s.elems.iter().map(|e| e.scoped).collect::<Vec<_>>()
                );
            }
        }
        let cs: Vec<String> = out
            .counters
            .iter()
            .filter(|c| c.name.starts_with("digest.relax.") && c.value > 0)
            .map(|c| format!("{}={}", c.name, c.value))
            .collect();
        println!("  {side} counters: {}", cs.join(" "));
    }
}

fn probe(label: &str, dep: &str, pre: &str, post: &str) -> PairResult {
    let pre_m = format!("#include \"dep.h\"\n{pre}");
    let post_m = format!("#include \"dep.h\"\n{post}");
    let r = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep), ("main.cpp", &pre_m)],
        post_files: &[("dep.h", dep), ("main.cpp", &post_m)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        allow_post_errors: true,
        ..PairSpec::base()
    });
    show(label, &r);
    r
}

/// The template text with NS replaced on each side.
fn both(label: &str, dep: &str, body: &str) -> PairResult {
    let pre = body.replace("NS", "legacy");
    let post = body.replace("NS", "acme");
    probe(label, dep, &pre, &post)
}

const DEP_A: &str = r"
    namespace legacy { inline int f(int) { return 1; } }
    inline int f(long) { return 2; }
    namespace adl { struct S {}; inline int f(S) { return 3; } }
";

#[test]
fn zz_q1() {
    both("A1 int/long body, g(1) in run", DEP_A,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(1); }");
    both("A2 int/long body, only g(adl::S) in run", DEP_A,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::S{}); }");
    both("A3 long only g(1L) in run", DEP_A,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(1L); }");
    let dep_b = r"
        namespace adl { struct B {}; struct D : B {}; inline int f(B) { return 1; } }
        namespace acme { inline int f(adl::D) { return 2; } }
    ";
    both("B1 dest beats ADL, g(D) in run", dep_b,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::D{}); }");
    both("B2 dest beats ADL, only g(B) in run", dep_b,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::B{}); }");
    let dep_c = r"
        namespace dep { inline int f(int) { return 1; } }
        inline int f(long) { return 2; }
        namespace adl { struct S {}; inline int f(S) { return 3; } }
        namespace legacy { using namespace dep; }
    ";
    both("C2 using-directive in dep's legacy", dep_c,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::S{}); }");
    let dep_c3 = r"
        namespace dep { inline int f(int) { return 1; } }
        inline int f(long) { return 2; }
        namespace adl { struct S {}; inline int f(S) { return 3; } }
    ";
    both("C3 using-declaration at definition (moves)", dep_c3,
        "namespace NS { using dep::f; template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(1L); }");
    let dep_d = r"
        namespace legacy { inline int f(int) { return 1; } }
        inline int f(long) { return 2; }
        namespace adl { struct S { friend int f(S) { return 3; } }; }
    ";
    both("D hidden friend witness", dep_d,
        "namespace NS { template <class T> int g(T t) { return f(t); } }\n int u() { return NS::g(adl::S{}); }");
    let dep_f = r"
        struct G {};
        inline bool operator==(G, G) { return true; }
        namespace legacy { inline bool operator!=(G, G) { return true; } }
    ";
    both("F rewritten != in run", dep_f,
        "namespace NS { template <class T> bool ne(T a, T b) { return a != b; } }\n bool u() { return NS::ne(G{}, G{}); }");
    let dep_f2 = r"
        struct G {};
        inline bool operator==(G, G) { return true; }
        namespace legacy { inline bool operator!=(G, G) { return true; } }
        namespace adl { struct S {}; inline bool operator!=(S, S) { return false; } }
    ";
    both("F2 rewritten != only S in run", dep_f2,
        "namespace NS { template <class T> bool ne(T a, T b) { return a != b; } }\n bool u() { return NS::ne(adl::S{}, adl::S{}); }");
    let dep_g = r"
        template <class T, unsigned long N> T* begin(T (&a)[N]) { return a; }
        namespace acme { template <class T> T* begin(T& x) { return &x; } }
        namespace adl { struct S { int* begin(); }; inline int* begin(S&) { return nullptr; } }
    ";
    both("G1 begin dest template, array in run", dep_g,
        "namespace NS { template <class T> auto bg(T& c) { return begin(c); } }\n int arr[3];\n auto u() { return NS::bg(arr); }");
    both("G2 begin, only adl::S in run", dep_g,
        "namespace NS { template <class T> auto bg(T& c) { return begin(c); } }\n adl::S s;\n auto u() { return NS::bg(s); }");
    both("H lambda in body g(1)", DEP_A,
        "namespace NS { template <class T> int g(T t) { return [&] { return f(t); }(); } }\n int u() { return NS::g(1); }");
    both("H2 generic lambda evaluated, enclosing-dependent g(1)", DEP_A,
        "namespace NS { template <class T> int g(T t) { return [&](auto) { return f(t); }(0); } }\n int u() { return NS::g(1); }");
    both("I default argument g(1)", DEP_A,
        "namespace NS { template <class T> int g(T t, int x = f(T{})) { return x; } }\n int u() { return NS::g(1); }");
    both("I2 default argument g(1) and g(S)", DEP_A,
        "namespace NS { template <class T> int g(T t, int x = f(T{})) { return x; } }\n int u() { return NS::g(1) + NS::g(adl::S{}); }");
    let dep_j = r"
        namespace legacy { inline int f(int) { return 1; } }
        inline long f(long) { return 2; }
        namespace adl { struct S {}; inline int f(S) { return 3; } }
    ";
    both("J requires-clause selects overload g(1)", dep_j,
        "namespace NS { template <class T> requires (sizeof(f(T{})) == sizeof(int)) int g(T) { return 1; }\n template <class T> int g(T) { return 2; } }\n int u() { return NS::g(1); }");
    both("J2 requires-clause both satisfied g(1)", dep_j,
        "namespace NS { template <class T> requires requires (T x) { f(x); } int g(T) { return 1; } }\n int u() { return NS::g(1); }");
    both("J3 requires-clause, only S", dep_j,
        "namespace NS { template <class T> requires requires (T x) { f(x); } int g(T) { return 1; } }\n int u() { return NS::g(adl::S{}); }");
    let dep_l = r"
        namespace legacy { inline int f(int) noexcept { return 1; } }
        inline int f(long) { return 2; }
    ";
    both("L noexcept", dep_l,
        "namespace NS { template <class T> void g(T t) noexcept(noexcept(f(t))) {} }\n constexpr bool b = noexcept(NS::g(1));");
    both("M decltype return", dep_j,
        "namespace NS { template <class T> auto g(T t) -> decltype(f(t)) { return f(t); } }\n auto u() { return NS::g(1); }");
    both("N if constexpr sizeof", dep_j,
        "namespace NS { template <class T> int g(T t) { if constexpr (sizeof(f(t)) == sizeof(int)) return 1; else return 2; } }\n int u() { return NS::g(1); }");
    both("O variable template", DEP_A,
        "namespace NS { template <class T> int v = f(T{}); }\n int u() { return NS::v<int>; }");
    both("P class template member", DEP_A,
        "namespace NS { template <class T> struct W { int m(T t) { return f(t); } }; }\n int u() { return NS::W<int>{}.m(1); }");
    both("Q default template argument", dep_j,
        "namespace NS { template <class T, class R = decltype(f(T{}))> R g(T t) { return R{}; } }\n auto u() { return NS::g(1); }");


}

const DEP_O: &str = r"
    namespace u { enum E { e0 }; inline int* operator+(int* p, E) { return p; } }
    using EE = u::E;
    struct W { operator int() const { return 0; } };
    struct X {};
    template <class U> using Ptr = U*;
    template <class U> using Id = U;
    template <class U> struct Wrap { using type = U; };
";

#[test]
fn zz_q2() {
    let cases: &[(&str, &str)] = &[
        ("O2a T* != T*", "template <class T> bool h(T* p, T* q) { return p != q; }\n bool k = NS::h((int*)0, (int*)0);"),
        ("O2b T* + typedef-enum", "template <class T> T* h(T* p, EE e) { return p + e; }\n int* k = NS::h((int*)0, u::e0);"),
        ("O2c T* + decltype(enum value)", "template <class T> T* h(T* p) { decltype(u::e0) e = u::e0; return p + e; }\n int* k = NS::h((int*)0);"),
        ("O2d T* + auto enum", "template <class T> T* h(T* p) { auto e = u::e0; return p + e; }\n int* k = NS::h((int*)0);"),
        ("O2e T* + class with conversion", "template <class T> T* h(T* p, W w) { return p + w; }\n int* k = NS::h((int*)0, W{});"),
        ("O2f T* == nullptr", "template <class T> bool h(T* p) { return p == nullptr; }\n bool k = NS::h((int*)0);"),
        ("O2g array of class == T*", "template <class T> bool h(T* p) { X arr[3]; return arr == p; }\n bool k = NS::h((X*)0);"),
        ("O2h T* ->* member ptr", "template <class T> int h(T* p, int T::* m) { return p->*m; }\n struct Y { int v; }; int k = NS::h((Y*)0, &Y::v);"),
        ("O2i T*, T*", "template <class T> T* h(T* p, T* q) { return (p, q); }\n int* k = NS::h((int*)0, (int*)0);"),
        ("O2j T* && T*", "template <class T> bool h(T* p, T* q) { return p && q; }\n bool k = NS::h((int*)0, (int*)0);"),
        ("O2k Ptr<T> alias", "template <class T> bool h(Ptr<T> p, Ptr<T> q) { return p < q; }\n bool k = NS::h((int*)0, (int*)0);"),
        ("O2l Id<T> alias", "template <class T> bool h(Id<T> p, Id<T> q) { return p < q; }\n bool k = NS::h(1, 2);"),
        ("O2m typename Wrap<EE>::type + T*", "template <class T> T* h(T* p) { typename Wrap<EE>::type e{}; return p + e; }\n int* k = NS::h((int*)0);"),
        ("O2n unary * T*", "template <class T> T h(T* p) { return *p; }\n int k = NS::h((int*)0);"),
        ("O2o -T* + int(paren)", "template <class T> T* h(T* p, int n) { return (p) + (n); }\n int* k = NS::h((int*)0, 1);"),
        ("O2p T* += enum", "template <class T> T* h(T* p) { p += u::e0; return p; }\n int* k = NS::h((int*)0);"),
    ];
    for (label, body) in cases {
        let b = format!("namespace NS {{ {body}");
        // close the namespace after the template (first line)
        let mut parts = b.splitn(2, '\n');
        let first = parts.next().unwrap();
        let rest = parts.next().unwrap_or("");
        let text = format!("{first} }}\n{rest}");
        both(label, DEP_O, &text);
    }
}

const DEP_A3: &str = r"
    template <class T> concept C1 = sizeof(T) > 0;
    template <class T> concept C2 = sizeof(T) < 100;
";

#[test]
fn zz_q3() {
    let cases: &[(&str, &str)] = &[
        ("A-a head spine", "namespace NS { template <class T> requires C1<T> && C2<T> int h(T) { return 1; } }\n int k = NS::h(1);"),
        ("A-a2 head spine dependent bool values", "namespace NS { template <class T> requires T::a && T::b int h(T) { return 1; } }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::h(Z{});"),
        ("A-b paren spine", "namespace NS { template <class T> requires (T::a && T::b) int h(T) { return 1; } }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::h(Z{});"),
        ("A-c not", "namespace NS { template <class T> requires (!(T::a && T::b)) int h(T) { return 1; } }\n struct Z { static constexpr bool a = false, b = true; }; int k = NS::h(Z{});"),
        ("A-d fold", "namespace NS { template <class... T> requires (T::a && ...) int h(T...) { return 1; } }\n struct Z { static constexpr bool a = true; }; int k = NS::h(Z{}, Z{});"),
        ("A-e lambda requires", "namespace NS { template <class T> int h(T t) { auto l = []<class U> requires U::a && U::b (U) { return 1; }; return l(t); } }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::h(Z{});"),
        ("A-f nested requirement", "namespace NS { template <class T> requires requires { requires T::a && T::b; } int h(T) { return 1; } }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::h(Z{});"),
        ("A-g requires requires && C", "namespace NS { template <class T> requires requires (T t) { t; } && T::a int h(T) { return 1; } }\n struct Z { static constexpr bool a = true; }; int k = NS::h(Z{});"),
        ("A-h concept spine", "namespace NS { template <class T> concept C3 = T::a && T::b; template <class T> requires C3<T> int h(T) { return 1; } }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::h(Z{});"),
        ("A-i trailing member", "namespace NS { template <class T> struct K { int m() requires T::a && T::b { return 1; } }; }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::K<Z>{}.m();"),
        ("A-j static_assert", "namespace NS { template <class T> int h(T) { static_assert(T::a && T::b); return 1; } }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::h(Z{});"),
        ("A-k variable template not concept", "namespace NS { template <class T> constexpr bool v = T::a && T::b; }\n struct Z { static constexpr bool a = true, b = true; }; bool k = NS::v<Z>;"),
        ("A-l if constexpr", "namespace NS { template <class T> int h(T) { if constexpr (T::a && T::b) return 1; else return 0; } }\n struct Z { static constexpr bool a = true, b = true; }; int k = NS::h(Z{});"),
    ];
    for (label, body) in cases {
        both(label, DEP_A3, body);
    }
}

fn kiln_rows(label: &str, src: &str) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        println!("=== {label} errors={} {}", p.errors, p.diagnostics);
        let line = |loc: slip_kiln::kiln::source::Loc| {
            p.sm.presumed_line_col(p.sm.expansion_loc(loc)).map_or(0, |x| x.line)
        };
        let wr = &p.ast.written_refs;
        for (_, r) in wr.specs() {
            let e = wr.get(r.entry);
            let ent = r.entity.map(|d| line(p.ast.decls.get(d).loc()));
            println!("  row: site line {} adl_entry_flags={:#x} -> entity decl line {:?} flags={:#x}", line(e.range.lo), e.flags, ent, r.flags);
        }
        for i in 1..=p.ast.exprs.len() {
            let Some(x) = slip_kiln::kiln::ast::ExprId::try_new(i as u32) else { continue };
            let n = p.ast.exprs.get(x);
            if n.kind() == slip_kiln::kiln::ast::expr::ExprKind::UnresolvedLookupExpr {
                println!("  ULE line {} adl_bit={}", line(n.loc()), n.aux() & 1);
            }
        }
    })
    .expect("parses");
}

#[test]
fn zz_kiln_member_adl() {
    kiln_rows("member found, ADL bit, instantiation binding", r"
namespace n { struct X {}; inline int g(X) { return 1; } }
struct B {
  template <class T> static int g(T) { return 2; }
  template <class T> int call(T t) { return g(t); }
};
int u() { return B{}.call(n::X{}); }
");
}

#[test]
fn zz_kiln_member_adl2() {
    kiln_rows("noexcept-spec member template, no args", r"
struct B {
  template <class T> static constexpr bool S() { return true; }
  template <class T> void operator()(T&&) const noexcept(S<T&>()) {}
};
void u() { B{}(1); }
");
    kiln_rows("explicit targs member call with arg", r"
namespace n { struct X {}; template <class T> int g(X) { return 1; } }
struct B {
  template <class T> static int g(T) { return 2; }
  template <class T> int call(T t) { return g<T>(t); }
};
int u() { return B{}.call(n::X{}); }
");
    kiln_rows("noexcept-spec member, with arg", r"
namespace n { struct X {}; constexpr bool g(X) { return false; } }
struct B {
  template <class T> static constexpr bool g(T) { return true; }
  template <class T> void call(T t) noexcept(g(t)) {}
};
constexpr bool b = noexcept(B{}.call(n::X{}));
");
}

#[test]
fn zz_kiln_member_adl3() {
    kiln_rows("explicit targs member call, ADL candidate better", r"
namespace n { struct X {}; template <class T> int g(X, int) { return 1; } }
struct B {
  template <class T> static int g(T, long) { return 2; }
  template <class T> int call(T t) { return g<T>(t, 0); }
};
int u() { return B{}.call(n::X{}); }
");
}

#[test]
fn zz_q3_not_concept() {
    let dep = r"
        struct Base {};
        struct Box : Base {};
        struct Holder { static constexpr Box v{}; static constexpr Box w{}; };
        constexpr bool operator&&(Base, Base) { return false; }
        namespace acme { constexpr bool operator&&(Box, Box) { return true; } }
        template <class T> constexpr bool flag = true;
    ";
    both("Q3 concept with ! unparenthesised spine", dep,
        "namespace NS { template <class T> concept C = flag<T> && !(T::v && T::w);\n template <class T> int f(T) requires C<T> { return 1; }\n template <class T> int f(T) { return 2; } }\n int u() { return NS::f(Holder{}); }");
}
