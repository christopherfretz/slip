use slip_kiln::kiln::ast::decl::{DeclKind, FriendKind};
use slip_kiln::kiln::ast::{Ast, DeclId};
fn nm(ast: &Ast, d: DeclId) -> String {
    let n = ast.decls.get(d);
    format!("{:?}:{}#{:?}", n.kind(), n.name().as_ident().map_or("-", |s| s.as_str(ast.symbols())), d)
}
fn dump(tag: &str, dep: &str, m: &str, std: &str) {
    let files = [("d.h", dep), ("main.cpp", m)];
    let s = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
    slip_kiln::snippet::parse_with_tables(&s, &slip_kiln::snippet::Extra::default(), |p| {
        let ast = p.ast;
        println!("## {tag} errors {}", p.errors);
        for &(a, after, v) in ast.templates.ref_var_insts() {
            let next = if after { ast.decls.get(a).next() } else { None };
            println!("  ref {} anchor {} after {after} next {:?}", nm(ast, v), nm(ast, a), next.map(|n| nm(ast, n)));
        }
        for &d in ast.templates.end_of_tu_defs() {
            println!("  end {}", nm(ast, d));
        }
        let rec: Vec<DeclId> = ast.templates.ref_var_insts().iter().map(|x| x.2).chain(ast.templates.end_of_tu_defs().iter().copied()).map(|d| ast.first(d)).collect();
        for d in ast.decls.ids() {
            let k = ast.decls.get(d).kind();
            if matches!(k, DeclKind::Var | DeclKind::VarTemplateSpecialization) && ast.first(d) == d
                && !ast.decls.get(d).has(slip_kiln::kiln::ast::decl::DeclFlags::DEPENDENT_CTX)
                && (ast.spec_info(d).is_some() || ast.member_spec_info(d).is_some())
            {
                let init = ast.redecls_of(d).any(|x| ast.decls.var(x).is_some_and(|v| v.init.is_some()));
                println!("  var {} hasinit {init} recorded {}", nm(ast, d), rec.contains(&d));
            }
            if ast.decls.get(d).misc().friend() != FriendKind::None && ast.decls.function(d).is_some() {
                let f = ast.decls.function(d).unwrap();
                println!("  friendfn {} first {} body {} lexical {:?} dep {}", nm(ast, d), nm(ast, ast.first(d)), f.body.is_some(), ast.decls.lexical_ctx(d).map(|c| nm(ast, c)), ast.decls.get(d).has(slip_kiln::kiln::ast::decl::DeclFlags::DEPENDENT_CTX));
            }
        }
    }).unwrap();
}
#[test]
fn zz() {
    let list = std::fs::read_to_string("$BUILD/619-scratch/zz-list.txt").unwrap();
    for d in list.lines() {
        let r = |f: &str| std::fs::read_to_string(format!("{d}/{f}")).unwrap();
        for side in ["pre", "post"] {
            dump(&format!("{} {side}", d.rsplit('/').next().unwrap()), &r("dep/d.h"), &r(&format!("{side}/m.cpp")), "c++20");
        }
    }
}
