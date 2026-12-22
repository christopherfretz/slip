//! Review probe: a refuted use through a using-declaration holds its class, so
//! that an unrelated unit still moves.
use super::wp438_judge::run_with_options;
use super::wp495_census::check;
use super::*;

#[test]
fn zz_wp557_refuted_qualifier_use_through_a_using_declaration_holds_its_class() {
    for (tag, tail) in [
        ("file", "using legacy::A;\nint y = A::v;\n"),
        ("inner", "namespace user { using legacy::A; int y = A::v; }\n"),
    ] {
        let source = format!(
            "namespace legacy {{ struct A {{ static const int v = 3; }}; }}\n\
             namespace legacy {{ struct A; int g() {{ return 0; }} }}\n\
             namespace legacy {{ int z; }}\n#define namespace namespace\n{tail}"
        );
        let root = test_root(&format!("zz-wp557-use-{tag}"));
        let summary =
            run_with_options(&root, "10", &source, "stay legacy::g\n", &[], &["--site-ladders"]);
        // A stays with its forward declaration, z moves.
        check(&summary, 1, 2, 33.3, &[("S3:policy", 1), ("S6:pin", 1)]);
    }
}
