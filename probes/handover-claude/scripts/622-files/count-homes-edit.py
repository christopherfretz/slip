"""Throwaway: prints one line for each C-linkage entity in more than one namespace, and for each use of one. argv[1]: worktree."""
import sys
D=sys.argv[1]+'/crates/slip_digest/src/'
p=D+'decl_func.rs'; s=open(p).read()
a="        if homes.iter().any(|&h| h != 0) {\n"; assert s.count(a)==1
s=s.replace(a,a+'''            if w.dropped == 0 && !crate::local::numbering_mode(w) {
                let f = w.ast.decls.function(w.ast.first(e)).is_some();
                let any = |t: &dyn Fn(&slip_kiln::kiln::ast::decl::FunctionData) -> bool| w.redecls(e).iter().any(|&d| w.ast.decls.function(d).is_some_and(t));
                let ns: Vec<String> = w.redecls(e).iter().map(|&d| ns_name(w, d)).collect();
                crate::decl_func::count_out(&format!("HOMES\\t{}\\tinline={}\\tdef={:?}\\t{}\\t{}", if f { "function" } else { "variable" }, any(&|x| x.spec.is_inline() || !matches!(x.spec.constexpr_kind(), slip_kiln::kiln::ast::decl::ConstexprKind::None)), crate::units::defining_decl(w, e).map(|d| ns_name(w, d)), crate::names::display_name(w.ast, e), ns.join(",")));
            }
'''); s=s.replace("\nfn homes(","\npub(crate) fn homes(")
b="        let homes = homes(w, e);\n        if homes.iter().any(|&h| h != 0) {\n"; assert s.count(b)==1
s=s.replace(b,'''        if w.dropped == 0 && !crate::local::numbering_mode(w) {
            for d in w.redecls(e) {
                if w.is_local_extern(d) && w.ast.enclosing_namespace_by_ctx(d) != w.ast.tu {
                    crate::decl_func::count_out(&format!("BLOCK\\t{}\\t{}\\t{}", if w.ast.decls.function(d).is_some() { "function" } else { "variable" }, crate::names::display_name(w.ast, e), ns_name(w, d)));
                }
            }
        }
'''+b)
s+='''
/// Throwaway: the namespace around `d`.
fn ns_name(w: &Walk<'_>, d: DeclId) -> String {
    let n = crate::names::display_name(w.ast, w.entity(w.ast.enclosing_namespace_by_ctx(d)));
    if n.is_empty() { "::".to_owned() } else { n }
}

/// Throwaway: a worker's stderr is dropped, so one appended line in a file.
pub(crate) fn count_out(line: &str) {
    use std::io::Write as _;
    let path = std::env::var_os("SLIP_COUNT_OUT").unwrap_or_else(|| "$BUILD/622-scratch/cnt.lines".into());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(format!("{line}\\n").as_bytes());
    }
}

/// Throwaway count.
pub(crate) fn count_use(w: &Walk<'_>, how: &str, raw: u32) {
    let Some(d) = DeclId::try_new(raw) else { return };
    if w.dropped != 0 || crate::local::numbering_mode(w) || !w.keyed_c_linkage(d) { return }
    let e = w.entity(d);
    if homes(w, e).iter().all(|&h| h == 0) { return }
    let ns = |d: DeclId| ns_name(w, d);
    let def = crate::units::defining_decl(w, e).map(&ns);
    crate::decl_func::count_out(&format!("USE\\t{how}\\t{}\\tfound={}\\tdef={def:?}", crate::names::display_name(w.ast, e), ns(d)));
}
'''
open(p,'w').write(s)
p=D+'expr.rs'; s=open(p).read()
s=s.replace("ExprKind::DeclRefExpr => core::decl_ref(w, s, e, n, out),","ExprKind::DeclRefExpr => { crate::decl_func::count_use(w, \"any\", n.a); core::decl_ref(w, s, e, n, out) }")
s=s.replace("ExprKind::CallExpr => core::call(w, s, e, n, out),",'''ExprKind::CallExpr => {
            let mut c = w.ast.exprs.callee(e);
            while matches!(w.ast.exprs.get(c).kind(), ExprKind::ImplicitCastExpr | ExprKind::ParenExpr) { c = w.ast.exprs.operand(c); }
            if w.ast.exprs.get(c).kind() == ExprKind::DeclRefExpr { crate::decl_func::count_use(w, "called", w.ast.exprs.get(c).a()); }
            core::call(w, s, e, n, out)
        }''')
open(p,'w').write(s)
