//! Invariance of semantic digest keys under non-matching rule tables
//! (`spec/digest.md` §3.4 "Inert rules"): identical bytes digested under an
//! empty rule table vs a non-empty rule table whose rules match no entity in
//! the translation unit must produce identical group sums, unit keys, names,
//! and causes, regardless of read-only file classification; and pattern
//! following must replace an instantiated member's name only where a rule
//! actually changed the name along the pattern path.

use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

fn non_matching_rule_table() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Function,
        name: Name::Identifier(b"__slip_non_matching_rule_from__".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"__slip_non_matching_rule_to__".to_vec()),
    }])
    .expect("valid non-matching rule")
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
            tokens: &[],
            detail: Detail::All,
            names: true,
            rule_use,
            reach_net: false,
            owned_lists: false,
            symbols: false,
        };
        slip_digest::digest(&input, &options)
    })
    .expect("parse succeeded")
}

type UnitMap = std::collections::BTreeMap<(GroupClass, Vec<u8>, Digest), (Digest, u64, String)>;

fn describe_diff(empty: &slip_digest::Output, ruled: &slip_digest::Output) -> String {
    use std::collections::BTreeMap;
    let collect = |out: &slip_digest::Output| {
        let names: BTreeMap<Digest, &str> =
            out.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
        let mut units: UnitMap = BTreeMap::new();
        for g in &out.digests.groups {
            for u in g.units.iter().flatten() {
                units.insert(
                    (g.class, g.file.clone(), u.key),
                    (u.digest, u.flags, names.get(&u.key).copied().unwrap_or("").to_owned()),
                );
            }
        }
        units
    };
    let a = collect(empty);
    let b = collect(ruled);
    let mut lines = Vec::new();
    for (k, v) in &a {
        if b.get(k) != Some(v) {
            lines.push(format!(
                "  ONLY_EMPTY / CHANGED: class={:?} file={} key={} digest={} flags={} name={:?}",
                k.0,
                String::from_utf8_lossy(&k.1),
                k.2,
                v.0,
                v.1,
                v.2
            ));
        }
    }
    for (k, v) in &b {
        if a.get(k) != Some(v) {
            lines.push(format!(
                "  ONLY_RULED / CHANGED: class={:?} file={} key={} digest={} flags={} name={:?}",
                k.0,
                String::from_utf8_lossy(&k.1),
                k.2,
                v.0,
                v.1,
                v.2
            ));
        }
    }
    lines.join("\n")
}

/// Builds a single-rule table that renames the unique declared function unit
/// in `src` named `from_name` to `to_name` under the same parent.
fn rename_declared_fn_rule(src: &str, from_name: &str, to_name: &str) -> RuleTable {
    let snippet = slip_kiln::snippet::Snippet {
        files: &[("main.cpp", src)],
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra::default();
    let key = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm, inclusions) = (p.ast, p.sm, p.inclusions());
        let path =
            |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
        let input = Input { ast, sm, subject_path: &path, inclusions: Some(inclusions) };
        let empty = RuleTable::empty();
        let recs = slip_digest::records::records(&input, &empty, ReadOnly::NO_FILE, &[], &[], &[])
            .expect("records");
        let want_name = Name::Identifier(from_name.as_bytes().to_vec());
        let matches: Vec<_> = recs
            .into_iter()
            .filter(|r| {
                r.class == GroupClass::Declared
                    && r.key.as_ref().is_some_and(|k| {
                        matches!(k.kind, KeyKind::Function | KeyKind::FunctionTemplate)
                            && k.name == want_name
                    })
            })
            .collect();
        assert_eq!(
            matches.len(),
            1,
            "expected unique declared function named {from_name:?}, got: {:?}",
            matches.iter().map(|r| &r.name).collect::<Vec<_>>()
        );
        matches[0].key.clone().expect("unit has key")
    })
    .expect("parse succeeded");
    RuleTable::new(vec![Rule {
        parent: key.parent,
        kind: key.kind,
        name: key.name,
        disc: key.disc,
        to_parent: key.parent,
        to_name: Name::Identifier(to_name.as_bytes().to_vec()),
    }])
    .expect("valid rename rule")
}

#[test]
fn empty_vs_non_matching_rule_preserves_instantiated_member_keys() {
    let empty_rules = RuleTable::empty();
    let ruled = non_matching_rule_table();
    let cases = [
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
            "conversion_to_dependent_type",
            "template <class T> struct Box {\n\
               operator T() const { return T{}; }\n\
             };\n\
             int f(Box<int> b) { return static_cast<int>(b); }\n",
        ),
        (
            "dependent_using_conversion_and_member",
            "template <class T> struct Base {\n\
               int member() const { return 1; }\n\
               operator T() const { return T{}; }\n\
             };\n\
             template <class T> struct Derived : Base<T> {\n\
               using Base<T>::member;\n\
               using Base<T>::operator T;\n\
             };\n\
             int g(Derived<int> d) { return d.member() + static_cast<int>(d); }\n",
        ),
        (
            "inheriting_ctor_in_local_class_of_func_template",
            "template <class D> struct Base { Base(int) {} };\n\
             template <class T> void f() {\n\
               struct Local : Base<Local> {\n\
                 using Local::Base::Base;\n\
                 int x = 1;\n\
               };\n\
               Local l(1);\n\
               (void)l;\n\
             }\n\
             void g() { f<int>(); }\n",
        ),
        (
            "empty_unnamed_struct_in_template",
            "template <class T> struct Box { struct {}; };\nBox<int> b;\n",
        ),
        (
            "unnamed_enum_in_template",
            "template <class T> struct Box { enum { A = sizeof(T) }; };\nint x = Box<int>::A;\n",
        ),
    ];
    let mut diffs = Vec::new();
    for (label, src) in cases {
        let base = digest_snippet(src, &empty_rules, ReadOnly::NO_FILE, false);
        for (ro_label, ro) in
            [("owned", ReadOnly::NO_FILE), ("every_file_ro", ReadOnly::EVERY_FILE)]
        {
            let got = digest_snippet(src, &ruled, ro, true);
            if base.digests != got.digests
                || base.names != got.names
                || base.causes != got.causes
                || !got.rule_use.is_empty()
            {
                diffs.push(format!(
                    "CASE {label} ({ro_label}):\n{}\nrule_use={:?}",
                    describe_diff(&base, &got),
                    got.rule_use
                ));
            }
        }
    }
    assert!(diffs.is_empty(), "Found diffs under non-matching rule:\n{}", diffs.join("\n"));
}

#[test]
fn parent_relocation_preserves_instantiated_inheriting_ctor_key() {
    let pre_src = "namespace a {\n\
        template <class D> struct Base { Base(int) {} };\n\
        template <class T> struct Derived : Base<Derived<T>> {\n\
          using Derived::Base::Base;\n\
        };\n\
        Derived<int> d(1);\n\
    }\n";
    let post_src = "namespace b {\n\
        template <class D> struct Base { Base(int) {} };\n\
        template <class T> struct Derived : Base<Derived<T>> {\n\
          using Derived::Base::Base;\n\
        };\n\
        Derived<int> d(1);\n\
    }\n";
    let empty = RuleTable::empty();
    let rules = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"b".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"a".to_vec()),
    }])
    .expect("valid namespace relocation rule");
    let pre = digest_snippet(pre_src, &empty, ReadOnly::NO_FILE, false);
    let post = digest_snippet(post_src, &rules, ReadOnly::NO_FILE, true);
    assert_eq!(
        pre.digests,
        post.digests,
        "parent relocation must not alter inheriting-ctor using-declaration key:\n{}",
        describe_diff(&pre, &post)
    );
    assert_eq!(pre.causes, post.causes);
}

#[test]
fn matching_rule_maps_pattern_member_and_refuses_wrong_twins() {
    let empty = RuleTable::empty();

    // 1. Right twin (single-level template member rename): rule on pattern
    //    `Box::bar -> Box::foo` must still map the instantiated member `Box<int>::bar`.
    let pre_single = "template <class T> struct Box { int foo() { return 1; } };\n\
        int g(Box<int> b) { return b.foo(); }\n";
    let post_single = "template <class T> struct Box { int bar() { return 1; } };\n\
        int g(Box<int> b) { return b.bar(); }\n";
    let pre_s = digest_snippet(pre_single, &empty, ReadOnly::NO_FILE, false);
    let single_rule = rename_declared_fn_rule(post_single, "bar", "foo");
    let post_s = digest_snippet(post_single, &single_rule, ReadOnly::NO_FILE, true);
    assert_eq!(
        pre_s.digests,
        post_s.digests,
        "single-level pattern member rename must map instantiated member:\n{}",
        describe_diff(&pre_s, &post_s)
    );

    // 2. Right twin (two-level nested template member rename):
    //    (a) member class template inside class template (`Outer<T>::Inner<U>::bar`),
    //    (b) member function template inside class template (`Outer<T>::bar<U>`),
    //        where `Outer<int>::bar<long>`'s `spec_key` reads `pattern_mapped_name`
    //        of `Outer<int>::bar<U>`, which itself got its mapped name via
    //        `follow_patterns` (requiring `followed_changed` to propagate).
    let pre_nested = "template <class T> struct Outer {\n\
          template <class U> struct Inner { int foo() { return 1; } };\n\
        };\n\
        int g(Outer<int>::Inner<long> x) { return x.foo(); }\n";
    let post_nested = "template <class T> struct Outer {\n\
          template <class U> struct Inner { int bar() { return 1; } };\n\
        };\n\
        int g(Outer<int>::Inner<long> x) { return x.bar(); }\n";
    let pre_n = digest_snippet(pre_nested, &empty, ReadOnly::NO_FILE, false);
    let nested_rule = rename_declared_fn_rule(post_nested, "bar", "foo");
    let post_n = digest_snippet(post_nested, &nested_rule, ReadOnly::NO_FILE, true);
    assert_eq!(
        pre_n.digests,
        post_n.digests,
        "two-level nested pattern member rename must map doubly-instantiated member:\n{}",
        describe_diff(&pre_n, &post_n)
    );

    let pre_mft = "template <class T> struct Outer {\n\
          template <class U> int foo(U) { return 1; }\n\
        };\n\
        int g(Outer<int> o) { return o.foo(1L); }\n";
    let post_mft = "template <class T> struct Outer {\n\
          template <class U> int bar(U) { return 1; }\n\
        };\n\
        int g(Outer<int> o) { return o.bar(1L); }\n";
    let pre_m = digest_snippet(pre_mft, &empty, ReadOnly::NO_FILE, false);
    let mft_rule = rename_declared_fn_rule(post_mft, "bar", "foo");
    let post_m = digest_snippet(post_mft, &mft_rule, ReadOnly::NO_FILE, true);
    assert_eq!(
        pre_m.digests,
        post_m.digests,
        "member function template rename must propagate through instantiated member template to specialization:\n{}",
        describe_diff(&pre_m, &post_m)
    );

    // 3. Wrong twin (meaning change under matching rule): `g` calls `baz()`
    //    instead of the renamed `bar()`; digests must differ.
    let pre_wrong_call = "template <class T> struct Box { int foo() { return 1; } int baz() { return 2; } };\n\
        int g(Box<int> b) { return b.foo(); }\n";
    let post_wrong_call = "template <class T> struct Box { int bar() { return 1; } int baz() { return 2; } };\n\
        int g(Box<int> b) { return b.baz(); }\n";
    let pre_wc = digest_snippet(pre_wrong_call, &empty, ReadOnly::NO_FILE, false);
    let post_wc = digest_snippet(post_wrong_call, &single_rule, ReadOnly::NO_FILE, true);
    assert_ne!(
        pre_wc.digests, post_wc.digests,
        "wrong twin calling a different member under matching rule must differ"
    );

    // 4. Wrong twin (real collision under matching rule): renaming `bar -> foo`
    //    when `Box<T>` also defines an unrelated `foo` must record a collision
    //    and differ from pre.
    let pre_coll = "template <class T> struct Box { int foo() { return 1; } int other() { return 2; } };\n\
        int g(Box<int> b) { return b.foo() + b.other(); }\n";
    let post_coll = "template <class T> struct Box { int bar() { return 1; } int foo() { return 2; } };\n\
        int g(Box<int> b) { return b.bar() + b.foo(); }\n";
    let pre_coll_out = digest_snippet(pre_coll, &empty, ReadOnly::NO_FILE, false);
    let post_coll_out = digest_snippet(post_coll, &single_rule, ReadOnly::NO_FILE, true);
    let collisions = post_coll_out
        .counters
        .iter()
        .find(|c| c.name == "digest.collisions")
        .map_or(0, |c| c.value);
    assert!(
        collisions > 0,
        "real collision under matching pattern rule must be recorded (counters={:?})",
        post_coll_out.counters
    );
    assert_ne!(pre_coll_out.digests, post_coll_out.digests, "real collision must not match pre");
}
