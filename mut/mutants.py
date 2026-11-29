import sys
R='crates/slip_digest/src/reach.rs'
M={
 # second review survivors, adapted
 'RB1': (R, """                    is_resolved_kind
                        && ctx.same_exact_owner(r_id, owner)
                        && expr_parent_chain""", """                    is_resolved_kind
                        && expr_parent_chain"""),
 'RB2': (R, "r_kind == ExprKind::UnresolvedLookupExpr && r_id.index() > e.index();", "r_kind == ExprKind::UnresolvedLookupExpr;"),
 'RB7': (R, """            if !own_expl_inst && crate::templ::made_by_instantiation(w, d) {
                continue;
            }""", ""),
 'RB8': (R, """            if has_extent_row && let Some((lb, rb)) = function_body_locs(ast, d) {
                let target_idx""", """            if false && has_extent_row && let Some((lb, rb)) = function_body_locs(ast, d) {
                let target_idx"""),
 'RB9': (R, "&& expr_parent_chain(r_id, ctx.expr_parents) == e_chain", "&& expr_parent_chain(r_id, ctx.expr_parents).len() == e_chain.len()"),
 # FR2's
 'F-M2': (R, "(is_resolved_kind || is_widened) && ctx.same_exact_owner(r_id, owner)", "(is_resolved_kind || is_widened)"),
 'F-M3': (R, """        if let Some(unit_idx) = r.unit_idx {
            let u = &mut written[unit_idx];
            u.cause""", """        if let Some(unit_idx) = r.unit_idx {
            let u = &mut written[unit_idx];
            if !u.templated_stream { continue; }
            u.cause"""),
 'F-S3a': (R, """                    && unit_state != UnitStatus::NoOwner
""", "\n"),
 'F-S3b': (R, "let own_expl_inst = is_own_explicit_instantiation(w, d);", "let own_expl_inst = false && is_own_explicit_instantiation(w, d);"),
 'F-macro': (R, "if let Some((base, lo_raw, hi_raw)) = common_macro_span(sm, lo, hi) {", "if let Some((base, lo_raw, hi_raw)) = common_macro_span(sm, lo, hi).filter(|_| false) {"),
 'F-skipbody': (R, """                if has_extent_row && let Some((lb, rb)) = function_body_locs(ast, d) {
                    record_locator_span(""", """                if false && has_extent_row && let Some((lb, rb)) = function_body_locs(ast, d) {
                    record_locator_span("""),
 # own
 'O1-unowned': (R, """                                && (ctx.expr_owners.is_unowned(r_id)
                                    || (unit_state""", """                                && (false
                                    || (unit_state"""),
 'O2-templ': (R, """                                    || (unit_state == UnitStatus::NonTemplated
                                        && ctx.same_exact_owner""", """                                    || (true
                                        && ctx.same_exact_owner"""),
 'O3-noskip': (R, """                if is_friend {
                    continue;
                }""", """                if true {
                    continue;
                }"""),
 'O4-friendskip': (R, """                if is_friend {
                    continue;
                }""", ""),
 'O5-withinowner': (R, "return owner_is_expl_inst || !crate::templ::made_by_instantiation(w, d);", "return true;"),
 'O6-macroinner': (R, """            cur = info.expansion.lo;
        }
        cur = sm.expansion_loc(cur);""", """            break;
        }
        cur = sm.expansion_loc(cur);"""),
 'O7-split': (R, """        && f1 == f2
    {""", """    {"""),
 'O8-defarg': (R, """            if let Some(def) = p.default_arg {
                self.walk_expr(ast, d, def);
            }
        }
        match n.kind()""", """        }
        match n.kind()"""),
 'P1-bothunowned': (R, """                                && (ctx.expr_owners.is_unowned(r_id)
                                    || (unit_state""", """                                && ((ctx.expr_owners.is_unowned(r_id) && ctx.expr_owners.is_unowned(e))
                                    || (unit_state"""),
 'P2-nontempl': (R, """                                && (ctx.expr_owners.is_unowned(r_id)
                                    || (unit_state == UnitStatus::NonTemplated
                                        && ctx.same_exact_owner(r_id, owner)))""", """                                && unit_state == UnitStatus::NonTemplated
                                && (ctx.expr_owners.is_unowned(r_id)
                                    || ctx.same_exact_owner(r_id, owner))"""),
}
k=sys.argv[1]
f,a,b=M[k]
s=open(f).read()
assert s.count(a)==1, (k, s.count(a))
open(f,'w').write(s.replace(a,b))
print(f)
