# Review probe mutator (WP-484 r2, r3): python3 -I zz_wp484_mutate.py <repo> <mutant>
import sys, pathlib
# usage: mutate.py <repo> <mutant-id>  (applies one mutant; exits 2 if the anchor is not unique)
R = pathlib.Path(sys.argv[1]); mid = sys.argv[2]
H = "crates/slip_refactor/src/relocate/holder.rs"
M = {
 # resolve(): drop Kiln's text_owner link (the r1 raw-holder mutant, now in the one accessor)
 "MA": (H, "    let owner = refs.text_owner(raw);\n", "    let owner = { let _ = refs; raw };\n"),
 # parameter_carrier: drop the real-parameter projection (F2)
 "MB": (H, "                ast.decls.get(owner).ctx().filter(|&f| ast.decls.function(f).is_some())\n", "                Some(owner)\n"),
 # parameter_carrier: drop template-parameter projection
 "MC": (H, "                let map = self.template_params.get_or_insert_with(|| template_params(ast));\n", "                return Some(owner);\n                #[allow(unreachable_code)]\n                let map = self.template_params.get_or_insert_with(|| template_params(ast));\n"),
 # closure_owner: skip resolve (raw closure owner)
 "MD": (H, "    match resolve(ast, &ast.written_refs, cache, Some(raw)) {\n        ResolvedOwner::None => ClosureStep::None,", "    match { let _ = &cache; ResolvedOwner::Decl(raw) } {\n        ResolvedOwner::None => ClosureStep::None,"),
 # closure_text_ctx: raw owner
 "ME": (H, "            match resolve(ast, &ast.written_refs, cache, Some(o)) {\n                ResolvedOwner::Decl(d) | ResolvedOwner::Unattached(d) => Some(d),", "            match { let _ = &cache; ResolvedOwner::Decl(o) } {\n                ResolvedOwner::Decl(d) | ResolvedOwner::Unattached(d) => Some(d),"),
 # writer_of: Unattached treated as attached (lexical)
 "MF": (H, "        ResolvedOwner::Unattached(_) | ResolvedOwner::None => None,\n    }\n}\n\n/// Canonical writing declaration of written reference `id`, falling back", "        ResolvedOwner::Unattached(d) => Some(d),\n        ResolvedOwner::None => None,\n    }\n}\n\n/// Canonical writing declaration of written reference `id`, falling back"),
 # lexical_writer_of: Unattached dropped
 "MG": (H, "    match resolve(ast, &ast.written_refs, cache, ast.written_refs.get(id).enclosing) {\n        ResolvedOwner::Decl(d) | ResolvedOwner::Unattached(d) => Some(d),\n        ResolvedOwner::None => None,\n    }\n}\n\n/// Namespace-scope unit", "    match resolve(ast, &ast.written_refs, cache, ast.written_refs.get(id).enclosing) {\n        ResolvedOwner::Decl(d) => Some(d),\n        ResolvedOwner::Unattached(_) | ResolvedOwner::None => None,\n    }\n}\n\n/// Namespace-scope unit"),
 # of_raw: Unattached -> its lexical decl's unit instead of Text
 "MH": (H, "        ResolvedOwner::None | ResolvedOwner::Unattached(_) => return Holder::Text,\n", "        ResolvedOwner::Unattached(d) => d,\n        ResolvedOwner::None => return Holder::Text,\n"),
 # guard blind spot: raw read in rows.rs production code after a mid-file #[cfg(test)] fn
 "MG1": ("crates/slip_refactor/src/relocate/requalify/rows.rs", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    holder::is_friend_declarator(ast, r)\n", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    let _raw = r.enclosing; // raw holder read outside holder.rs\n    holder::is_friend_declarator(ast, r)\n"),
 # guard textual bypass: destructuring
 "MG2": ("crates/slip_refactor/src/relocate/requalify/s2_linkage.rs", "        let Some(writer) = holder::writer_of(ast, id, &mut holders) else { continue };\n", "        let &slip_kiln::kiln::ast::written_refs::WrittenRef { enclosing: raw_holder, .. } = row;\n        let Some(writer) = raw_holder.or(holder::writer_of(ast, id, &mut holders)) else { continue };\n"),
 # r3 guard bypasses (no behaviour change; the structural guard must report each)
 # MG3: binding-mode shorthand destructuring (`ref enclosing`)
 "MG3": ("crates/slip_refactor/src/relocate/requalify/rows.rs", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    holder::is_friend_declarator(ast, r)\n", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    let slip_kiln::kiln::ast::written_refs::WrittenRef { ref enclosing, .. } = *r;\n    let _raw: Option<slip_kiln::kiln::ast::ids::DeclId> = *enclosing;\n    holder::is_friend_declarator(ast, r)\n"),
 # MG4: `mut` shorthand destructuring
 "MG4": ("crates/slip_refactor/src/relocate/requalify/rows.rs", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    holder::is_friend_declarator(ast, r)\n", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    #[allow(unused_mut)]\n    let slip_kiln::kiln::ast::written_refs::WrittenRef { mut enclosing, .. } = *r;\n    let _raw: Option<slip_kiln::kiln::ast::ids::DeclId> = enclosing;\n    holder::is_friend_declarator(ast, r)\n"),
 # MG5: fully qualified (UFCS) calls of the forbidden Kiln methods
 "MG5": ("crates/slip_refactor/src/relocate/requalify/rows.rs", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    holder::is_friend_declarator(ast, r)\n", "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    let _raw = r.entity.map(|e| slip_kiln::kiln::ast::written_refs::WrittenRefs::text_owner(&ast.written_refs, e));\n    let _co = r.entity.and_then(|e| slip_kiln::kiln::ast::Ast::closure_owner(ast, e));\n    holder::is_friend_declarator(ast, r)\n"),
 # MF4: parameter_carrier never attaches a real parameter (simulates Kiln dropping the ParmVar->function ctx)
 "MF4": (H, "                ast.decls.get(owner).ctx().filter(|&f| ast.decls.function(f).is_some())\n", "                ast.decls.get(owner).ctx().filter(|&f| ast.decls.function(f).is_some() && false)\n"),
}
f, a, b = M[mid]
p = R / f; t = p.read_text()
n = t.count(a)
if n != 1:
    print(f"{mid}: anchor count {n}"); sys.exit(2)
p.write_text(t.replace(a, b)); print(f"{mid}: applied to {f}")
