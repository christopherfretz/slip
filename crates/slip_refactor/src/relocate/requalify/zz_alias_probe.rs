//! Review probes for the old-spelling lookup reading.
use super::*;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

fn probe(prefix: &str, body: &str, suffix: &str, role: RefRole) -> String {
    let text = format!(
        "namespace legacy {{ struct AttributeSet {{ static int get(); }}; }}\n{prefix}\n#include \"gen.inc\"\n{suffix}"
    );
    let files = &[("main.cpp", text.as_str()), ("gen.inc", body)];
    let s = Snippet { files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&s, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let migration = MigrateRule::parse("legacy", "acme").unwrap();
        let mut ns = NsCache::new(&migration);
        let wr = &p.ast.written_refs;
        let (id, _) = wr.iter().filter(|(_, r)| r.role == role).last().unwrap();
        let chain = components(p.ast, id).unwrap();
        let flags: Vec<_> = chain.iter().map(|&c| wr.route_flags(c)).collect();
        let kinds: Vec<_> = chain
            .iter()
            .flat_map(|&c| wr.routes(c).iter().map(move |r| (c, r)))
            .map(|(c, r)| format!("{:?}/{:?}/sel={}", r.kind, p.ast.decls.get(r.found).kind(), wr.route_selected(c, r)))
            .collect();
        let got = old_lookup(p.ast, &mut ns, &chain).map(|d| p.ast.decls.get(d).kind());
        format!("{got:?} flags={flags:?} routes={kinds:?}")
    })
    .unwrap()
}

#[test]
fn zz_review_old_lookup_shapes() {
    let cases: &[(&str, &str, &str, &str, RefRole)] = &[
        ("plain_type_inside_old_ns", "namespace legacy {", "AttributeSet v;", "}", RefRole::Type),
        ("qualifier_inside_old_ns", "namespace legacy {", "int x=AttributeSet::get();", "}", RefRole::Nns),
        ("plain_type_file_directive", "using namespace legacy;", "AttributeSet v;", "", RefRole::Type),
        ("block_directive", "void f(){ using namespace legacy;", "AttributeSet v;", "}", RefRole::Type),
        ("local_var_in_old_ns_fn", "namespace legacy { inline int f(){ int AttributeSet=0;", "int y=AttributeSet;", "return y; } }", RefRole::Expr),
        ("param_in_old_ns_fn", "namespace legacy { inline int f(int AttributeSet){", "int y=AttributeSet;", "return y; } }", RefRole::Expr),
        ("tparam_in_old_ns", "namespace legacy { template<class AttributeSet> int f(){", "AttributeSet v{};", "return 0; } }", RefRole::Type),
        ("local_class_in_old_ns_fn", "namespace legacy { inline int f(){ struct AttributeSet {};", "AttributeSet v;", "return 0; } }", RefRole::Type),
        ("nested_ns_inside_old", "namespace legacy { namespace inner {", "AttributeSet v;", "} }", RefRole::Type),
        ("inline_ns_member", "namespace legacy { inline namespace v1 { struct Other {}; } } using namespace legacy;", "Other v;", "", RefRole::Type),
    ];
    let mut out = String::new();
    for (tag, pre, body, suf, role) in cases {
        let r = std::panic::catch_unwind(|| probe(pre, body, suf, *role));
        let line = match r { Ok(s) => s, Err(_) => "PANIC".into() };
        out.push_str(&format!("{tag}: {line}\n"));
    }
    eprintln!("ZZ-RESULTS\n{out}");
}
