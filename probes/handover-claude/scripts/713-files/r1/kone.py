import json,subprocess,os,sys
R='$BUILD/corpus13gp/llvm'; I='$BUILD/765-scratch/iml'; O='$BUILD/765-scratch/cl'
d=json.load(open('$BUILD/755-scratch/db13gp-closure-all.json'))
def one(j):
    n,side=j; e=d[n]; out=f'{O}/k{side}/{n}.txt'
    if os.path.exists(out): return (n,side,0,'')
    a=[];sk=0
    for w in e['arguments'][1:]:
        if sk: sk=0; continue
        if w=='-o': sk=1; continue
        if w=='-c' or w.startswith('-W'): continue
        a.append('-O0' if w=='-O3' else w)
    ll=f'{O}/k{side}/{n}.ll'
    a=[f'{O}/kiln-bin']+(['-x','c++'] if not e['file'].endswith('.c') else [])+a+['-S','-emit-llvm','-w','-o',ll]; cwd=e['directory']
    if side=='i': a=[w.replace(R,I) for w in a]; cwd=cwd.replace(R,I)
    if not os.path.isdir(cwd): cwd=I if side=='i' else R
    p=subprocess.run(a,cwd=cwd,capture_output=True,text=True)
    if not os.path.exists(ll): return (n,side,p.returncode,p.stderr[:400])
    import re
    names=set(re.findall(r'@"?([\w.$]+)',open(ll,errors='replace').read())); os.remove(ll)
    open(out,'w').write('\n'.join(sorted(names)))
    return (n,side,0,p.stderr[:100])
if __name__=='__main__':
    import concurrent.futures as F
    os.makedirs(O+'/ks',exist_ok=True); os.makedirs(O+'/ki',exist_ok=True)
    N=[int(x) for x in sys.argv[2:]] or [n for n in range(len(d)) if d[n]['file'].endswith('.cpp')]
    with F.ThreadPoolExecutor(int(sys.argv[1])) as x:
        for r in x.map(one,[(n,s) for n in N for s in 'si']):
            if r[2] or r[3]: print(r,flush=True)
    print('KDONE',len(N))
