"""Mutants of WP-622, each run against its named tests. Needs a committed or saved tree: every file is written back."""
import subprocess,sys,re
W='$BUILD/wt/622/'; O='$BUILD/622-scratch/'
F='crates/slip_digest/src/decl_func.rs'; X='crates/slip_digest/src/expr_init.rs'; U='crates/slip_digest/src/rule_use.rs'; D='crates/slip_digest/src/demand.rs'; T='crates/slip_digest/src/tree$BUILD.rs'
P='crates/slip_refactor/src/relocate/ownership.rs'; C='crates/slip_cli/src/declare.rs'
muts=[
('noplanner',P,'let c_linkage_of_dependency = ast.language_linkage(e)','let c_linkage_of_dependency = std::hint::black_box(false) && ast.language_linkage(e)'),
('nohomes',F,'if homes.iter().any(|&h| h != 0) {','if homes.iter().any(|&h| h == u64::MAX) {'),
('homesblock',F,'let home = w.entity(w.ast.enclosing_namespace_by_ctx(d));','let home = w.enclosing_namespace(d).map_or(w.ast.tu, |n| w.entity(n));'),
('countblock',U,'let mut at = Some(w.ast.enclosing_namespace_by_ctx(d)).filter(|&ns| ns != w.ast.tu);','let mut at = w.enclosing_namespace(d);'),
('countdep',U,'        if !w.in_owned_file(d) {\n            continue;\n        }\n        let mut home','        let mut home'),
('countfirst',U,'        homes.insert(home);\n    }\n    if let Some(c)','        homes.insert(home);\n        break;\n    }\n    if let Some(c)'),
('unfit',U,'Parent::Root | Parent::CLinkage => true,\n        Parent::Builtin','Parent::Root => true,\n        Parent::CLinkage | Parent::Builtin'),
('nocover',C,'            Parent::CLinkage if at_id == id => None,\n',''),
('nodefault',X,'    if written == Some(used) {\n        return;','    if written == Some(used) || written.is_some() || written.is_none() {\n        return;'),
('alwaysdefault',X,'    if hashed.cause.is_none()\n        && written.is_some_and','    if hashed.cause.is_some()\n        && written.is_some_and'),
('nonumber',D,'for x in crate::decl_func::unwritten_defaults(w, e) {','for x in crate::decl_func::unwritten_defaults(w, e).into_iter().take(0) {'),
('treehomes',T,'        crate::decl_func::linkage_homes(self.w, s, e);\n',''),
('notree',T,'                crate::expr_init::other_default(self.w, &mut s, e);\n',''),
]
def sh(c,log):
    with open(log,'a') as f: return subprocess.run(['bash','-c','. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/622; cd '+W+'; '+c],stdout=f,stderr=f).returncode
want=sys.argv[1:]
for name,p,a,b in muts:
    if want and name not in want: continue
    s=open(W+p).read()
    if s.count(a)!=1: print(name,'NO MATCH',s.count(a),flush=True); continue
    log=O+'mut-'+name+'.log'; open(log,'w').close()
    try:
        open(W+p,'w').write(s.replace(a,b))
        r=sh('bash $BUILD/heavy.sh cargo test -p slip_digest --lib --test rules --test differ --test equal --test tree_spine_corpus --test tree_spine --no-run',log)
        r|=sh('bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --test verify --test verify_wrong_images --test declare --no-run',log)
        if r: print(name,'BUILD FAILED',re.findall(r'^error.*',open(log).read(),re.M)[:3],flush=True); continue
        t=open(log).read()
        e=lambda k: re.findall(r'\(($BUILD/target/622/debug/deps/'+k+r'-[0-9a-f]+)\)',t)[-1]
        j=' --test-threads 6 '
        sh('cd crates/slip_digest; '+e('slip_digest')+j+'; '+e('rules')+j+'; '+e('differ')+j+'; '+e('equal')+j+'; '+e('tree_spine_corpus')+j+' attribution; '+e('tree_spine')+j+' a_tree_tells; cd ../slip_cli; '+e('verify')+j+'wp622; '+e('verify_wrong_images')+j+'wp622 unobserved_c; '+e('declare')+j+'c_linkage; '+e('migrate_run')+j+'wp622 wp463 wp567_c wp571_a',log)
    finally: open(W+p,'w').write(s)
    t=open(log).read()
    f=re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M); n=re.findall(r'^test result.*',t,re.M)
    print(name,'KILLED by' if f else 'SURVIVES',len(f),' '.join(x.split('::')[-1] for x in f),'| runs',len(n),flush=True)
print('done',flush=True)
