# WP-186 FR2 mutants. Reviewer's FR1 set (muts2.py), re-pointed where FR2
# moved the code, plus one or more per FR2 ruling. (name, file, [(old, new)], extra_tests)
C = 'crates/slip_digest/src/claims/'
FD = ['fold_differential']
M = [
 # ---- reviewer's set, unchanged patterns
 ("M2 manifest fold", C+'mod.rs', [('self.oven.try_fold(&mut bridge, expr)', 'self.oven.fold_manifest(&mut bridge, expr)')], []),
 ("R2 root arg values ignored", C+'roots.rs', [('.all(|(ev, av)| matches_assumed_value(ev, av))', '.all(|(_ev, _av)| true)')], []),
 ("K1 fold preconditions dropped", C+'mod.rs', [('    let rnode = ast.exprs.get(root);\n    if rnode\n', '    if true { return true; }\n    let rnode = ast.exprs.get(root);\n    if rnode\n')], []),
 ("E1 temp dtor ignored", C+'effects.rs', [('if !has_trivial_destructor(ast, ty) {\n                return Some("non-trivial temporary destructor"', 'if false && !has_trivial_destructor(ast, ty) {\n                return Some("non-trivial temporary destructor"')], []),
 ("nW3 ambiguity finding off", C+'check.rs', [('            if count > 1 {\n                return ClaimOutcome::Finding {\n                    reason: FindingReason::AmbiguousRootCallee', '            if false && count > 1 {\n                return ClaimOutcome::Finding {\n                    reason: FindingReason::AmbiguousRootCallee')], []),
 ("nW3v virtual dispatch accepted", C+'roots.rs', [('        if is_virtual_dispatch(ast, e, callee_decl) {\n            continue;', '        if false && is_virtual_dispatch(ast, e, callee_decl) {\n            continue;')], []),
 ("nW4 fp_env_unsafe off", C+'eval.rs', [('pub(crate) fn fp_env_unsafe(opts: FpOptions, flt_eval_method: i32) -> Option<&\'static str> {\n', 'pub(crate) fn fp_env_unsafe(opts: FpOptions, flt_eval_method: i32) -> Option<&\'static str> {\n    if true { let _ = (opts, flt_eval_method); return None; }\n')], []),
 ("nW5 stmt-expr refusal in effects off", C+'effects.rs', [('    if expr_contains_stmt_expr(checker.unit.ast, expr) {\n        return Some("GNU statement expression"', '    if false && expr_contains_stmt_expr(checker.unit.ast, expr) {\n        return Some("GNU statement expression"')], []),
 ("nM1 catch_unwind removed", C+'mod.rs', [('let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {', 'let res: Result<Option<ConstValueId>, Box<dyn std::any::Any + Send>> = Ok((|| {'), ('            self.oven.try_fold(&mut bridge, expr)\n        }));', '            self.oven.try_fold(&mut bridge, expr)\n        })());')], []),
 ("O1 enumerator coercion removed", C+'eval.rs', [('v = EvalValue::Int { signed: dst_s, width: dst_w, bits: coerced };', 'let _ = (dst_s, dst_w, coerced);')], []),
 ("O2 unsigned root max check off", C+'repr.rs', [('if unsigned_val > max_u {\n                            return Err(format!(\n                                "value {n} exceeds', 'if false && unsigned_val > max_u {\n                            return Err(format!(\n                                "value {n} exceeds')], []),
 # ---- reviewer's set, re-pointed
 ("R1 root arity ignored", C+'roots.rs', [('a.shape.args.len() == evaluated_args.len()', 'true')], []),
 ("R3 root callee unqualified", C+'roots.rs', [('.filter(|(_, l)| **l == RootLookup::Unique(first_callee))', '.filter(|(i, _)| assumptions[*i].shape.callee.rsplit("::").next() == qualified_decl_name(ast, first_callee).rsplit("::").next())')], []),
 ("nW1 claim-place template check off", C+'check.rs', [('if let Some(why) = checker.place_template_refusal(&claim.place) {', 'if let Some(why) = checker.place_template_refusal(&claim.place).filter(|_| false) {')], []),
 ("O3 anon-namespace callee accepted", C+'roots.rs', [('if is_in_anonymous_namespace(ast, first_callee) || !has_external_linkage(ast, first_callee)', 'if false && is_in_anonymous_namespace(ast, first_callee) || !has_external_linkage(ast, first_callee)')], []),
 ("O4 fp pragma text fallback off", C+'mod.rs', [('(base, self.unit_fp_pragma_word_in_source())', '(base, None)')], []),
 ("O5 landed-place template check off", C+'check.rs', [('&& let Some(why) = p.place_template_refusal(landed)', '&& let Some(why) = p.place_template_refusal(landed).filter(|_| false)')], []),
 ("O6 assumed-site template check off", C+'check.rs', [('if let Some(why) = checker.place_template_refusal(&site.place) {', 'if let Some(why) = checker.place_template_refusal(&site.place).filter(|_| false) {')], []),
 ("O7 dependence layer off", C+'mod.rs', [('        if self.dependent_self_or_ancestor(e) {', '        if false && self.dependent_self_or_ancestor(e) {')], []),
 ("O8 walk-set layers off (deps only)", C+'mod.rs', [('        if self.reach.templated.contains(&e) {', '        if false && self.reach.templated.contains(&e) {'), ('        if !self.reach.non_template.contains(&e) {', '        if false && !self.reach.non_template.contains(&e) {')], []),
 # ---- FR2 rulings
 ("W6 undone (all width guards off)", C+'eval.rs', [('    if is_wide_integer(checker.unit.ast, checker.unit.ast.exprs.get(expr).ty()) {\n        return Err(EvalErr::NotEvaluable(format!(', '    if false && is_wide_integer(checker.unit.ast, checker.unit.ast.exprs.get(expr).ty()) {\n        return Err(EvalErr::NotEvaluable(format!(')], FD,
   [(C+'repr.rs', [('            if width > MAX_INT_WIDTH {\n                // W6', '            if false && width > MAX_INT_WIDTH {\n                // W6'), ('    if is_wide_integer(ast, ty) {\n        // W6', '    if false && is_wide_integer(ast, ty) {\n        // W6'), ('(width <= MAX_INT_WIDTH).then_some((signed, width))', 'Some((signed, width))'), ('    debug_assert!(width <= MAX_INT_WIDTH, "mask_bits on a {width}-bit integer");\n', ''), ('    debug_assert!(width <= MAX_INT_WIDTH, "sign_extend on a {width}-bit integer");\n', '')])]),
 ("W6a node-type guard off", C+'eval.rs', [('    if is_wide_integer(checker.unit.ast, checker.unit.ast.exprs.get(expr).ty()) {\n        return Err(EvalErr::NotEvaluable(format!(', '    if false && is_wide_integer(checker.unit.ast, checker.unit.ast.exprs.get(expr).ty()) {\n        return Err(EvalErr::NotEvaluable(format!(')], []),
 ("W6b root-value width guard off", C+'repr.rs', [('    if is_wide_integer(ast, ty) {\n        // W6', '    if false && is_wide_integer(ast, ty) {\n        // W6')], []),
 ("W7 NotReached layer off (no positive set)", C+'mod.rs', [('        if !self.reach.non_template.contains(&e) {', '        if false && !self.reach.non_template.contains(&e) {')], []),
 ("W7b dependence of self only, not ancestors", C+'mod.rs', [('                Some(ParentNode::Expr(p)) => cur = *p,', '                Some(ParentNode::Expr(_)) => return false,')], []),
 ("W7c root-site template check off", C+'roots.rs', [('        if checker.is_expr_in_template(e) {\n            continue;', '        if false && checker.is_expr_in_template(e) {\n            continue;')], []),
 ("W8 lookup ambiguity ignored", C+'roots.rs', [('    if ambiguous || functions.len() > 1 {', '    if functions.len() > 1 {')], []),
 ("W8b step-2a lookup count ignored", C+'check.rs', [('                RootLookup::Ambiguous { count } => count,', '                RootLookup::Ambiguous { count } => count * 0,')], []),
 ("W8c contradictory same-function roots accepted", C+'roots.rs', [('if matched.iter().any(|&j| assumptions[j].value != assumptions[idx].value) {', 'if false && matched.iter().any(|&j| assumptions[j].value != assumptions[idx].value) {')], []),
 ("SF1 root enum value range off", C+'repr.rs', [('        && (x < lo || x > hi)\n', '        && false && (x < lo || x > hi)\n')], []),
 ("SF1b ranged-enum cast: fold precondition and structural check off", C+'mod.rs', [(') && ranged_enum_type(ast, n.ty()) =>', ') && false && ranged_enum_type(ast, n.ty()) =>')], [],
   [(C+'eval.rs', [('                                if x < lo || x > hi {', '                                if false && (x < lo || x > hi) {')])]),
 ("SF2 internal linkage accepted", C+'roots.rs', [('|| !has_external_linkage(ast, first_callee)', '|| false')], []),
 ("SF3 ConstStore not restored", C+'mod.rs', [('                self.consts = clone_const_store(ast);\n', '')], []),
 ("N-a inactive groups not skipped", C+'mod.rs', [('let skipped = self.unit.pp_record.map(|pp| skipped_groups(pp, sm)).unwrap_or_default();', 'let skipped: HashMap<FileId, Vec<(u32, u32)>> = { let _ = self.unit.pp_record.map(|pp| skipped_groups(pp, sm)); HashMap::new() };')], FD),
 ("N-a2 message names FENV_ACCESS", C+'mod.rs', [('.find(|w| active(w))', '.find(|w| active(w)).map(|_| "FENV_ACCESS")')], []),
]
