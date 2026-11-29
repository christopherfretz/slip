#!/usr/bin/env python3
"""One mutation at a time over slip_digest; runs lib+differ+equal+indeterminate; restores with git checkout."""
import subprocess, sys, os, re, json
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b"
SRC = WT + "/crates/slip_digest/src/"
LOG = "/Volumes/AgentWork/slip-helper/.build/review-106/d/mut/"
M = {}
def m(i, fn, old, new, count=1): M[i] = (fn, old, new, count)
P = "/Volumes/AgentWork/slip-helper/.build/review-106b/tools/mutate.py"
ns = {}
exec(open(P).read().split("def run")[0].replace("os.makedirs(LOG, exist_ok=True)", ""), ns)
for k, (fn, old, new) in ns["M"].items():
    m(k, fn, old, new)
# predecessor mutants adapted to the current code
m("F06'", "expr_dep.rs", "            if let Some(cause) = w.profile_lost_sugar(p, e) {", "            if let Some(cause) = { let _ = (&p, &e); None::<Cause> } {")
m("X01'", "types.rs", """        K::GenericSelectionExpr => {
            if let GenericControl::Type(t, _) = x.generic_control(e, &ast.lists) {
                stack.push(ScanItem::Type(t));
            }""", """        K::GenericSelectionExpr => {
            let _ = GenericControl::Type;""")
m("X02'", "types.rs", """        K::PackIndexingExpr => {
            push_opt(stack, ExprId::try_new(n.a()));
            push_opt(stack, ExprId::try_new(n.b()));
        }""", """        K::PackIndexingExpr => {}""")
m("X04'", "types.rs", """                if let Some(l) = r.template_args {
                    stack.push(ScanItem::Args(l));
                }
            }
            if let Some(m) = x.member_overload(e) {""", """                let _ = r.template_args;
            }
            if let Some(m) = x.member_overload(e) {""")
m("X05'", "types.rs", """        K::UnresolvedLookupExpr | K::CXXDependentScopeMemberExpr | K::UnresolvedMemberExpr => {
            if let Some(&q) = ast.templates.expr_nns.get(e) {
                stack.push(ScanItem::Nns(q));
            }
            if let Some(&l) = ast.templates.expr_targs.get(e) {
                stack.push(ScanItem::Args(l));
            }
        }""", """        K::UnresolvedLookupExpr | K::CXXDependentScopeMemberExpr | K::UnresolvedMemberExpr => {}""")
m("X07'", "types.rs", """                && let Some(t) = x.trait_type_arg(e)
            {
                stack.push(ScanItem::Type(t));
            }""", """                && let Some(t) = x.trait_type_arg(e)
            {
                let _ = t;
            }""")
m("X11'", "types.rs", "let lost = if n == canon { None } else { lost_sugar_nns_cause(self.ast, n) };", "let lost: Option<Cause> = if n == canon { None } else { None };")
m("X12'", "types.rs", "let lost = if n == canon { None } else { lost_sugar_tname_cause(self.ast, n) };", "let lost: Option<Cause> = if n == canon { None } else { None };")
# neon's sweep mutants
m("SW-M1", "keys.rs", "                                s.absorb(crate::types::lost_sugar_cause(ast, wp.ret()));", "                                let _ = wp.ret();")
m("SW-M2", "templ.rs", "s.absorb(crate::types::lost_sugar_arg_cause(ast, a));", "let _ = a;", 2)
m("SW-M3", "expr_core.rs", """    if let Some(l) = template_args
        && !named.is_some_and(|d| names_template(w, d))
        && let Some(c) = crate::types::lost_sugar_args_cause(w.ast, l)
    {
        out.push(Item::Cause(c));
    }""", """    let _ = (template_args, named);""")
m("SW-M4", "expr_profile.rs", """            s.uv(ARGS_NONE);
            s.absorb(crate::types::lost_sugar_args_cause(ast, l));""", """            s.uv(ARGS_NONE);
            let _ = l;""")
# mine: memo
m("Y01", "types.rs", "        let key = p.raw();", "        let key = 0u32; let _ = p.raw();")
m("Y02", "types.rs", "        let cause = lost_sugar_expr_cause(self.ast, e);", "        let cause: Option<Cause> = None; let _ = e;")
# stmt arms
m("Y04", "types.rs", """        S::CompoundStmt => {
            stack.extend(ast.lists.iter::<StmtId>(stmts.compound_body(s)).map(ScanItem::Stmt));
        }""", "        S::CompoundStmt => {}")
m("Y05", "types.rs", """        S::DeclStmt => {
            stack.extend(ast.lists.iter::<DeclId>(stmts.decl_stmt_decls(s)).map(ScanItem::Decl));
        }""", "        S::DeclStmt => {}")
m("Y06", "types.rs", "        S::ReturnStmt => push_expr(stack, stmts.return_value(s)),", "        S::ReturnStmt => {}")
m("Y07", "types.rs", "        S::ExprStmt => stack.push(ScanItem::Expr(stmts.expr_stmt_expr(s))),", "        S::ExprStmt => {}")
m("Y08", "types.rs", """            push_expr(stack, d.cond);
            push_stmt(stack, d.then);""", """            push_stmt(stack, d.then);""")
# decl arms
m("Y09", "types.rs", """    if let Some(t) = n.ty() {
        stack.push(ScanItem::Type(t));
    }
    if let Some(t) = decls.written_decl_type(d) {""", """    let _ = n;
    if let Some(t) = decls.written_decl_type(d) {""")
m("Y10", "types.rs", """    if let Some(t) = decls.written_decl_type(d) {
        stack.push(ScanItem::Type(t));
    }""", "")
m("Y11", "types.rs", """    if let Some(v) = decls.var(d)
        && let Some(init) = v.init
    {
        stack.push(ScanItem::Expr(init));
    }""", "")
m("Y12", "types.rs", """        if let Some(w) = fi.bit_width {
            stack.push(ScanItem::Expr(w));
        }""", "")
m("Y13", "types.rs", """        for b in decls.bases(d, &ast.lists) {
            stack.push(ScanItem::Type(b.ty));
        }""", "")
m("Y14", "types.rs", """    if let Some(ti) = ast.template_info(d) {
        let pl = ast.templates.param_list(ti.params);
        stack.extend(ast.lists.iter::<DeclId>(pl.params).map(ScanItem::Decl));""", """    if let Some(ti) = ast.template_info(d) {
        let pl = ast.templates.param_list(ti.params);""")
m("Y15", "types.rs", """    if let Some(&def) = ast.templates.defaults.get(d) {
        push_arg_scan(def.view(), stack);
    }""", "")
m("Y16", "types.rs", """        if let Some(body) = f.body {
            stack.push(ScanItem::Stmt(body));
        }""", "")
m("Y16b", "types.rs", """        stack.extend(ast.lists.iter::<DeclId>(f.params).map(ScanItem::Decl));""", "")
m("Y16c", "types.rs", """    if let Some(td) = decls.typedef(d) {
        stack.push(ScanItem::Type(td.underlying));
    }""", "")
m("Y16d", "types.rs", """        if let Some(u) = en.int_type {
            stack.push(ScanItem::Type(u));
        }""", "")
# lambda, compound literal, offsetof, stmtexpr, requires
m("Y17", "types.rs", """            for cap in &lam.captures {
                if cap.init
                    && let Some(v) = cap.var
                {
                    stack.push(ScanItem::Decl(v));
                }
            }""", "")
m("Y18", "types.rs", """            if let Some(op) = lam.call_op {
                stack.push(ScanItem::Decl(op));""", """            if let Some(op) = lam.call_op {
                let _ = op;""")
m("Y19", "types.rs", """            if let Some(body) = lam.body {
                stack.push(ScanItem::Stmt(body));
            }""", "")
m("Y20", "types.rs", "            stack.push(ScanItem::Type(x.compound_literal_written_type(e)));", "            let _ = x.compound_literal_written_type(e);")
m("Y21", "types.rs", """            if let Some((t, _)) = x.offsetof_pattern(e) {
                stack.push(ScanItem::Type(t));
            }""", "            let _ = x.offsetof_pattern(e);")
m("Y21b", "types.rs", """            if let Some((t, _)) = x.offsetof_designator(e) {
                stack.push(ScanItem::Type(t));
            }""", "            let _ = x.offsetof_designator(e);")
m("Y36", "types.rs", "                stack.extend(ast.lists.iter::<DeclId>(r.params).map(ScanItem::Decl));", "")
m("Y37", "types.rs", "            stack.push(ScanItem::Stmt(x.stmt_expr_body(e)));", "            let _ = x.stmt_expr_body(e);")
# keys.rs redecl scans
m("Y22", "keys.rs", """                    if let Some(pt) = ast.decls.get(param).ty() {
                        s.absorb(crate::types::lost_sugar_cause(ast, pt));
                    }""", "")
m("Y23", "keys.rs", """                for &pt in ast.types.params(&wp) {
                    s.absorb(crate::types::lost_sugar_cause(ast, pt));
                }""", "                let _ = wp;")
m("Y24", "keys.rs", "                        s.absorb(crate::types::lost_sugar_cause(ast, orig));", "                        let _ = orig;")
m("Y24b", "keys.rs", "        for r in ast.redecls_of(f) {\n            if let Some(wp) = written_func_proto(ast, r) {", "        for r in ast.redecls_of(f).take(1) {\n            if let Some(wp) = written_func_proto(ast, r) {")
# can_acquire arms
CA = """            | TypeView::Atomic(_)
            | TypeView::ExtQual { base: _, word: _ }
            | TypeView::DependentAddrSpace { pointee: _, space: _ } => return true,"""
m("Y25", "types.rs", CA, """            | TypeView::ExtQual { base: _, word: _ }
            | TypeView::DependentAddrSpace { pointee: _, space: _ } => return true,
            TypeView::Atomic(_) => return false,""")
m("Y26", "types.rs", CA, """            | TypeView::Atomic(_)
            | TypeView::DependentAddrSpace { pointee: _, space: _ } => return true,
            TypeView::ExtQual { base: _, word: _ } => return false,""")
m("Y27", "types.rs", CA, """            | TypeView::Atomic(_)
            | TypeView::ExtQual { base: _, word: _ } => return true,
            TypeView::DependentAddrSpace { pointee: _, space: _ } => return false,""")
# member / declref qualifier
m("Y28", "expr.rs", "        crate::expr_core::decl_ref_extra_lost_sugar(w, member, qualifier, template_args, out);", "        let _ = (member, qualifier, template_args);")
m("Y29", "expr_core.rs", """    if let Some(q) = qualifier
        && let Some(c) = crate::types::lost_sugar_nns_cause(w.ast, q)
    {
        out.push(Item::Cause(c));
    }""", "    let _ = qualifier;")
m("Y30", "types.rs", """            if let Some(r) = x.decl_ref_extra(e) {
                if let Some(q) = r.qualifier {
                    stack.push(ScanItem::Nns(q));
                }""", """            if let Some(r) = x.decl_ref_extra(e) {
                let _ = r.qualifier;""")
# scan core
m("Y32", "types.rs", """                {
                    stack.push(ScanItem::Expr(e));
                }
            }
            ScanItem::Expr(e) => {""", """                {
                    let _ = e;
                }
            }
            ScanItem::Expr(e) => {""")
m("Y33", "types.rs", """(types.is_canonical(x.ty())
                    && !types.flags(x.ty()).intersects(TypeFlags::DEPENDENT_INSTANTIATION))""", "types.is_canonical(x.ty())")
m("Y35", "types.rs", """                                && can_acquire_top_level_quals(ast, u)
                            {""", """                                && false && can_acquire_top_level_quals(ast, u)
                            {""")
m("Y40", "types.rs", "        t.cause = t.cause.or(lost);\n        t\n", "        let _ = lost;\n        t\n")
m("Y43", "types.rs", """                                stack.push(ScanItem::Expr(expr));
                                if let NoexceptValue::Dependent(pr) = value {""", """                                let _ = expr;
                                if let NoexceptValue::Dependent(pr) = value {""")
m("Y44", "types.rs", """                        if let Some(e) = size_expr {
                            stack.push(ScanItem::Expr(e));
                        }""", "                        let _ = size_expr;")
m("Y45", "types.rs", """                    TypeView::Decltype { expr, underlying } => {
                        stack.push(ScanItem::Expr(expr));
                        stack.push(ScanItem::Type(underlying));""", """                    TypeView::Decltype { expr, underlying } => {
                        stack.push(ScanItem::Expr(expr));
                        let _ = underlying;""")
m("Y46", "types.rs", """                    TypeView::Typedef { decl: _, underlying }
                    | TypeView::Using { shadow: _, underlying } => {
                        stack.push(ScanItem::Type(underlying));""", """                    TypeView::Typedef { decl: _, underlying }
                    | TypeView::Using { shadow: _, underlying } => {
                        let _ = underlying;""")

exec(open('/Volumes/AgentWork/slip-helper/.build/impl-106-fr3/tools/fr3_mut.py').read())
# --- review d: my mutants (Q1-Q3) ---
m("D1", "types.rs", "        if unqual && ext {\n            return true;\n        }", "        if unqual || ext {\n            return true;\n        }")
m("D2", "types.rs", "            TypeKind::Atomic | TypeKind::ExtQual | TypeKind::DependentAddrSpace => ext = true,", "            TypeKind::Atomic | TypeKind::DependentAddrSpace => ext = true,")
m("D3", "templ.rs", "            Some((TemplLinkKind::PartialSpecialization, i)) => {\n                ast.templates.partial(i).map(|p| p.canonical)\n            }", "            Some((TemplLinkKind::PartialSpecialization, i)) => {\n                let _ = i;\n                None\n            }")
m("D5", "types.rs", "    matches!(v, ArgView::Expr { expr: _, profile: _ } | ArgView::Pack(_))", "    matches!(v, ArgView::Expr { expr: _, profile: _ })")
m("D6", "templ.rs", "                        ArgView::Pack(p) => stack.push(Item::Args(p)),", "                        ArgView::Pack(p) => {\n                            let _ = p;\n                        }")
m("D7", "templ.rs", "                                stack.push(Item::Args(i.args));\n                            }\n                            c = ast.decls.get(x).ctx();", "                                stack.push(Item::Args(i.args));\n                            }\n                            c = None;")
m("D8", "templ.rs", "                any && ast.types.canonical_kind(ty)\n                    == slip_kiln::kiln::ast::types::TypeKind::Function\n                    || type_holds_ext_quals(ast, ty, any)", "                type_holds_ext_quals(ast, ty, any)")
m("D9", "types.rs", "    if f.height > SCAN_HEIGHT_LIMIT {", "    if f.height >= SCAN_HEIGHT_LIMIT {")

def run(cmd, log):
    with open(log, "w") as f:
        r = subprocess.run(["bash", "-c", f"cd {WT} && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-106d && {cmd}"], stdout=f, stderr=subprocess.STDOUT)
    return r.returncode
def fails_of(txt):
    d = set(re.findall(r"^((?:differ|equal|indeterminate)/[^:\s]+):", txt, re.M))
    u = set("lib:" + x for x in re.findall(r"^test (\S+) \.\.\. FAILED", txt, re.M))
    return d | u
ids = sys.argv[1:]
if ids == ["list"]:
    for k, (fn, old, new, c) in M.items():
        print(k, fn, open(SRC + fn).read().count(old), "want", c)
    sys.exit()
base = None
bp = LOG + "BASE.json"
if os.path.exists(bp):
    base = set(json.load(open(bp)))
LIB = os.environ.get("MUT_LIB") == "1"
SUF = ".lib.log" if LIB else ".log"
CMD = "timeout 2400 cargo test -p slip_digest " + ("--lib" if LIB else "--test differ --test equal --test indeterminate") + " --no-fail-fast"
if os.environ.get("MUT_Y") == "1":
    SUF = ".y.log"; CMD = "SLIP_DIGEST_ONLY=zz_y timeout 900 cargo test -p slip_digest --test differ"
for mid in ids:
    if mid == "BASE":
        rc = run(CMD, LOG + "BASE" + SUF)
        f = fails_of(open(LOG + "BASE" + SUF).read())
        json.dump(sorted(f), open(bp, "w"))
        base = f
        print(f"BASE: rc={rc} fails({len(f)})={sorted(f)}", flush=True)
        continue
    fn, old, new, cnt = M[mid]
    path = SRC + fn
    orig = open(path).read()
    n = orig.count(old)
    if n != cnt:
        print(f"{mid}: pattern count {n} (want {cnt}), skipped", flush=True); continue
    open(path, "w").write(orig.replace(old, new))
    try:
        log = LOG + mid + SUF
        rc = run(CMD, log)
        txt = open(log).read()
        err = "error[" in txt or "could not compile" in txt
        f = fails_of(txt)
        new_f = sorted(f - (base or set()))
        gone = sorted((base or set()) - f)
        verdict = "COMPILE-ERROR" if err else ("KILLED" if new_f else "SURVIVED")
        print(f"{mid}: {verdict} rc={rc} new_fails({len(new_f)})={new_f[:10]} gone={gone}", flush=True)
    finally:
        open(path, "w").write(orig)
        subprocess.run(["git", "-C", WT, "checkout", "--", "crates/slip_digest/src/" + fn])
print("MUTDONE", flush=True)
