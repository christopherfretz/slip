//! zz review-237 probes (not for merge): what Kiln ad39b2f43 says about a
//! member of an explicitly instantiated class (WP-3954) through the two
//! records Slip could read: `governing_explicit_inst` (whose returned decl
//! Slip's `own_explicit_instantiation` predicates compare with `first(d)`)
//! and `explicit_inst_qualifiers` (one entry per written explicit
//! instantiation that targets the entity).
#![allow(dead_code)]
mod common;

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::templates::SpecKind;

fn ident(ast: &Ast, d: DeclId) -> Option<String> {
    match ast.names.view(ast.decls.get(d).name()) {
        DeclNameView::Identifier(s) => Some(ast.symbols().as_str(s).to_owned()),
        _ => None,
    }
}

/// For every instantiated member `f`: (own-looking per governing_explicit_inst,
/// kind, written explicit instantiations of it).
fn facts(src: &str) -> Vec<(bool, Option<SpecKind>, usize)> {
    let files = [("main.cpp", src)];
    let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, defines: &[], undefines: &[] };
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let ast = p.ast;
        let mut out: Vec<(bool, Option<SpecKind>, usize)> = ast
            .decls
            .ids()
            .filter(|&d| {
                ast.decls.get(d).kind() == DeclKind::CXXMethod
                    && ident(ast, d).as_deref() == Some("f")
                    && ast.member_spec_info(d).is_some()
            })
            .map(|d| {
                let g = ast.governing_explicit_inst(d);
                (
                    g.is_some_and(|(x, _)| x == ast.first(d)),
                    g.map(|(_, k)| k),
                    ast.explicit_inst_qualifiers(d).count(),
                )
            })
            .collect();
        out.sort_by_key(|x| format!("{x:?}"));
        out.dedup();
        (out, p.errors)
    })
    .unwrap();
    assert_eq!(errors, 0, "{src}");
    r
}

#[test]
fn zz_review237_class_explicit_inst_member_looks_own() {
    use SpecKind::{ExplicitInstantiationDeclaration as Decl, ExplicitInstantiationDefinition as Def};
    let base = "namespace n { template <class T> struct S { void f() {} };";
    let cases: [(&str, Vec<(bool, Option<SpecKind>, usize)>); 4] = [
        // Only the class is explicitly instantiated: no written member
        // instantiation, yet governing_explicit_inst says "its own".
        (" template struct S<short>; }", vec![(true, Some(Def), 0)]),
        (" extern template struct S<short>; }", vec![(true, Some(Decl), 0)]),
        // A written member explicit instantiation: one qualifier entry.
        (" template void S<short>::f(); }", vec![(true, Some(Def), 1)]),
        (" extern template struct S<short>; template void S<short>::f(); }", vec![(true, Some(Def), 1)]),
    ];
    let mut got = Vec::new();
    for (tail, want) in &cases {
        let src = format!("{base}{tail}");
        let f = facts(&src);
        eprintln!("{tail}: {f:?}");
        got.push((tail, f.clone(), want.clone()));
    }
    for (tail, f, want) in got {
        assert_eq!(&f, &want, "{tail}");
    }
}

/// review-237b: an explicit specialisation followed by a no-effect explicit
/// instantiation (clang 19: -Winstantiation-after-specialization, valid).
/// Pre-pin `own_explicit_instantiation` said false (governing None for an
/// explicit specialisation); FR1's qualifier read says true.
#[test]
fn zz_review237b_spec_then_noeffect_inst() {
    let cases: [&str; 3] = [
        "namespace n { template <class T> struct S { void f() {} }; template <> void S<int>::f() {} template void S<int>::f(); }",
        "namespace n { template <class T> struct S { void f() {} }; template <> void S<int>::f() {} template struct S<int>; }",
        "namespace n { template <class T> struct S { void f() {} }; template <> void S<int>::f() {} extern template void S<int>::f(); }",
    ];
    for src in cases {
        eprintln!("{src}: {:?}", facts(src));
    }
}
