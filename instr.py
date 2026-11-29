p='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c/crates/slip_digest/src/reach.rs'
s=open(p).read()
a="""    let parent_summary = summarize_parents(ast, e, sema_ctx.expr_parents, sema_ctx.reach);
    RawUnreached {"""
b="""    let parent_summary = summarize_parents(ast, e, sema_ctx.expr_parents, sema_ctx.reach);
    if std::env::var_os("ZZ_OWNDUMP").is_some() {
        let lc = |l: Loc| w.sm.line_col(w.sm.expansion_loc(l)).map_or((0, 0), |p| (p.line, p.col));
        let own = |x: ExprId| -> Vec<String> { sema_ctx.expr_owners.owners(x).map(|d| format!("d{}{}{:?}", d.index(), if crate::templ::made_by_instantiation(w, d) {"*inst*"} else {""}, ast.decls.get(d).kind())).collect() };
        let mut sl = String::new();
        for &(r, rk) in same_loc_nodes { sl.push_str(&format!(" [r{} {rk:?} owners={:?}]", r.index(), own(r))); }
        eprintln!("ZZSR e{} {kind:?} {:?} class={} construct={} owner={:?} e_owners={:?} sema={sema_resolved_lookup} pcopy={pattern_copy_same_loc} same_loc:{sl}", e.index(), lc(loc), class.as_str(), construct.as_str(), owner.map(|(d, i)| (d.index(), i)), own(e));
    }
    RawUnreached {"""
assert s.count(a)==1
s=s.replace(a,b)
a2="""    let expr_owners = ExprOwnerMap::build(ast);
    let (reached_at_loc, reached_folds) = index_reached(w, reach);"""
b2="""    let expr_owners = ExprOwnerMap::build(ast);
    if std::env::var_os("ZZ_OWNDUMP").is_some() {
        for raw in 1..=ast.exprs.len() as u32 {
            let x = ExprId::new(raw);
            if expr_owners.is_unowned(x) {
                let l = ast.exprs.get(x).loc();
                let p = w.sm.line_col(w.sm.expansion_loc(l)).map_or((0, 0), |p| (p.line, p.col));
                eprintln!("ZZUNOWNED x{} {:?} {:?} reached={} deps={:?}", raw, ast.exprs.get(x).kind(), p, reach.contains(x), ast.exprs.get(x).deps());
            }
        }
    }
    let (reached_at_loc, reached_folds) = index_reached(w, reach);"""
assert s.count(a2)==1
s=s.replace(a2,b2)
open(p,'w').write(s)
print("ok")
