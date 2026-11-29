"""Applies one WP-189 review mutant to the rev-189 worktree (exact, unique replacements)."""
import sys

ROOT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-189/"
G = "crates/slip_digest/src/gpat.rs"
R = "crates/slip_digest/src/relax.rs"
W = "crates/slip_digest/src/walk.rs"
C = "crates/slip_verify/src/compare.rs"
RUN = "crates/slip_verify/src/run.rs"

SPINE_HEAD = "let n = ast.exprs.get(e);\n        if n.kind() == ExprKind::BinaryOperator"
JOIN_SPINE = ("if on_constraint_spine\n                && n.kind() == ExprKind::BinaryOperator\n"
              "                && matches!(ast.exprs.binary_op(expr), BinaryOp::LAnd | BinaryOp::LOr)\n")

M = {
    "M1": [(G, "if n.aux() & 1 == 0 || ast.templates.expr_nns.get(expr).is_some() {", "if false {")],
    "M1b": [(G, "if n.aux() & 1 == 0 || ast.templates.expr_nns.get(expr).is_some() {", "if false {"),
            (G, "        if !fs.adl() {\n", "        if false {\n")],
    "M2": [(G, "if entry_set != walk_set {", "if false {")],
    "M3": [(G, "s.uv(1);\n        w.write_ref(&mut s, target);", "w.write_ref(&mut s, target);"),
           (G, "s.uv(2);\n        2", "2"),
           (G, "s.uv(3);\n        3", "3")],
    "M4": [(G, "    s.uv(flags);\n", "    let _ = flags;\n")],
    "M5": [(G, "    w.write_ref(&mut s, row.spec);\n", "")],
    "M6": [(G, "for &sid in spec_ids {", "for &sid in spec_ids.iter().take(1) {")],
    "M7": [(G, "    for &entry in entries {\n",
            "    for &entry in entries {\n"
            "        let ast = w.ast;\n"
            "        if let Some(fs) = ast.written_refs.found_at_definition(entry) {\n"
            "            let mut s = Stream::new();\n"
            "            for fd in fs.decls.iter() { w.write_ref(&mut s, fd.decl); }\n"
            "            rows_with_kind.push((s.as_bytes().to_vec(), 0));\n"
            "        }\n")],
    "M8": [(R, "PendingFact::Set { decls, strict_bytes, join, .. } => {\n                if join.is_admitted()",
            "PendingFact::Set { decls, strict_bytes, join, .. } => {\n                if false && join.is_admitted()")],
    "M9": [(C, "if !cx.has_namespace_rule || !cx.namespace_rule_used {", "if !cx.has_namespace_rule {")],
    "M10": [(C, "        if created.binary_search(&k).is_ok() {\n            return false;\n        }\n",
             "        let _ = (created, k);\n")],
    "M11": [(C, "let ok = e.scoped == 2 || (e.scoped == 1 && lacks_hider);",
             "let ok = e.scoped == 2 || e.scoped == 0 || (e.scoped == 1 && lacks_hider);")],
    "M12": [(C, "let ok = e.scoped == 2 || (e.scoped == 1 && lacks_hider);",
             "let ok = e.scoped == 2 || (e.scoped == 1 && (lacks_hider || true));")],
    "M13": [(C, "                &post_s.elems,\n                post_s.hider,\n",
             "                &post_s.elems,\n                pre_s.hider,\n"),
            (C, "&pre_s.elems, pre_s.hider, exemptions", "&pre_s.elems, post_s.hider, exemptions")],
    "M14": [(G, "        let Some(start) = enclosing else {\n            return false;\n        };\n",
             "        let Some(start) = enclosing else {\n            return false;\n        };\n"
             "        let _ = start;\n"
             "        for d in ast.decls.ids() {\n"
             "            if ast.decls.get(d).kind() == DeclKind::Namespace\n"
             "                && self.ns_is_scoped_2(ast, rules, d)\n"
             "                && ast.lookup_local(ast.first(d), site_name).iter().next().is_some()\n"
             "            {\n"
             "                return true;\n"
             "            }\n"
             "        }\n")],
    "M15": [(G, "DeclKind::UsingDirective => true,", "DeclKind::UsingDirective => false,")],
    "M16": [(RUN, "let witnessed = cs.rows >= 1;", "let witnessed = a.changed.iter().any(|c| c.rows >= 1);")],
    "M17": [(RUN, "entry.witnessed |= witnessed;", "entry.witnessed &= witnessed;")],
    "M18": [(C, "pattern_digest(class, &key, &post_u.frame, &set_payloads)",
             "pattern_digest(class, &key, &post_u.relaxed, &set_payloads)")],
    "M19": [(W, "        self.unit.s6_lambda_requires > 0\n            || (self.unit.s6_generic_lambda_body > 0 && self.unit.s6_unevaluated > 0)\n",
             "        (self.unit.s6_lambda_requires > 0\n            || (self.unit.s6_generic_lambda_body > 0 && self.unit.s6_unevaluated > 0)) && false\n")],
    "M20": [(C, "if pk.len() != 1 || qk.len() != 1 || r.len() != 1 || a.len() != 1 {",
             "if pk.is_empty() || qk.is_empty() || r.is_empty() || a.is_empty() {")],
    "O1": [(G, "| BuiltinType::Float64x\n", "| BuiltinType::Float64x\n                            | BuiltinType::Dependent\n")],
    "O2": [(G, "| TypeKind::Function => return true,", "| TypeKind::Function\n            | TypeKind::Enum => return true,")],
    "O3": [(G, "ops.into_iter().flatten().all(|op| {", "ops.into_iter().flatten().take(1).all(|op| {")],
    "O4": [(C, "            if pre_s.keep || post_s.keep {\n                return None;\n            }\n",
            "            if pre_s.keep || post_s.keep {\n                return None;\n            }\n"
            "            if pre_s.non_overloadable && post_s.non_overloadable {\n                return Some(true);\n            }\n")],
    "A1a": [(G, SPINE_HEAD,
             "let n = ast.exprs.get(e);\n"
             "        if n.kind() == ExprKind::ParenExpr {\n"
             "            stack.push(ast.exprs.operand(e));\n"
             "            continue;\n"
             "        }\n"
             "        if n.kind() == ExprKind::BinaryOperator")],
    "A1b": [(G, SPINE_HEAD,
             "let n = ast.exprs.get(e);\n"
             "        if n.kind() == ExprKind::CXXFoldExpr && seen.insert(e) {\n"
             "            out.push(e);\n"
             "            continue;\n"
             "        }\n"
             "        if n.kind() == ExprKind::BinaryOperator"),
            (G, JOIN_SPINE,
             "if on_constraint_spine\n                && (n.kind() == ExprKind::CXXFoldExpr || (n.kind() == ExprKind::BinaryOperator\n"
             "                && matches!(ast.exprs.binary_op(expr), BinaryOp::LAnd | BinaryOp::LOr)))\n")],
    "A2": [(R, "        if s6_excluded {\n            state.sites_not_admitted += 1;",
            "        if s6_excluded && !on_constraint_spine {\n            state.sites_not_admitted += 1;")],
    "A3": [(G, "if on_constraint_spine\n                && n.kind() == ExprKind::BinaryOperator\n",
            "if (on_constraint_spine || true)\n                && n.kind() == ExprKind::BinaryOperator\n")],
    # Reviewer's own.
    "X1": [(G, "        if desugared != q {\n            q = desugared;\n",
            "        if desugared != q {\n"
            "            if types.kind(types.canonical(q).ty()) == TypeKind::Enum {\n                return true;\n            }\n"
            "            q = desugared;\n")],
    "X2": [(G, "            TypeView::Decltype { underlying, .. } => {\n                q = underlying;\n",
            "            TypeView::Decltype { underlying, .. } => {\n"
            "                if types.kind(types.canonical(underlying).ty()) == TypeKind::Enum {\n                    return true;\n                }\n"
            "                q = underlying;\n")],
    "X3": [(G, SPINE_HEAD,
            "let n = ast.exprs.get(e);\n"
            "        if e != root && n.kind() == ExprKind::ParenExpr {\n"
            "            stack.push(ast.exprs.operand(e));\n"
            "            continue;\n"
            "        }\n"
            "        if n.kind() == ExprKind::BinaryOperator")],
    "X4": [(RUN, "(a.pattern, cs.index)", "(a.pattern, 0)", 2)],
    "X5": [(G, "            None => 1,", "            None => 2,")],
    "X6": [(G, "rloc.is_valid() && declared_before_site(sm, rloc, site_loc)", "rloc.is_valid()")],
    "X7": [(G, "    for &entry in entries {\n        let Some(spec_ids)",
            "    for &entry in entries.iter().take(1) {\n        let Some(spec_ids)")],
    "X8": [(G, SPINE_HEAD,
            "let n = ast.exprs.get(e);\n"
            "        if n.kind() == ExprKind::UnaryOperator && matches!(ast.exprs.unary_op(e), UnaryOp::LNot) {\n"
            "            let mut c = ast.exprs.operand(e);\n"
            "            if ast.exprs.get(c).kind() == ExprKind::ParenExpr {\n                c = ast.exprs.operand(c);\n            }\n"
            "            stack.push(c);\n"
            "            continue;\n"
            "        }\n"
            "        if n.kind() == ExprKind::BinaryOperator")],
}


def apply(mid, dry):
    files = {}
    for spec in M[mid]:
        f, old, new = spec[0], spec[1], spec[2]
        want = spec[3] if len(spec) > 3 else 1
        text = files.get(f)
        if text is None:
            with open(ROOT + f, encoding="utf-8") as h:
                text = h.read()
        n = text.count(old)
        if n != want:
            sys.exit(f"{mid}: {f}: expected {want} match(es), found {n}: {old[:60]!r}")
        files[f] = text.replace(old, new)
    if not dry:
        for f, text in files.items():
            with open(ROOT + f, "w", encoding="utf-8") as h:
                h.write(text)
    print(" ".join(sorted(files)))


if __name__ == "__main__":
    if sys.argv[1] == "--check":
        for k in M:
            apply(k, True)
    else:
        apply(sys.argv[1], False)
