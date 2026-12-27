"""Mutants of the comparison of directives. Tree must be clean and no suite may run in it. mut.py [names...] -> out.txt"""
import subprocess,sys,re,os,time
T='$BUILD/wt/710'; O='$BUILD/710-scratch/mut'; D='crates/slip_digest/src/openers.rs'; W='crates/slip_digest/src/owned.rs'; J='crates/slip_cli/src/verify_job/openers.rs'; K='crates/slip_digest/src/walk.rs'
M={
 'no-trigraphs':(D,'for trigraphs in [false, true] {','for trigraphs in [false] {'),
 'end-of-list':(D,'out.changed |= before.next().is_some();','let _ = before.next();'),
 'written-include-changes':(D,'out.changed |= !(d.literal_include && written(d));','out.changed = true;'),
 'any-written-is-free':(D,'out.changed |= !(d.literal_include && written(d));','out.changed |= !written(d);'),
 'no-state-reads':(D,'if !defs.is_empty() || any && reads.iter().any(|r| r.state) {','let _ = any;\n        if !defs.is_empty() {'),
 'no-pop':(D,'out.extend(edited_of.get(&def.name).into_iter().flatten());',''),
 'no-computed':(D,'            read.insert(Id::Row(row), defs);','            let _ = row;'),
 'no-brought-names':(D,'if here || depth > 0 {','if here {'),
 'no-owned-directives':(D,'&& (event.file.is_some_and(&mut *owned)\n                    || names.iter().any(|name| said.contains(name)))','&& names.iter().any(|name| said.contains(name))'),
 'no-before-names':(D,'} else if changed && !names.is_empty() {','} else if false && !names.is_empty() {'),
 'reached-must':(D,'Asked::IfReached => outcome.is_none_or(|&before| *before == o.outcome),','Asked::IfReached => outcome.is_some_and(|&before| *before == o.outcome),'),
 'nth-ignored':(D,'        *times += 1;\n',''),
 'path-ignored':(D,'Outcome::Include(how, inc.rows[row as usize].file.map(paths))','Outcome::Include(how, None)'),
 'no-force':(K,'if force || w.rule_matched.get() || w.owned_state.turned.is_some() {','if force || w.rule_matched.get() {'),
 'failed-is-same':(J,'self.compare(asked).unwrap_or_else(|| vec![false; asked.len()])','self.compare(asked).unwrap_or_else(|| vec![true; asked.len()])'),
}
env=dict(os.environ); env['CARGO_TARGET_DIR']='$BUILD/target/710'
def sh(c,log,cwd=T):
    with open(log,'a') as f: return subprocess.run(['bash','-c',c],cwd=cwd,stdout=f,stderr=f,env=env).returncode
assert not subprocess.run(['git','status','--porcelain'],cwd=T,capture_output=True).stdout
for n in sys.argv[1:] or M:
    p,a,b=M[n]; f=f'{T}/{p}'; s=open(f).read(); assert s.count(a)==1,(n,s.count(a)); log=f'{O}/{n}.log'; open(log,'w').close()
    open(f,'w').write(s.replace(a,b))
    try:
        r=sh('nice -n 10 bash $BUILD/heavy.sh cargo test --no-fail-fast -p slip_digest --lib -p slip_cli --test verify -- --test-threads 3 openers wp710 directive',log)
        t=open(log).read(); fails=sorted(set(re.findall(r'^test (\S+) .*FAILED',t,re.M))); built='error: could not compile' not in t
        print(n,'NOT BUILT' if not built else 'KILLED' if fails else 'SURVIVED',len(fails),fails[:4],time.strftime('%T'),flush=True)
    finally: open(f,'w').write(s)
print('clean',not subprocess.run(['git','status','--porcelain'],cwd=T,capture_output=True).stdout)
