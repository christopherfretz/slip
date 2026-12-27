# mut3.py <tree> <runner> <logdir> <names>: digest mutants, each on the tests `differ` and `equal` of <tree>
import sys,re,subprocess,os
W,RUN,LD=sys.argv[1]+'/',sys.argv[2],sys.argv[3]; D='crates/slip_digest/src/'
M={
 'other-not-written':(D+'expr_init.rs',"    s.uv(OTHER_DEFAULT).absorb(hashed.cause).digest(&hashed.digest);","    let _ = (OTHER_DEFAULT, &hashed);"),
 'equal-default-written':(D+'expr_init.rs',"    if written.is_some_and(|x| default_digest(w, entity, x).digest == hashed.digest) {\n        return;\n    }\n",""),
 'default-index':(D+'decl_func.rs',"        s.uv(home).uv(u64::from(index)).bool(other);","        s.uv(home).bool(other);"),
}
os.makedirs(LD,exist_ok=True)
def run(n):
    L=f'{LD}/{n}.log'
    subprocess.run(['bash',RUN,L,'test','--no-fail-fast','-p','slip_digest','--lib','--test','differ','--test','equal']); x=open(L).read()
    red=re.findall(r'^((?:equal|differ)/_/[^:\s]+):',x,re.M); red=[r for r in red]
    print(n,re.findall(r'^END (\d+)',x,re.M),re.findall(r'^test (\S+) \.\.\. FAILED',x,re.M),red[:12],'BUILD' if re.search(r'^error(\[|: could not)',x,re.M) else '',flush=True)
run('baseline')
for n in sys.argv[4:]:
    f,a,b=M[n]; s=open(W+f).read(); assert s.count(a)==1,n
    try: open(W+f,'w').write(s.replace(a,b)); run(n)
    finally: open(W+f,'w').write(s)
print('DONE')
