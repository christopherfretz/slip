import re,glob,os,subprocess,sys,concurrent.futures as cf
W='$BUILD/wt/574'; L='/tmp/full574'; os.makedirs(L,exist_ok=True)
log=open(sys.argv[1]).read(); jobs=[]
for m in re.finditer(r'Executable (unittests )?(\S+) \((\S+)\)',log):
    src,b=m[2],m[3]; name=re.sub(r'-[0-9a-f]+$','',os.path.basename(b))
    d=open(b+'.d').read()
    c=set(re.findall(r'(crates/\w+|xtask)/'+re.escape(src)+r'\b',d)) 
    assert len(c)==1,(b,c)
    jobs.append((c.pop(),name,b))
want=sys.argv[2:]
jobs=[j for j in jobs if not want or any(j[0].endswith(w) for w in want)]
def run(j):
    c,n,b=j; p=f'{L}/{c.replace("/","_")}__{os.path.basename(b)}.log'
    pkg='xtask' if c=='xtask' else c.split('/')[1]
    env=dict(os.environ,CARGO_MANIFEST_DIR=f'{W}/{c}',CARGO_PKG_NAME=pkg,CARGO=subprocess.check_output(['rustup','which','cargo'],text=True).strip())
    if n=='ci_toolchain': env.pop('KILN_LLVM_DIR',None)
    with open(p,'w') as f: r=subprocess.run([b],cwd=f'{W}/{c}',stdout=f,stderr=subprocess.STDOUT,env=env).returncode
    t=open(p,errors='replace').read(); s=re.findall(r'test result: .*',t)
    print(('ok  ' if r==0 else 'FAIL'),c,n,(s or ['no result'])[-1][:110],flush=True)
    return r
with cf.ThreadPoolExecutor(2) as ex: rs=list(ex.map(run,jobs))
print('done',len(jobs),'failed',sum(1 for r in rs if r))
