//! Review probe: the invariance of `rule_table_invariance.rs` under the
//! other non-matching tables `inert.rs` uses (a namespace rule, a rule of
//! every kind, and a rule of every kind under every parent the source
//! declares), over the PR's cases plus further shapes whose instantiated
//! member name may differ from its pattern's (dependent using-declarations,
//! injected names, generic lambdas, anonymous unions, a structured binding
//! in a function template, deduction guides).

use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::Digest;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};

fn id(s: &str) -> Name {
    Name::Identifier(format!("zz_absent_{s}").into_bytes())
}

const ABSENT_DISC: Digest = Digest([0x5a; 32]);

fn rule(parent: Parent, kind: KeyKind, name: Name, disc: Option<Digest>, to: &str) -> Rule {
    Rule { parent, kind, name, disc, to_parent: parent, to_name: id(to) }
}

fn absent_class() -> Parent {
    Parent::Unit(
        Key { kind: KeyKind::Class, parent: Parent::Root, name: id("class"), disc: None }.id(),
    )
}

fn namespace_table() -> RuleTable {
    RuleTable::new(vec![rule(Parent::Root, KeyKind::Namespace, id("ns"), None, "ns_old")])
        .expect("a table")
}

fn every_kind_table() -> RuleTable {
    RuleTable::new(vec![
        rule(Parent::Root, KeyKind::Namespace, id("ns"), None, "ns_old"),
        rule(Parent::Root, KeyKind::Class, id("class"), None, "class_old"),
        rule(Parent::Root, KeyKind::Function, id("fn"), Some(ABSENT_DISC), "fn_old"),
        rule(
            absent_class(),
            KeyKind::Function,
            Name::Identifier(b"f".to_vec()),
            Some(ABSENT_DISC),
            "f_old",
        ),
        rule(Parent::Root, KeyKind::Variable, id("var"), None, "var_old"),
    ])
    .expect("a table")
}

fn declared_parent_table(base: &slip_digest::Output) -> RuleTable {
    let mut parents: Vec<Digest> =
        base.digests.groups.iter().flat_map(|g| g.units.iter().flatten()).map(|u| u.key).collect();
    parents.sort();
    parents.dedup();
    let mut rules = Vec::new();
    for p in parents {
        let p = Parent::Unit(p);
        rules.push(rule(p, KeyKind::Namespace, id("ns"), None, "ns_old"));
        rules.push(rule(p, KeyKind::Class, id("class"), None, "class_old"));
        rules.push(rule(p, KeyKind::Function, id("fn"), None, "fn_old"));
        rules.push(rule(p, KeyKind::Variable, id("var"), None, "var_old"));
    }
    RuleTable::new(rules).expect("a table")
}

fn digest_snippet(
    src: &str,
    rules: &RuleTable,
    read_only: ReadOnly<'_>,
    rule_use: bool,
) -> slip_digest::Output {
    let snippet = slip_kiln::snippet::Snippet {
        files: &[("main.cpp", src)],
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra::default();
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let path =
            |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
        let input = Input { ast, sm, subject_path: &path, inclusions: Some(inclusions) };
        let options = Options {
            rules,
            read_only,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use,
            reach_net: false,
            owned_lists: false,
        };
        slip_digest::digest(&input, &options)
    })
    .expect("parse succeeded")
}

const CASES: &[(&str, &str)] = &[
    (
        "inheriting_ctor_via_injected_base_name",
        "template <class D> struct Base { Base(int) {} };\n\
         template <class T> struct Derived : Base<Derived<T>> {\n\
           using Derived::Base::Base;\n\
         };\n\
         Derived<int> d(1);\n",
    ),
    (
        "inheriting_ctor_from_template_param",
        "struct Base { Base(int) {} };\n\
         template <class T> struct Derived : T {\n\
           using T::T;\n\
         };\n\
         Derived<Base> d(1);\n",
    ),
    (
        "inheriting_ctor_template_id",
        "template <class T> struct Base { Base(T) {} };\n\
         template <class T> struct Derived : Base<T> {\n\
           using Base<T>::Base;\n\
         };\n\
         Derived<int> d(1);\n",
    ),
    (
        "dependent_using_operators",
        "template <class T> struct Base {\n\
           Base& operator=(const Base&) = default;\n\
           int operator()(int x) const { return x; }\n\
           int operator[](int x) const { return x; }\n\
         };\n\
         template <class T> struct Derived : Base<T> {\n\
           using Base<T>::operator=;\n\
           using Base<T>::operator();\n\
           using Base<T>::operator[];\n\
         };\n\
         int g(Derived<int> d) { return d(1) + d[2]; }\n",
    ),
    (
        "dependent_using_typename",
        "template <class T> struct Base { using type = T; };\n\
         template <class T> struct Derived : Base<T> {\n\
           using typename Base<T>::type;\n\
           type v{};\n\
         };\n\
         Derived<int> d;\n",
    ),
    (
        "generic_lambda_in_template",
        "template <class T> int f(T t) {\n\
           auto l = [](auto x) { return x + 1; };\n\
           return l(t);\n\
         }\n\
         int g() { return f(1); }\n",
    ),
    (
        "anonymous_union_in_template",
        "template <class T> struct Box { union { T a; int b; }; };\n\
         int g() { Box<int> b{}; return b.b; }\n",
    ),
    (
        "structured_binding_in_function_template",
        "struct P { int a; int b; };\n\
         template <class T> int f(T t) { auto [x, y] = t; return x + y; }\n\
         int g() { return f(P{1, 2}); }\n",
    ),
    (
        "deduction_guide_and_ctor",
        "template <class T> struct W { W(T*) {} };\n\
         template <class T> W(T*) -> W<T>;\n\
         int i = 0;\n\
         W w(&i);\n",
    ),
    (
        "member_template_of_class_template",
        "template <class T> struct Outer {\n\
           template <class U> struct Inner { Inner() {} ~Inner() {} int foo() { return 1; } };\n\
           template <class U> int bar(U) { return 2; }\n\
         };\n\
         int g() { Outer<int>::Inner<long> x; Outer<int> o; return x.foo() + o.bar(1L); }\n",
    ),
    (
        "friend_defined_in_class_template",
        "template <class T> struct Box {\n\
           friend int peek(Box) { return 1; }\n\
         };\n\
         int g() { return peek(Box<int>{}); }\n",
    ),
    (
        "local_class_in_function_template_with_members",
        "template <class T> int f() {\n\
           struct L { T v; L() : v() {} int get() const { return 1; } operator int() const { return 2; } };\n\
           L l; return l.get() + int(l);\n\
         }\n\
         int g() { return f<int>(); }\n",
    ),
    (
        "conversion_to_dependent_type",
        "template <class T> struct Box {\n\
           operator T() const { return T{}; }\n\
         };\n\
         int f(Box<int> b) { return static_cast<int>(b); }\n",
    ),
    (
        "inheriting_ctor_in_namespace",
        "namespace n {\n\
           template <class D> struct Base { Base(int) {} };\n\
           template <class T> struct Derived : Base<Derived<T>> {\n\
             using Derived::Base::Base;\n\
           };\n\
         }\n\
         n::Derived<int> d(1);\n",
    ),
];

#[test]
fn zz_non_matching_tables_of_every_kind_keep_keys() {
    let empty = RuleTable::empty();
    let mut diffs = Vec::new();
    for (label, src) in CASES {
        let base = digest_snippet(src, &empty, ReadOnly::NO_FILE, false);
        let tables = [
            ("namespace", namespace_table()),
            ("every_kind", every_kind_table()),
            ("declared_parent", declared_parent_table(&base)),
        ];
        for (t_label, table) in &tables {
            for (ro_label, ro) in [("owned", ReadOnly::NO_FILE), ("ro", ReadOnly::EVERY_FILE)] {
                let got = digest_snippet(src, table, ro, true);
                if base.digests != got.digests
                    || base.names != got.names
                    || base.causes != got.causes
                    || !got.rule_use.is_empty()
                {
                    diffs.push(format!(
                        "{label} [{t_label}/{ro_label}]: digests_eq={} names_eq={} causes_eq={} rule_use={}",
                        base.digests == got.digests,
                        base.names == got.names,
                        base.causes == got.causes,
                        got.rule_use.len()
                    ));
                }
            }
        }
    }
    assert!(diffs.is_empty(), "differences under non-matching tables:\n{}", diffs.join("\n"));
}
