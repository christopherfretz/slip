"""The mutants for the tests on the final tree, each switched on by MUT=<name>. Throwaway."""
import sys
W=sys.argv[1]+'/'
F='crates/slip_reduce/src/fold.rs'; R='crates/slip_refactor/src/relocate/requalify/mod.rs'; Y='crates/slip_refactor/src/relocate/requalify/world.rs'; O='crates/slip_refactor/src/relocate/ownership.rs'; D='crates/slip_digest/src/decl_func.rs'
def m(*n): return 'matches!(std::env::var("MUT").as_deref(), Ok('+'|'.join(f'"{x}"' for x in n)+'))'
E=[
(F,'if !acc.barriers.contains(&barrier(BarrierKind::MacroExpansion)) {',f'if {m("macrobarrier")} || !acc.barriers.contains(&barrier(BarrierKind::MacroExpansion)) {{'),
(F,'                pinned.push(key);\n                if u.tu_local() {',f'                pinned.push(key);\n                if u.tu_local() && !{m("nolocal")} {{'),
(F,'        moving.extend(members.filter(|k| !stays(k)));',f'        if !{m("nosplitmember")} {{ moving.extend(members.filter(|k| !stays(k))); }}'),
(Y,'if !files.expansion_file(sm, decl.loc()).is_some_and(read_only) {',f'if !files.expansion_file(sm, decl.loc()).is_some_and(|f| read_only(f) || {m("ownedignored")}) {{'),
(Y,'if !matches!(kind(d), DeclKind::Using | DeclKind::UsingShadow | DeclKind::NamespaceAlias) {',f'if !(matches!(kind(d), DeclKind::Using | DeclKind::UsingShadow) || matches!(kind(d), DeclKind::NamespaceAlias) && !{m("noalias")}) {{'),
(Y,'            if decl.name() != name\n                || no_unit(ast, other)',f'            if decl.name() != name\n                || ({m("firstdecl")} && other != d)\n                || no_unit(ast, other)'),
(R,"&k) {\n            stayed = true;\n            continue;",f"&k) {{\n            stayed = !{m('nostayedflag')};\n            continue;"),
(O,'let c_linkage_of_dependency = ast.language_linkage(e)',f'let c_linkage_of_dependency = !{m("nostay622","no622")} && ast.language_linkage(e)'),
(D,'if homes.iter().any(|&h| h != 0) {',f'if !{m("no622")} && homes.iter().any(|&h| h != 0) {{'),
]
for p,a,b in E:
    s=open(W+p).read(); assert s.count(a)==1,(p,s.count(a),a); open(W+p,'w').write(s.replace(a,b))
print('ok',len(E))
