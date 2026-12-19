//! Review probe: twins around the inheriting-constructor shape of the fix
//! under a MATCHING class-template rule (`Base2 -> Base`): the right twin
//! (only the rename) and wrong twins that change meaning; a wrong twin
//! must not digest as the pre-image.

use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{KeyKind, Name, Rule, RuleTable};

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
fn rename_declared_rule(
    src: &str,
    want_kind: KeyKind,
    from_name: &str,
    to_name: &str,
) -> RuleTable {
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
                    && r.key.as_ref().is_some_and(|k| k.kind == want_kind && k.name == want_name)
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

const PRE: &str = "template <class D> struct Base { Base(int v) : v(v) {} Base(long) : v(7) {} int v; };\n\
    template <class T> struct Derived : Base<Derived<T>> {\n\
      using Derived::Base::Base;\n\
    };\n\
    Derived<int> d(1);\n\
    int get() { return d.v; }\n";

fn post(body: &str) -> String {
    format!(
        "template <class D> struct Base2 {{ Base2(int v) : v(v) {{}} Base2(long) : v(7) {{}} int v; }};\n\
         template <class T> struct Derived : Base2<Derived<T>> {{\n{body}\n}};\n\
         Derived<int> d(1);\n\
         int get() {{ return d.v; }}\n"
    )
}

#[test]
fn zz_inheriting_ctor_twins_under_matching_class_template_rule() {
    let empty = RuleTable::empty();
    let pre = digest_snippet(PRE, &empty, ReadOnly::NO_FILE, false);
    let right = post("  using Derived::Base2::Base2;");
    let rules = rename_declared_rule(&right, KeyKind::ClassTemplate, "Base2", "Base");
    let right_out = digest_snippet(&right, &rules, ReadOnly::NO_FILE, true);
    eprintln!(
        "RIGHT twin equal: {}\n{}",
        pre.digests == right_out.digests,
        describe_diff(&pre, &right_out)
    );
    let wrongs = [
        ("own_ctor_ignores_arg", post("  Derived(int) : Base2<Derived<T>>(0) {}")),
        ("own_ctor_long_overload", post("  Derived(int v) : Base2<Derived<T>>(long(v)) {}")),
        (
            "inherits_then_hides_int_ctor",
            post("  using Derived::Base2::Base2;\n  Derived(int) : Base2<Derived<T>>(0L) {}"),
        ),
    ];
    let mut accepted = Vec::new();
    for (label, src) in &wrongs {
        let got = digest_snippet(src, &rules, ReadOnly::NO_FILE, true);
        if got.digests == pre.digests {
            accepted.push(*label);
        }
    }
    assert!(accepted.is_empty(), "wrong twins digest as the pre-image: {accepted:?}");
}
