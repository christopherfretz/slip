import subprocess,os,sys,re
W='$BUILD/wt/622t/'; D='crates/slip_digest/src/'
FR='''    let place = |w: &Walk<'_>, d: DeclId| {
        let d = if w.ast.decls.get(d).misc().friend() == slip_kiln::kiln::ast::decl::FriendKind::None { d } else { w.ast.first(d) };
'''
M={
 'friend-in-c_homes':[(D+'c_homes.rs',"    let place = |w: &Walk<'_>, d: DeclId| {\n",FR)],
 'friend-in-unit':[(D+'decl_func.rs',"            let home = w.entity(w.ast.enclosing_namespace_by_ctx(d));","            let d2 = if w.ast.decls.get(d).misc().friend() == slip_kiln::kiln::ast::decl::FriendKind::None { d } else { w.ast.first(d) };\n            let home = w.entity(w.ast.enclosing_namespace_by_ctx(d2));")],
 'innermost-only':[(D+'c_homes.rs',"    let mapped = if h.mapped { key(w, ns, true) } else { None };","    let outer = w.ast.decls.get(ns).ctx().is_some_and(|c| w.entity(c) != w.entity(w.ast.tu));\n    let mapped = if h.mapped && !outer { key(w, ns, true) } else { None };")],
 'local-extern-guard':[(D+'expr_init.rs',"    if !w.is_local_extern(function) && crate::decl_func::instantiated_decl(w, function) {","    if crate::decl_func::instantiated_decl(w, function) {")],
 'holder':[(D+'expr_init.rs',"    w.unit.local.holder = Some(function);\n    crate::local::start_own_default","    crate::local::start_own_default")],
 'absorb':[(D+'expr_init.rs',"s.uv(OTHER_DEFAULT).absorb(hashed.cause).digest(","s.uv(OTHER_DEFAULT).digest(")],
 'start':[(D+'expr_init.rs',"    crate::local::start_own_default(w, function, init);\n","")],
 'own-local-extern':[(D+'decl_func.rs',"    for &(d, home) in homes.iter().filter(|&&(d, _)| !w.is_local_extern(d)) {","    for &(d, home) in homes {")],
 'planner-c-linkage':[('crates/slip_refactor/src/relocate/ownership.rs',"        let c_linkage_of_dependency = ast.language_linkage(e) == LanguageLinkage::C\n            && !keys.owned(e)","        let _ = LanguageLinkage::C;\n        let c_linkage_of_dependency = !keys.owned(e)")],
 'default-home':[(D+'decl_func.rs',"        s.uv(home).uv(u64::from(index)).bool(other);","        let _ = home;\n        s.uv(u64::from(index)).bool(other);")],
 'default-index':[(D+'decl_func.rs',"        s.uv(home).uv(u64::from(index)).bool(other);","        s.uv(home).bool(other);")],
}
T0=[['test','--no-fail-fast','-p','slip_cli','--test','relocate_render_verify','--test','migrate_run','--','wp622','rq_','c_linkage'],['test','--no-fail-fast','-p','slip_refactor']]
T1=[['test','--no-fail-fast','-p','slip_digest','--lib','--test','differ','--test','equal','--test','indeterminate','--test','tree_spine'],['test','--no-fail-fast','-p','slip_cli','--test','verify','--','wp622']]
os.makedirs('$BUILD/622-scratch/mut2t',exist_ok=True)
for n in (sys.argv[1:] or M):
    if os.path.exists('$BUILD/locks/drain'): print('drain'); break
    old=[]
    for f,a,b in M[n]:
        s=open(W+f).read(); assert s.count(a)==1,(n,f,s.count(a)); old.append((f,s)); open(W+f,'w').write(s.replace(a,b))
    try:
        failed=[]; rc=[]
        for i,t in enumerate(T0 if n.startswith('planner') else T1):
            L=f'$BUILD/622-scratch/mut2t/{n}-{i}.log'; subprocess.run(['bash','$BUILD/622-scratch/runt.sh',L]+t); x=open(L).read()
            failed+=re.findall(r'^test (\S+) \.\.\. FAILED',x,re.M); rc+=re.findall(r'^END (\d+)',x,re.M)
            if re.search(r'^error(\[|: could not)',x,re.M): failed.append('BUILD')
            if failed: break
    finally:
        for f,s in old: open(W+f,'w').write(s)
    print(n,rc,failed[:6],flush=True)
print('DONE')
