import subprocess,sys,re,os
W='$BUILD/625-scratch/c2/'; O='$BUILD/625-scratch/'
M='crates/slip_refactor/src/relocate/members.rs'; F='crates/slip_reduce/src/fold.rs'; R='crates/slip_refactor/src/relocate/requalify/mod.rs'; S='crates/slip_refactor/src/relocate/survey_owned_refs.rs'; X='crates/slip_refactor/src/relocate/mod.rs'
muts=[
('allpins',R,'let keys = if out.is_empty() { texts } else { out };','let mut keys = out; keys.extend(texts);'),
('noscope',R,'.is_none_or(|file| world.root_path(sm, file_cache, e) == Some(file.as_slice()))','.is_none_or(|_| world.root_path(sm, file_cache, e).is_some())'),
('enumonly',M,'if !matches!(ast.decls.get(d).kind(), DeclKind::UsingEnum | DeclKind::StaticAssert) {','if !matches!(ast.decls.get(d).kind(), DeclKind::UsingEnum) {'),
('assertonly',M,'if !matches!(ast.decls.get(d).kind(), DeclKind::UsingEnum | DeclKind::StaticAssert) {','if !matches!(ast.decls.get(d).kind(), DeclKind::StaticAssert) {'),
('nointroduced',M,'        introduced_units(ast, keys, m, &mut unnamed);\n','        let _ = introduced_units;\n'),
('noforeign',M,'        units.retain(|u| !u.of_using_enum() || u.key != key);','        let _ = (key, &units);'),
('introducedpins',F,'if u.introduced() || !stays(&key) {','if !stays(&key) {'),
('nobarrier',F,'                if own_text {\n','                if own_text && false {\n'),
('macrobarrier',F,'let own_text = !acc.barriers.contains(&barrier(BarrierKind::MacroExpansion))\n','let own_text = true\n'),
('keylessbarrier',F,'&& !acc.unkeyed.iter().any(|other| (other.lo, other.hi) == (u.lo, u.hi));','&& (acc.unkeyed.len() < usize::MAX);'),
('nolocal',F,'                    scoped_to_local.entry(key).or_insert_with(|| (u.key, file.clone()));\n                }\n            }\n        }\n    }\n    member_units.extend(pinned);','                    let _ = &scoped_to_local;\n                }\n            }\n        }\n    }\n    member_units.extend(pinned);'),
('nosplit',F,'if u.of_using_enum() && split_names.contains(&id) {','if u.of_using_enum() && split_names.len() == usize::MAX {'),
('nosplitmember',F,'        moving.extend(members.filter(|k| !stays(k)));','        let _ = (members, &moving);'),
('collision',F,'for u in op.acc.unnamed.iter().filter(|u| !u.of_using_enum()) {\n                let id','for u in op.acc.unnamed.iter() {\n                let id'),
('obstacle',F,'for u in acc.unnamed.iter().filter(|u| !u.of_using_enum()) {\n        obstacle','for u in acc.unnamed.iter() {\n        obstacle'),
('refsungated',S,'units.retain(|key| written.contains(key));','let _ = written;'),
('refsnoname',S,'if unit != decl && ast.decls.get(unit).kind() == DeclKind::UsingEnum {','if unit != decl && unit == decl {'),
('nowritten2',X,'            written_units.extend(unnamed.map(|u| u.unit_id(&file)));','            let _ = unnamed;'),
('writtenintro',X,'opening.unnamed.iter().filter(|u| !u.introduced());','opening.unnamed.iter();'),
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
    log=O+'m2-'+name+'.log'; open(log,'w').close()
    try:
        open(W+p,'w').write(s.replace(a,b))
        r=sh('$BUILD/heavy.sh cargo test -p slip_refactor --test relocate_survey --test relocate_render --no-run',log)
        r|=sh('$BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run',log)
        if r: print(name,'BUILD FAILED',flush=True); continue
        t=open(log).read()
        e={k:re.findall(r'\(($BUILD/target/625t/debug/deps/'+k+r'-[0-9a-f]+)\)',t)[-1] for k in ['relocate_survey','relocate_render','migrate_run']}
        sh('cd crates/slip_refactor; '+e['relocate_survey']+' --test-threads 4; '+e['relocate_render']+' --test-threads 4 own_g stay_ keep_ wp228 using_enum; cd ../slip_cli; '+e['migrate_run']+' --test-threads 6 wp625_text wp625_a_frozen wp580 wp569_a_us wp569_limits',log)
    finally: open(W+p,'w').write(s)
    t=open(log).read()
    f=re.findall(r'^test (\S+) \.\.\. FAILED',t,re.M); n=re.findall(r'^test result.*',t,re.M)
    print(name,'KILLED by' if f else 'SURVIVES',len(f),' '.join(x.split('::')[-1] for x in f[:9]),'| runs',len(n),flush=True)
print('done',flush=True)
