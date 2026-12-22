//! A name found through a using-declaration stands for the entity it names, in
//! what a refuted site holds and in what a residue site expects.
use super::wp438_judge::run_with_options;
use super::wp495_census::check;
use super::*;
use slip_model::keys::{Key, KeyKind, Name};
use slip_model::migrate::namespace_parent;

#[test]
fn wp557_refuted_qualifier_use_through_a_using_declaration_holds_its_class() {
    let class = "struct A { static const int v = 3; };";
    let template = "template <class T> struct A { static const int v = 3; };";
    for (tag, head, redeclared, tail) in [
        ("file", class, "struct A;", "using legacy::A;\nint y = A::v;\n"),
        ("inner", class, "struct A;", "namespace user { using legacy::A; int y = A::v; }\n"),
        (
            "template",
            template,
            "template <class T> struct A;",
            "using legacy::A;\nint y = A<int>::v;\n",
        ),
    ] {
        let source = format!(
            "namespace legacy {{ {head} }}\n\
             namespace legacy {{ {redeclared} int g() {{ return 0; }} }}\n\
             namespace legacy {{ int z; }}\n#define namespace namespace\n{tail}"
        );
        let root = test_root(&format!("wp557-use-{tag}"));
        let summary =
            run_with_options(&root, "10", &source, "stay legacy::g\n", &[], &["--site-ladders"]);
        // `A` stays with its redeclaration beside `g`, and `z` moves.
        check(&summary, 1, 2, 33.3, &[("S3:policy", 1), ("S6:pin", 1)]);
        assert!(
            fs::read_to_string(root.join("final.patch"))
                .unwrap()
                .contains("+namespace acme { int z; }"),
            "{tag}"
        );
    }
}

/// The `S` of `S::f` in a macro body is a site no edit can be written at.
#[test]
fn wp557_residue_site_expects_the_class_behind_a_using_declaration() {
    let class = Key {
        kind: KeyKind::Class,
        name: Name::Identifier(b"S".to_vec()),
        disc: None,
        parent: namespace_parent(&[b"o".to_vec()]),
    }
    .id()
    .to_string();
    for (tag, define, tail) in [
        ("declarator", "#define DS S::f", "int DS() { return 0; }"),
        ("use", "#define DS S::v", "int y = DS;"),
    ] {
        let source = format!(
            "namespace o {{ struct S {{ int f(); static const int v = 1; }}; }}\n\
             inline namespace legacy {{ using o::S; inline int s() {{ return 0; }} }}\n{define}\n\
             namespace legacy {{ inline int m() {{ return 1; }} }}\n{tail}\n"
        );
        let summary = run_with_options(
            &test_root(&format!("wp557-residue-{tag}")),
            "",
            &source,
            "stay legacy::s()\n",
            &[],
            &["--residue-budget", "5"],
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("residue"), "{tag}: {summary:?}");
        let sites = get_field(&summary, "residue").and_then(Value::as_array).unwrap();
        let [site] = sites else { panic!("{tag}: expected one residue site: {sites:?}") };
        assert_eq!(
            get_field(site, "expected_entities"),
            Some(&Value::Array(vec![Value::Str(class.clone())])),
            "{tag}: {site:?}"
        );
    }
}
