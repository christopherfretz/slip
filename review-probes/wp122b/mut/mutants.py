import sys
R='crates/slip_digest/src/reach.rs'
O='crates/slip_digest/src/own_spelling.rs'
M={
 'FM1a': (R, """        } else {
            counts.unowned_unaccounted += 1;
            tu_wide = true;
        }""", """        } else {
            continue;
        }"""),
 'FM1b': (R, """        if !ast.decl_extents.is_on() {
            return Self { by_file: BTreeMap::new() };
        }""", """        if !ast.decl_extents.is_on() {
            let mut by_file: BTreeMap<FileId, Vec<FileSpan>> = BTreeMap::new();
            for (idx, u) in written.iter().enumerate() {
                let Some(e) = u.entity else { continue };
                if u.owner.is_some() { continue; }
                for &d in w.chain(e).iter() {
                    if let Some((f, lo)) = sm.offset_of(sm.expansion_loc(ast.decls.get(d).loc())) {
                        by_file.entry(f).or_default().push((lo, lo.saturating_add(4096), d, idx));
                    }
                }
            }
            return Self { by_file };
        }"""),
 'FM2': (R, """                if is_orphan {
                    is_resolved_kind || is_widened
                } else {
                    is_resolved_kind
                        && owner.is_some()
                        && ctx.locator.unit_at(ctx.w, ast.exprs.get(r_id).loc()) == owner
                        && expr_parent_chain(r_id, ctx.expr_parents) == e_chain
                }""", """                let _ = (is_orphan, owner);
                is_resolved_kind || is_widened"""),
 'FM3': (R, "r_kind == kind && e.index() > r_id.index());", "r_kind == kind);"),
 'FM4b': (R, "        None => UnitStatus::NoOwner,\n        Some(_) if unit_indeterminate", "        None => UnitStatus::NonTemplated,\n        Some(_) if unit_indeterminate"),
 'RB1': (R, """                        && owner.is_some()
                        && ctx.locator.unit_at(ctx.w, ast.exprs.get(r_id).loc()) == owner
""", """                        && { let _ = owner; true }
"""),
 'RB2': (R, "r_kind == ExprKind::UnresolvedLookupExpr && r_id.index() > e.index();\n                if is_orphan", "r_kind == ExprKind::UnresolvedLookupExpr;\n                if is_orphan"),
 'RB3': (R, """            ) || (is_orphan
                && deps.is_none()""", """            ) || (false && is_orphan
                && deps.is_none()"""),
 'RB4': (R, """    if e_chain.iter().all(|&p| !reach.contains(p) && ast.exprs.get(p).kind() == ExprKind::ParenExpr)
    {""", """    if false && e_chain.iter().all(|&p| !reach.contains(p) && ast.exprs.get(p).kind() == ExprKind::ParenExpr)
    {"""),
 'RB5': (R, """        for u in written.iter_mut() {
            u.cause = Some(crate::units::merge(u.cause, SPELLING_UNREACHED));
        }""", """        for u in written.iter_mut().filter(|u| u.templated_stream) {
            u.cause = Some(crate::units::merge(u.cause, SPELLING_UNREACHED));
        }"""),
 'RB6': (R, """            if written[main_idx].class == slip_model::digests::GroupClass::Derived {
                continue;
            }""", ""),
 'RB7': (R, "if n.has(DeclFlags::IMPLICIT) || crate::templ::made_by_instantiation(w, d) {", "if n.has(DeclFlags::IMPLICIT) {"),
 'RB8': (R, """            if let Some(def) = def_idx
                && let Some((f1, blo, bhi))""", """            if let Some(def) = def_idx.filter(|_| false)
                && let Some((f1, blo, bhi))"""),
 'RB9': (R, "&& expr_parent_chain(r_id, ctx.expr_parents) == e_chain", "&& expr_parent_chain(r_id, ctx.expr_parents).len() == e_chain.len()"),
 'RB10': (O, "            x != d && !w.ast.decls.get(x).has(slip_kiln::kiln::ast::decl::DeclFlags::IMPLICIT)\n", "            x != d && !w.ast.decls.get(x).has(slip_kiln::kiln::ast::decl::DeclFlags::IMPLICIT) && !crate::templ::made_by_instantiation(w, x)\n"),
 'RB11': (R, ".min_by_key(|&&(lo, hi, _, _)| (hi.saturating_sub(lo), off.saturating_sub(lo)))", ".max_by_key(|&&(lo, hi, _, _)| (hi.saturating_sub(lo), off.saturating_sub(lo)))"),
 'RB12': (R, """            if u.templated_stream {
                u.cause = Some(crate::units::merge(u.cause, SPELLING_UNREACHED));
                counts.unit_triggers += 1;
            }""", """            if u.templated_stream {
                u.cause = Some(crate::units::merge(u.cause, SPELLING_UNREACHED));
                counts.unit_triggers += 1;
            } else {
                u.cause = Some(crate::units::merge(u.cause, SPELLING_UNREACHED));
            }"""),
}
k=sys.argv[1]
f,a,b=M[k]
s=open(f).read()
assert s.count(a)==1, (k, s.count(a))
open(f,'w').write(s.replace(a,b))
print(f)
