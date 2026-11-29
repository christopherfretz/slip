import sys
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211/crates/slip_digest/src/"
OP, LE, OS = "operands.rs", "operands/ledger.rs", "own_spelling.rs"
M = {
 "M-MFA-skip-redecl": [(OP, "if ledger::redeclaring_friend(ast, x).is_none() {", "if true {")],
 "M-MFA-none-head": [(OP, "head_with_defaults(w, info.params, out, 0, own_redecl);", "let _ = own_redecl;")],
 "M-MFA-none-inst-guard": [(OP, "if !crate::templ::made_by_instantiation(w, d)\n                && let FriendTarget::Decl(t)", "if let FriendTarget::Decl(t)")],
 "M-MFA-none-defaults-guard": [(OP, "head_with_defaults(w, info.params, out, 0, own_redecl);", "let _ = own_redecl; head_with_defaults(w, info.params, out, 0, true);")],
 "M-MFB-inst-rep": [(OS, "if crate::templ::made_by_instantiation(w, d) { w.representative(t) } else { t };", "t;")],
 "M-INC-no-include-climb": [(LE, "        let inc = sm.include_loc(loc);", "        let inc = Loc::INVALID;")],
 "M-MFC-no-macro-step": [(LE, "    let mut path = Vec::new();\n    for _ in 0..crate::operands::MAX_DEPTH {\n        if !loc.is_macro() {", "    let mut path = Vec::new();\n    loc = sm.expansion_loc(loc);\n    for _ in 0..crate::operands::MAX_DEPTH {\n        if !loc.is_macro() {")],
 "M-D1-at-least-one": [(LE, "        (Some(&(_, _, f)), None) => Some(f),", "        (Some(&(_, _, f)), _) => Some(f),")],
 "M-D4-mark-in-types": [(OP, "if w.head_claims && w.in_key == 0 && w.type_nesting == 0 {", "if w.head_claims {")],
 "M-Q4A-no-resolved-fn-tmpl": [(OS, "if !unresolved || resolved_friend_fn_template(w, target, form, &head_list) {", "if !unresolved {")],
 "M-Q4A-ignore-inline-ns": [(OS, "if lf.contains(LookupFlags::VIA_INLINE) || lf.contains(LookupFlags::ADL_ONLY) {", "if lf.contains(LookupFlags::ADL_ONLY) {")],
 "M-Q4A-ignore-sig-check": [(OS, ".any(|cand| fn_template_relative_sig(w, cand).as_deref() == Some(ft_sig.as_slice()))", ".any(|_cand| !ft_sig.is_empty())")],
 # reviewer's own
 "R1-defaults-never": [(OP, "head_with_defaults(w, info.params, out, 0, own_redecl);", "let _ = own_redecl; head_with_defaults(w, info.params, out, 0, false);")],
 "R2-rep-for-pattern": [(OS, "if crate::templ::made_by_instantiation(w, d) { w.representative(t) } else { t };", "w.representative(t);")],
 "R3-sig-no-head": [(OS, "    crate::templ::template_head(w, &mut s, info.params);\n    w.write_type(&mut s, pat_ty);", "    w.write_type(&mut s, pat_ty);")],
 "R4-sig-no-requires": [(OS, "    s.opt(req.is_some());\n    if let Some(r) = req {\n        crate::expr_dep::profile_expr(w, &mut s, r);\n    }\n    w.spelling_off -= 1;", "    let _ = req;\n    w.spelling_off -= 1;"),
                         (OS, "        || form.requires != ast.templates.trailing_requires.get(ft_pat).copied()\n", "")],
 "R5-no-ctx-check": [(OS, "    if ast.decls.get(ft).ctx().is_none_or(|c| ast.first(c) != ast.first(ns)) {\n        return false;\n    }\n", "")],
 "R6-no-hidden-filter": [(OS, "                && !crate::units::pattern_friend(w, rep)\n", ""), (OS, "if lf.contains(LookupFlags::VIA_INLINE) || lf.contains(LookupFlags::ADL_ONLY) {", "if lf.contains(LookupFlags::VIA_INLINE) {")],
}
if sys.argv[1] == "list":
    print(" ".join(M)); sys.exit(0)
for f, a, b in M[sys.argv[1]]:
    p = W + f
    s = open(p).read()
    if s.count(a) != 1:
        print("PATTERN NOT UNIQUE/FOUND", sys.argv[1], f, s.count(a)); sys.exit(1)
    open(p, "w").write(s.replace(a, b))
print("applied", sys.argv[1])
