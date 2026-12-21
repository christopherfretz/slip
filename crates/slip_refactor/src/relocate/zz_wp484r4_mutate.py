# Review probe mutator (WP-484 r4): python3 -I zz_wp484r4_mutate.py <repo> <mutant>
import sys, pathlib
R = pathlib.Path(sys.argv[1]); mid = sys.argv[2]
H = "crates/slip_refactor/src/relocate/holder.rs"
ROWS = "crates/slip_refactor/src/relocate/requalify/rows.rs"
A = "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n    holder::is_friend_declarator(ast, r)\n"
def at(body):
    return (ROWS, A, "fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {\n" + body + "    holder::is_friend_declarator(ast, r)\n")
M = {
 "MG1": at("    let _raw = r.enclosing;\n"),
 "MG2": at("    let &slip_kiln::kiln::ast::written_refs::WrittenRef { enclosing: _raw, .. } = r;\n"),
 "MG3": at("    let slip_kiln::kiln::ast::written_refs::WrittenRef { ref enclosing, .. } = *r;\n    let _raw: Option<slip_kiln::kiln::ast::ids::DeclId> = *enclosing;\n"),
 "MG4": at("    #[allow(unused_mut)]\n    let slip_kiln::kiln::ast::written_refs::WrittenRef { mut enclosing, .. } = *r;\n    let _raw: Option<slip_kiln::kiln::ast::ids::DeclId> = enclosing;\n"),
 "MG4b": at("    #[allow(unused_mut)]\n    let slip_kiln::kiln::ast::written_refs::WrittenRef { ref mut enclosing, .. } = r.clone();\n    let _raw: Option<slip_kiln::kiln::ast::ids::DeclId> = *enclosing;\n"),
 "MG5": at("    let _raw = r.entity.map(|e| slip_kiln::kiln::ast::written_refs::WrittenRefs::text_owner(&ast.written_refs, e));\n    let _co = r.entity.and_then(|e| slip_kiln::kiln::ast::Ast::closure_owner(ast, e));\n"),
 # escape forms (expected to pass the guard; for the coordinator's follow-up list)
 "MX1": at("    let _raw = r.entity.map(|e| (slip_kiln::kiln::ast::written_refs::WrittenRefs::text_owner)(&ast.written_refs, e));\n"),
 "MX2": at("    let tow = slip_kiln::kiln::ast::written_refs::WrittenRefs::text_owner;\n    let _raw = r.entity.map(|e| tow(&ast.written_refs, e));\n"),
 # guard-code mutants (the r4 change itself)
 "MR1": (H, "                    while before > 0\n                        && matches!(&prod[before - 1].1, Tok::Ident(kw) if kw == \"ref\" || kw == \"mut\")\n", "                    while false && before > 0\n                        && matches!(&prod[before - 1].1, Tok::Ident(kw) if kw == \"ref\" || kw == \"mut\")\n"),
 "MR2": (H, "                Tok::ColonColon => {\n                    let is_holder_mod", "                Tok::ColonColon if false => {\n                    let is_holder_mod"),
 "MR3": (H, "Some(Tok::Ident(p)) if p == \"holder\");", "Some(Tok::Ident(p)) if p == \"holder\") && false;"),
 "MR4": (H, "                    let is_named_field = before == idx\n                        && matches!", "                    let is_named_field = true\n                        && matches!"),
 "MR5": (H, "Tok::Ident(kw) if kw == \"ref\" || kw == \"mut\")", "Tok::Ident(kw) if kw == \"ref\")"),
 "MR6": (H, "Tok::Ident(kw) if kw == \"ref\" || kw == \"mut\")", "Tok::Ident(kw) if kw == \"mut\")"),
 "MR7": (H, "                        && prod.get(idx + 2).is_some_and(|(_, t)| *t == Tok::Punct('('))\n                        && matches!(\n                            name.as_str(),\n                            \"text_owner\" | \"prototype_param_owner\" | \"holders\" | \"closure_owner\"", "                        && matches!(\n                            name.as_str(),\n                            \"text_owner\" | \"prototype_param_owner\" | \"holders\" | \"closure_owner\""),
}
f, a, b = M[mid]
p = R / f; t = p.read_text()
n = t.count(a)
if n != 1:
    print(f"{mid}: anchor count {n}"); sys.exit(2)
p.write_text(t.replace(a, b)); print(f"{mid}: applied to {f}")
