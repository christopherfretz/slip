//! Throwaway probe.
use slip_kiln::kiln::ast::dump::{DumpOptions, dump_to_string};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::{ExprId, side_effects};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

#[test]
fn probe() {
    let dir = std::env::var("PROBE_DIR").unwrap();
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    names.retain(|p| p.extension().is_some_and(|e| e == "cpp"));
    names.sort();
    let hdr = std::fs::read_to_string(format!("{dir}/shared.h")).unwrap_or_default();
    for p in names {
        let src = std::fs::read_to_string(&p).unwrap();
        let mut out = String::new();
        let files = [("main.cpp", src.as_str()), ("shared.h", hdr.as_str())];
        let s = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++26" };
        parse_with_tables(&s, &Extra::default(), |p| {
            let ast = p.ast;
            out += &format!("errors {}\n{}\n", p.errors, p.diagnostics);
            out += "== refs\n";
            for (id, e) in ast.written_refs.iter() {
                let show = |l| {
                    let s = p.sm.spelling_loc(l);
                    p.sm.line_col(s).map(|x| format!("{}:{}:{}", p.path(x.file).unwrap_or("?"), x.line, x.col)).unwrap_or_default()
                };
                let dn = |d: Option<slip_kiln::kiln::ast::DeclId>| d.map(|d| format!("{:?} {}", ast.decls.get(d).kind(), slip_digest::display_name(ast, d)));
                out += &format!("{:?} {:?} at {}{} flags={:#x} entity={:?} declared={:?} q={:?}\n",
                    id, e.role, show(e.range.lo), if e.range.lo.is_macro() {" (macro)"} else {""}, e.flags, dn(e.entity), dn(ast.written_refs.declared(id)), e.qualifier);
            }
            out += "== overrides\n";
            for d in ast.decls.ids() {
                let o: Vec<_> = ast.overridden_methods(d).map(|m| format!("{m:?} {} loc{}", slip_digest::display_name(ast, m), ast.first(m)==m)).collect();
                if !o.is_empty() { out += &format!("{d:?} first={:?} {} implicit={} -> {o:?}\n", ast.first(d), slip_digest::display_name(ast, d), ast.decls.get(d).flags().contains(slip_kiln::kiln::ast::decl::DeclFlags::IMPLICIT)); }
            }
            out += "== side effects\n";
            for (i, r) in ast.reachable_exprs().into_iter().enumerate() {
                let Some(e) = (r && i > 0).then(|| ExprId::new(i as u32)) else { continue };
                let k = ast.exprs.get(e).kind();
                if matches!(k, ExprKind::IntegerLiteral) { continue }
                let q = ast.exprs.get(e).ty();
                let c = ast.types.canonical(q);
                out += &format!("e{i} {k:?} flags={:?} se={} ty={q:?} canon={c:?} dep={}\n", matches!(k, ExprKind::DeclRefExpr | ExprKind::MemberExpr).then(|| ast.exprs.non_odr_use(e)), side_effects::has_side_effects(ast, e), ast.types.is_dependent(q));
            }
            out += "== decl types\n";
            for d in ast.decls.ids() {
                if let Some(q) = ast.decls.get(d).ty() && !ast.decls.get(d).flags().contains(slip_kiln::kiln::ast::decl::DeclFlags::IMPLICIT) {
                    out += &format!("{d:?} {:?} {} ty={q:?} canon={:?} dep={}\n", ast.decls.get(d).kind(), slip_digest::display_name(ast, d), ast.types.canonical(q), ast.types.is_dependent(q));
                }
            }
            out += "== ast\n";
            out += &dump_to_string(ast, &DumpOptions { ids: true, canonical_types: true, sources: Some(p.sm), main_file: Some(p.main_file), all_files: src.contains("shared.h"), ..DumpOptions::default() });
        }).unwrap();
        std::fs::write(p.with_extension("out"), out).unwrap();
    }
}
