//! Exercise the route selection independently of whether a particular
//! fixture needs a repair after the first judgment.
use super::*;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

fn lookup(prefix: &str, body: &str, suffix: &str, role: RefRole) -> Result<DeclKind, &'static str> {
    let text = format!(
        "namespace legacy {{ struct AttributeSet {{ static int get(); }}; }}\n{prefix}\n#include \"gen.inc\"\n{suffix}"
    );
    let files = &[("main.cpp", text.as_str()), ("gen.inc", body)];
    let s = Snippet { files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&s, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let migration = MigrateRule::parse("legacy", "acme").unwrap();
        let mut ns = NsCache::new(&migration);
        let (id, _) = p.ast.written_refs.iter().filter(|(_, r)| r.role == role).last().unwrap();
        old_lookup(p.ast, &mut ns, &components(p.ast, id).unwrap())
            .map(|d| p.ast.decls.get(d).kind())
    })
    .unwrap()
}

#[test]
fn wp514_adl_only_is_not_an_ordinary_lookup() {
    assert_eq!(
        lookup(
            "namespace legacy { struct A {}; int f(A); }",
            "int v = f(legacy::A{});",
            "",
            RefRole::Expr
        ),
        Err("not_old_namespace_route")
    );
}

#[test]
fn wp514_unknown_type_qualifier_is_never_inferred_from_its_entity() {
    for prefix in ["namespace legacy {", "namespace helper { using legacy::AttributeSet;"] {
        assert_eq!(
            lookup(prefix, "int x=AttributeSet::get();", "}", RefRole::Nns),
            Err("route_unknown")
        );
    }
    assert_eq!(
        lookup("using namespace legacy;", "int x=AttributeSet::get();", "", RefRole::Expr),
        Ok(DeclKind::CXXRecord)
    );
}

#[test]
fn wp514_shadow_other_namespace_member_and_local_are_not_the_old_route() {
    for (prefix, suffix) in [
        ("namespace helper { using legacy::AttributeSet;", "}"),
        ("namespace legacy { namespace helper { using legacy::AttributeSet;", "}}"),
        ("namespace unrelated { struct AttributeSet {}; } using namespace unrelated;", ""),
    ] {
        assert_eq!(
            lookup(prefix, "AttributeSet v;", suffix, RefRole::Type),
            Err("not_old_namespace_route"),
            "{prefix}"
        );
    }
    for (prefix, suffix) in [
        ("struct S { using AttributeSet=legacy::AttributeSet;", "};"),
        ("int f(){ struct AttributeSet {};", "return 0; }"),
    ] {
        assert_eq!(lookup(prefix, "AttributeSet v;", suffix, RefRole::Type), Err("route_unknown"));
    }
}
