//! A name found through a using-declaration stands for the entity it names, in
//! what a refuted site holds and in what a residue site expects.
use super::wp438_judge::run_with_options;
use super::wp495_census::check;
use super::*;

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
