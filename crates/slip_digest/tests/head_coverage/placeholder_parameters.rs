//! WP-784: a non-type template parameter whose type is a class template with
//! no arguments (`template <F X> struct W`).
//!
//! Until an argument is there, the type of `X` is `F` with nothing deduced,
//! and so is the type of `X` in `W`'s own injected class name. The digest
//! writes it with the key of the template `F`, never with its text. In a wrong
//! twin another `F` is meant after the move while the text stays the same.

use slip_digest::records::records;
use slip_digest::{Output, digest};
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::FindingKind::{Added, Changed, Removed};
use slip_model::verdict::VerdictKind;

use crate::head231r::{Facts, Pair, compare, run};

const STANDARDS: [&str; 3] = ["c++20", "c++23", "c++26"];

/// A class template `F` whose `id` is 7 or 50.
fn class(id: u8) -> String {
    format!(
        "template <class T> struct F {{ T v; constexpr F(T t) : v(t) {{}} \
         static constexpr int id = {id}; }};\n"
    )
}

/// Digests `text` with the read-only `header` under `rules`, and gives the key
/// each of its entities has then.
fn side(header: &str, text: &str, std: &str, rules: &RuleTable) -> (Output, Vec<Key>) {
    let main = format!("#include \"shape.h\"\n{text}");
    let files = [("shape.h", header), ("main.cpp", main.as_str())];
    let mut out = None;
    run(&files, std, &[], &["shape.h"], rules, &mut |input, options, _| {
        let records = records(input, rules, options.read_only, &[], &[], &[]).expect("records");
        let keys = records.into_iter().filter_map(|r| r.key).collect();
        out = Some((digest(input, options), keys));
    });
    out.expect("digest produced")
}

/// Compares `owned` with itself after `legacy` became `acme` in it. `header`
/// is read-only. The rules take every entity that is new in `acme` back to
/// `legacy` under the key it has. A template's key holds its head, so a rule
/// can give another template a new key: the rules are read until none is new.
fn pair_of(header: &str, owned: &str, std: &str) -> Pair {
    let ns = |name: &[u8]| {
        let name = Name::Identifier(name.to_vec());
        Parent::Unit(Key { kind: KeyKind::Namespace, parent: Parent::Root, name, disc: None }.id())
    };
    let (acme, legacy) = (ns(b"acme"), ns(b"legacy"));
    let (pre, before) = side(header, owned, std, &RuleTable::empty());
    let mut rules: Vec<Rule> = Vec::new();
    loop {
        let table = RuleTable::new(rules.clone()).expect("a valid rule table");
        let (post, keys) = side(header, &owned.replace("legacy", "acme"), std, &table);
        let new: Vec<Rule> = keys
            .into_iter()
            .filter(|key| key.parent == acme && !before.contains(key))
            .map(|key| Rule {
                parent: key.parent,
                kind: key.kind,
                name: key.name.clone(),
                disc: key.disc,
                to_parent: legacy,
                to_name: key.name,
            })
            .filter(|rule| !rules.contains(rule))
            .collect();
        if new.is_empty() {
            return compare(&pre, &post, Facts::default());
        }
        rules.extend(new);
    }
}

/// What makes the unqualified name `F` mean another template in `acme`.
fn wrong_twins() -> Vec<(&'static str, String)> {
    let (seven, fifty) = (class(7), class(50));
    vec![
        (
            "using-declaration",
            format!(
                "namespace lib {{ {seven} }}\nnamespace lib2 {{ {fifty} }}\n\
                 namespace legacy {{ using lib::F; }}\nnamespace acme {{ using lib2::F; }}\n"
            ),
        ),
        (
            "another F visible",
            format!("{seven}namespace legacy {{ }}\nnamespace acme {{ {fifty} }}\n"),
        ),
        (
            "alias template",
            format!(
                "namespace lib {{ {seven} }}\nnamespace lib2 {{ {fifty} }}\n\
                 namespace legacy {{ template <class T> using F = lib::F<T>; }}\n\
                 namespace acme {{ template <class T> using F = lib2::F<T>; }}\n"
            ),
        ),
        (
            "inline namespace",
            format!(
                "{seven}namespace legacy {{ }}\n\
                 namespace acme {{ inline namespace v2 {{ {fifty} }} }}\n"
            ),
        ),
    ]
}

/// The template most of these texts are about.
const W: &str = "template <F X> struct W { W *p; static constexpr int n = decltype(X)::id; };";

/// Every place a parameter of placeholder type can stand in: the body of
/// `legacy`, and a value of it.
const PLACES: &[(&str, &str, &str)] = &[
    ("class template", W, "legacy::W<1>::n"),
    ("two instantiations", W, "legacy::W<1>::n + legacy::W<1.0>::n"),
    ("variable template", "template <F X> constexpr int var = decltype(X)::id;", "legacy::var<1>"),
    (
        "alias template",
        "template <F X> struct W { W *p; static constexpr int n = decltype(X)::id; }; \
         template <F X> using A = W<X>;",
        "legacy::A<1>::n",
    ),
    ("function template", "template <F X> int f() { return decltype(X)::id; }", "legacy::f<1>()"),
    (
        "nested template",
        "struct O { template <F X> struct I { I *p; static constexpr int n = decltype(X)::id; }; };",
        "legacy::O::I<1>::n",
    ),
    (
        "nested template of a template",
        "template <class T> struct O { template <F X> struct I { I *p; \
         static constexpr int n = decltype(X)::id; }; };",
        "legacy::O<char>::I<1>::n",
    ),
    (
        "partial specialisation",
        "template <F X, class T> struct W { W *p; static constexpr int n = 1; }; \
         template <F X> struct W<X, int> { W *p; static constexpr int n = decltype(X)::id; };",
        "legacy::W<1, int>::n",
    ),
    (
        "partial specialisation of a parameter of type `auto`",
        "template <auto V> struct P { static constexpr int n = 1; }; \
         template <F X> struct Q { }; template <class T> struct R { static constexpr int n = 1; }; \
         template <F X> struct R<Q<X>> { R *p; static constexpr int n = decltype(X)::id; };",
        "legacy::R<legacy::Q<1>>::n",
    ),
    (
        "pack",
        "template <F... X> struct W { W *p; \
         static constexpr int n = (0 + ... + decltype(X)::id); };",
        "legacy::W<1, 2.0>::n",
    ),
    (
        "default argument",
        "template <F X = 1> struct W { W *p; static constexpr int n = decltype(X)::id; };",
        "legacy::W<>::n",
    ),
    (
        "parameter of a template template parameter",
        "template <F X> struct C { static constexpr int n = decltype(X)::id; }; \
         template <template <F> class T> struct Q { Q *p; static constexpr int n = T<1>::n; };",
        "legacy::Q<legacy::C>::n",
    ),
    (
        "`auto`",
        "template <auto X> struct W { W *p; static constexpr int n = decltype(X)::id; }; \
         using U = W<F(1)>;",
        "legacy::U::n",
    ),
    (
        "`decltype(auto)`",
        "template <decltype(auto) X> struct W { W *p; static constexpr int n = decltype(X)::id; }; \
         using U = W<F(1)>;",
        "legacy::U::n",
    ),
    (
        "conversion operator",
        "template <F X> struct W { constexpr operator int() const { return decltype(X)::id; } };",
        "int(legacy::W<1>{})",
    ),
];

fn owned(body: &str, value: &str) -> String {
    format!("namespace legacy {{ {body} }}\nint main() {{ return {value}; }}\n")
}

/// The text `F X` is the same in both images, and `W` is another template all
/// the same: its head has the key of `F`. With no use of `W`, nothing else
/// tells the images apart.
#[test]
fn wp784_a_placeholder_parameter_is_compared_by_its_template() {
    for (name, header) in wrong_twins() {
        for std in STANDARDS {
            let unused = format!("namespace legacy {{ {W} }}\n");
            for (used, owned) in [(false, unused), (true, owned(W, "legacy::W<1>::n"))] {
                let what = format!("{name}, used: {used} ({std})");
                let p = pair_of(&header, &owned, std);
                let has =
                    |kind, unit: &str| p.findings.iter().any(|(k, n)| *k == kind && n == unit);
                assert_eq!(p.verdict, VerdictKind::Mismatch, "{what}: {p:#?}");
                assert!(has(Removed, "legacy::W") && has(Added, "acme::W"), "{what}: {p:#?}");
                assert_eq!(has(Changed, "main()"), used, "{what}: {p:#?}");
            }
        }
    }
}

/// `acme` has an `F` of its own in the wrong twin, and a `G` in the right one.
#[test]
fn wp784_every_place_of_a_placeholder_parameter_is_compared() {
    for (place, body, value) in PLACES {
        for std in STANDARDS {
            let what = format!("{place} ({std})");
            let owned = owned(body, value);
            let header = |in_acme: &str| {
                format!("{}namespace legacy {{ }}\nnamespace acme {{ {in_acme} }}\n", class(7))
            };
            let p = pair_of(&header(&class(50)), &owned, std);
            assert_eq!(p.verdict, VerdictKind::Mismatch, "{what}: {p:#?}");
            assert!(
                p.findings.iter().any(|(k, n)| *k == Changed && n == "main()"),
                "{what}: {p:#?}"
            );
            verifies(&pair_of(&header("template <class T> struct G;"), &owned, std), &what);
        }
    }
}

/// `F` goes along with the templates that name it.
#[test]
fn wp784_a_placeholders_template_that_moves_too_verifies() {
    for (place, body, value) in PLACES {
        for std in STANDARDS {
            let owned = owned(&format!("{} {body}", class(7)), value);
            let header = "namespace legacy { }\nnamespace acme { }\n";
            verifies(&pair_of(header, &owned, std), &format!("{place} ({std})"));
        }
    }
}

fn verifies(p: &Pair, what: &str) {
    assert_eq!(p.verdict, VerdictKind::Verified, "{what}: {p:#?}");
    assert!(p.pre_causes.is_empty() && p.post_causes.is_empty(), "{what}: {p:#?}");
}

/// One template, one text, and another specialisation at the use: in `acme`
/// the guide's `probe` is another function, so `W<legacy::S{}>` takes an
/// `F<char>` after the move and not an `F<long>`. The instantiation is named
/// with the deduced type.
#[test]
fn wp784_a_use_is_compared_with_the_deduced_specialisation() {
    let header = |in_acme: &str| {
        format!(
            "template <class T> long probe(T);\n\
             template <class T> struct F {{ int v; template <class U> constexpr F(U u) : v(u.n) {{}} \
             static constexpr int id = sizeof(T) == sizeof(long) ? 7 : 50; }};\n\
             template <class U> F(U) -> F<decltype(probe(U{{}}))>;\n\
             {W}\nnamespace legacy {{ }}\n\
             namespace acme {{ template <class T> requires (sizeof(T) > 0) char {in_acme}(T); }}\n"
        )
    };
    let owned = "namespace legacy { struct S { int n = 3; }; }\n\
                 int main() { return W<legacy::S{}>::n; }\n";
    for std in STANDARDS {
        let p = pair_of(&header("probe"), owned, std);
        assert_eq!(p.verdict, VerdictKind::Mismatch, "{std}: {p:#?}");
        assert!(p.findings.iter().any(|(k, n)| *k == Changed && n == "main()"), "{std}: {p:#?}");
        let p = pair_of(&header("other"), owned, std);
        assert_eq!(p.verdict, VerdictKind::Verified, "{std}: {p:#?}");
    }
}
