import subprocess,sys,re,os
W='$BUILD/625-scratch/c2/'; O='$BUILD/625-scratch/'
M='crates/slip_refactor/src/relocate/members.rs'; F='crates/slip_reduce/src/fold.rs'; R='crates/slip_refactor/src/relocate/requalify/mod.rs'; S='crates/slip_refactor/src/relocate/survey_owned_refs.rs'; X='crates/slip_refactor/src/relocate/mod.rs'
Y='crates/slip_refactor/src/relocate/requalify/world.rs'
muts=[
('noclause',R,'if world.side(e) == Side::S && world.only_read_only(keys, file_cache, e, &k) {','if world.side(e) == Side::Out && world.only_read_only(keys, file_cache, e, &k) {'),
('clinkback',Y,'if !matches!(kind(d), DeclKind::Using | DeclKind::UsingShadow | DeclKind::NamespaceAlias) {','if !matches!(kind(d), DeclKind::Using | DeclKind::UsingShadow | DeclKind::NamespaceAlias | DeclKind::Function | DeclKind::Var) {'),
('targetc',Y,'== LanguageLinkage::C);\n            if names_c','== LanguageLinkage::C) && name != name;\n            if names_c'),
('ownedignored',Y,'if names_c || !files.expansion_file(sm, decl.loc()).is_some_and(read_only) {','if names_c || !files.expansion_file(sm, decl.loc()).is_some_and(|f| read_only(f) || true) {'),
('definingfile',Y,'!files.expansion_file(sm, decl.loc()).is_some_and(read_only)','!files.expansion_file(sm, sm.spelling_loc(decl.loc())).is_some_and(read_only)'),
('nostayedflag',R,"&k) {\n            stayed = true;\n            continue;","&k) {\n            continue;"),
('enumcounts',Y,'                || no_unit(ast, other)\n',''),
('noalias',Y,'DeclKind::Using | DeclKind::UsingShadow | DeclKind::NamespaceAlias) {','DeclKind::Using | DeclKind::UsingShadow) {'),
('firstdecl',Y,'        for other in ast.decls.ids() {\n            let decl = ast.decls.get(other);\n            if decl.name() != name','        for other in [d] {\n            let decl = ast.decls.get(other);\n            if decl.name() != name'),
]
import json
def sh(c,log):
    with open(log,'a') as f: return subprocess.run(['bash','-c','. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/625t; cd '+W+'; '+c],stdout=f,stderr=f).returncode
want=sys.argv[1:]
for name,p,a,b in muts:
    if want and name not in want: continue
    if a is None: continue
    s=open(W+p).read()
    if s.count(a)!=1: print(name,'NO MATCH',s.count(a),flush=True); continue
    log=O+'m3-'+name+'.log'; open(log,'w').close()
    try:
        open(W+p,'w').write(s.replace(a,b))
        r=sh('bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run',log)
        if r: print(name,'BUILD FAILED',flush=True); continue
        t=open(log).read()
        e={k:re.findall(r'\(($BUILD/target/625t/debug/deps/'+k+r'-[0-9a-f]+)\)',t)[-1] for k in ['migrate_run']}
        sh('cd crates/slip_cli; '+e['migrate_run']+' --test-threads 6 wp625_read_only wp580_ wp378',log)
    finally: open(W+p,'w').write(s)
    t=open(log).read()
    f=re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M); n=re.findall(r'^test result.*',t,re.M)
    print(name,'KILLED by' if f else 'SURVIVES',len(f),' '.join(x.split('::')[-1] for x in f[:9]),'| runs',len(n),flush=True)
print('done',flush=True)
