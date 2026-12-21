//! Review probe (WP-504): ways a constructor's initializer list could be
//! incomplete in a unit the front end reports with no errors. Each pair
//! is two different programs (clang -fsyntax-only accepts both with the
//! same flags); the digest must tell them apart whenever both units are
//! walked.
use slip_digest::map::map_unit;
use slip_digest::{Detail, Options, Output, ReadOnly};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::parse_observer_with;
use slip_model::Phase;
use slip_model::keys::RuleTable;

fn one(f: &super::Fixture, flags: &[&str], src: &str) -> (u32, Vec<String>, Option<Output>) {
    f.write("r.cpp", src);
    let mut argv = vec!["c++", "-std=c++20"];
    argv.extend_from_slice(flags);
    argv.push("r.cpp");
    let observer = f.observer(&argv);
    let (_, ran) = parse_observer_with(&observer, Phase::Map, 0, super::written(), |unit| {
        let ast = unit.ast();
        let lists: Vec<String> = ast
            .decls
            .ids()
            .filter(|&id| {
                let n = ast.decls.get(id);
                n.kind() == DeclKind::CXXConstructor
                    && !n.has(DeclFlags::IMPLICIT)
                    && ast.decls.function(id).unwrap().body.is_some()
            })
            .map(|id| {
                let e: Vec<_> =
                    ast.ctor_inits(id).map(|i| format!("{:?}/{}", i.kind, i.written_index)).collect();
                format!(
                    "invalid={} pattern={} {:?}",
                    ast.decls.get(id).has(DeclFlags::INVALID),
                    ast.pattern_mem_inits(id).is_some(),
                    e
                )
            })
            .collect();
        let rules = RuleTable::empty();
        let options = Options {
            rules: &rules,
            read_only: ReadOnly::EVERY_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::None,
            names: false,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        let out = map_unit(unit, &options, &|p: &[u8]| p.to_vec()).map(|r| r.unwrap());
        (unit.errors(), lists, out)
    })
    .unwrap();
    ran.expect("parsed")
}

const PAIRS: &[(&str, &[&str], &str, &str)] = &[
    (
        "narrowing-flag",
        &["-Wno-c++11-narrowing"],
        "struct C { int x, y; C() : x{1.5}, y(2) {} };",
        "struct C { int x, y; C() : x{2.5}, y(2) {} };",
    ),
    (
        "narrowing-flag-drop",
        &["-Wno-c++11-narrowing"],
        "struct C { int x, y; C() : x{1.5}, y(2) {} };",
        "struct C { int x, y; C() : y(2) {} };",
    ),
    (
        "narrowing-wno-error",
        &["-Wno-error=c++11-narrowing"],
        "struct C { int x, y; C() : x{1.5}, y(2) {} };",
        "struct C { int x, y; C() : y(2) {} };",
    ),
    (
        "narrowing-pragma",
        &[],
        "#pragma clang diagnostic ignored \"-Wc++11-narrowing\"\nstruct C { int x, y; C() : x{1.5}, y(2) {} };",
        "#pragma clang diagnostic ignored \"-Wc++11-narrowing\"\nstruct C { int x, y; C() : y(2) {} };",
    ),
    (
        "narrowing-base",
        &["-Wno-c++11-narrowing"],
        "struct B { int b; }; struct C : B { int y; C() : B{1.5}, y(2) {} };",
        "struct B { int b; }; struct C : B { int y; C() : y(2) {} };",
    ),
    (
        "narrowing-implicit",
        &["-Wno-c++11-narrowing"],
        "struct D { D(); }; struct C { D d; int x, y; C() : x{1.5}, y(2) {} };",
        "struct D { D(); }; struct C { D d; int x, y; C() : y(2) {} };",
    ),
    (
        "narrowing-template",
        &["-Wno-c++11-narrowing"],
        "template<class T> struct C { T x; int y; C() : x{1.5}, y(2) {} }; C<int> c;",
        "template<class T> struct C { T x; int y; C() : y(2) {} }; C<int> c;",
    ),
    (
        "narrowing-dmi",
        &["-Wno-c++11-narrowing"],
        "struct C { int x{1.5}; int y; C() : y(2) {} };",
        "struct C { int x; int y; C() : y(2) {} };",
    ),
    (
        "sfinae-constexpr-def",
        &[],
        "template<int> struct I {};\ntemplate<class T> struct C { int x; T y; constexpr C() : x(1), y(2) {} };\ntemplate<class T> concept K = requires { typename I<T().x>; };\nbool b = K<C<int>>;",
        "template<int> struct I {};\ntemplate<class T> struct C { int x; T y; constexpr C() : x(3), y(2) {} };\ntemplate<class T> concept K = requires { typename I<T().x>; };\nbool b = K<C<int>>;",
    ),
];

#[test]
fn zz_wp504_error_free_incomplete_lists() {
    let mut bad = Vec::new();
    for (name, flags, pre, post) in PAIRS {
        let f = super::Fixture::new(&format!("zz504-{name}"));
        let (e0, l0, o0) = one(&f, flags, pre);
        let (e1, l1, o1) = one(&f, flags, post);
        let same = match (&o0, &o1) {
            (Some(a), Some(b)) => Some(a.digests == b.digests),
            _ => None,
        };
        eprintln!("{name}: pre errors={e0} lists={l0:?}");
        eprintln!("{name}: post errors={e1} lists={l1:?}");
        eprintln!("{name}: both walked, digests equal = {same:?}");
        if same == Some(true) {
            bad.push(*name);
        }
    }
    assert!(bad.is_empty(), "different programs with equal digests: {bad:?}");
}
