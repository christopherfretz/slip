# Reviewer's own FR2 mutants (re-check c). (name, file, [(old, new)], extra_tests[, more])
C = 'crates/slip_digest/src/claims/'
FD = ['fold_differential']
M = [
 ("X1 reach: templated walk feeds the positive set", C+'mod.rs', [('        if in_tmpl {\n            reach.templated.insert(e);\n        } else {\n            reach.non_template.insert(e);\n        }', '        if false && in_tmpl {\n            reach.templated.insert(e);\n        } else {\n            reach.non_template.insert(e);\n        }')], []),
 ("X2 enum range = underlying type range", C+'repr.rs', [('    if en.is_scoped() || en.is_fixed() {\n        return Ok(None);', '    if true || en.is_scoped() || en.is_fixed() {\n        return Ok(None);')], FD),
 ("X3 enum signed range off by one", C+'repr.rs', [('Ok(Some((-half, half - 1)))', 'Ok(Some((-half, half)))')], []),
 ("X4 enum unsigned range one bit too wide", C+'repr.rs', [('let m = bits_unsigned(max_v).max(1);', 'let m = bits_unsigned(max_v).max(1) + 1;')], []),
 ("X5 lookup: no inline/anonymous child scopes", C+'roots.rs', [('        next.extend(ast.lookup.inline_children(x).iter().map(|&c| ast.primary_context(c)));\n', ''), ('        if let Some(v) = anon_children.get(&x) {', '        if let Some(v) = anon_children.get(&x).filter(|_| false) {')], []),
 ("X6 lookup: explicit using-directives not counted", C+'roots.rs', [('explicit_directives += 1;', 'explicit_directives += 0;')], []),
 ("X7 W6 only in casts (node, const and root guards off)", C+'eval.rs', [('    if is_wide_integer(checker.unit.ast, checker.unit.ast.exprs.get(expr).ty()) {\n        return Err(EvalErr::NotEvaluable(format!(', '    if false && is_wide_integer(checker.unit.ast, checker.unit.ast.exprs.get(expr).ty()) {\n        return Err(EvalErr::NotEvaluable(format!(')], FD,
   [(C+'repr.rs', [('            if width > MAX_INT_WIDTH {\n                // W6', '            if false && width > MAX_INT_WIDTH {\n                // W6'), ('    if is_wide_integer(ast, ty) {\n        // W6', '    if false && is_wide_integer(ast, ty) {\n        // W6')])]),
 ("X8 contradictory roots only by same spelling", C+'roots.rs', [('if matched.iter().any(|&j| assumptions[j].value != assumptions[idx].value) {', 'if matched.iter().any(|&j| assumptions[j].shape.callee == assumptions[idx].shape.callee && assumptions[j].value != assumptions[idx].value) {')], []),
]
