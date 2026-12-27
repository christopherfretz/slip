import subprocess,re,os
W='$BUILD/wt/784/'; T=W+'crates/slip_digest/src/types.rs'; B=W+'crates/slip_digest/src/tree$BUILD.rs'; K=W+'crates/slip_digest/src/walk.rs'
R={p:open(p).read() for p in(T,B,K)}
old=lambda p:subprocess.run(['git','show','fa20bb3f22:'+p[len(W):]],cwd=W,capture_output=True,text=True,check=True).stdout
M={
 'M1 the placeholder without its template':{T:R[T].replace('                self.write_template_name(s, name);\n                // The placeholder of a templated','                let _ = name;\n                // The placeholder of a templated')},
 'M2 the guard is back':{K:old(K),B:old(B)},
 'M3 an error does not refuse the trees':{B:R[B].replace('.then_some(Cause::Error)\n}','.then_some(Cause::Error)\n        .filter(|_| false)\n}')},
}
log=open('$BUILD/784r/mut784.txt','w')
def say(*a): print(*a,file=log,flush=True)
try:
    for n,m in M.items():
        for p,t in m.items():
            assert t!=R[p],(n,p); open(p,'w').write(t)
        b=subprocess.run('. $ENV_FILE; CARGO_TARGET_DIR=$BUILD/target/784 bash $BUILD/heavy.sh cargo test --no-fail-fast -p slip_digest --test head_coverage --test tree_spine --test tree_spine_corpus --test equal --test indeterminate --test differ -- --test-threads 4',shell=True,cwd=W,capture_output=True,text=True,executable='/bin/bash')
        if n[:2]=='M2':
            c=subprocess.run('. $ENV_FILE; CARGO_TARGET_DIR=$BUILD/target/784 bash $BUILD/heavy.sh cargo test --no-fail-fast -p slip_cli --test migrate_run -- placeholder_parameters --test-threads 4',shell=True,cwd=W,capture_output=True,text=True,executable='/bin/bash')
            b.stdout+=c.stdout+c.stderr
        o=b.stdout+b.stderr; open(f'$BUILD/784r/mut-{n[:2]}.log','w').write(o)
        say('##',n,'rc',b.returncode,'binaries',len(re.findall(r'^test result',o,re.M)))
        for f in sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',o,re.M))): say('   killed by',f)
        for f in re.findall(r'^\d+ of \d+ .*fail.*',o,re.M)[:5]: say('  ',f[:200])
        if not re.search(r'^test result',o,re.M): say(o[-1500:])
        for p in m: open(p,'w').write(R[p])
finally:
    for p,t in R.items(): open(p,'w').write(t)
say('END')
