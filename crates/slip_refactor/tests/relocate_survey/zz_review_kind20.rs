//! Review probe (kind 20 under a nested rule): with no shadow anywhere, the
//! renamed namespace `outer::legacy` itself (declared in the non-global scope
//! `outer`) and a pre-existing destination `outer::acme` are listed as shadows,
//! so the entry `(legacy, Namespace)` of the WP-394 kind-20 test is met by the
//! rule's own namespace, not by the sibling `outer::other::legacy`.
use super::*;

#[test]
fn zz_review_kind20_nested_rule_lists_its_own_namespaces() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r"
namespace outer {
namespace legacy { inline int f() { return 1; } }
namespace acme { inline int e() { return 2; } }
inline int g() { return legacy::f() + acme::e(); }
}
",
    )];
    let nested = MigrateRule::parse("outer::legacy", "outer::acme").unwrap();
    let fx = SurveyFixture::build_with_rule(
        "zz-k20-self",
        files,
        &[("a.cpp", &[])],
        &[],
        false,
        &nested,
    );
    let shadows = fx.shadows(0, "a.cpp");
    println!("nested rule, no shadow written: {shadows:?}");
    for ident in [&b"legacy"[..], b"acme"] {
        let entry = ShadowEntry { ident: ident.to_vec(), scope_kind: ShadowScopeKind::Namespace };
        assert!(shadows.entries.contains(&entry), "{entry:?} not in {shadows:?}");
    }
}
