import json,subprocess,os,sys,concurrent.futures as F
R='$BUILD/corpus13gp/llvm'; I='$BUILD/765-scratch/iml'; O='$BUILD/765-scratch/clr'
d=json.load(open('$BUILD/755-scratch/db13gp-closure-all.json'))
def one(j):
    n,side=j; e=d[n]; out=f'{O}/{side}/{n}.s'
    if os.path.exists(out): return (n,side,0,'')
    a=[];sk=0
    for w in e['arguments']:
        if sk: sk=0; continue
        if w=='-o': sk=1; continue
        if w=='-fno-rtti' or w=='-c' or w.startswith('--gcc-install-dir='): continue
        a.append(w)
    a+=['-S','-w','-o',out+'.tmp']; cwd=e['directory']
    if side=='i': a=[w.replace(R,I) for w in a]; cwd=cwd.replace(R,I)
    if not os.path.isdir(cwd): cwd=I if side=='i' else R
    p=subprocess.run(a,cwd=cwd,capture_output=True,text=True,env={'PATH':os.environ['PATH'],'LC_ALL':'C','SOURCE_DATE_EPOCH':'0'})
    if p.returncode==0 and not os.path.exists(out+'.tmp'): return (n,side,'no text',e['file'])
    if p.returncode==0: os.rename(out+'.tmp',out)
    return (n,side,p.returncode,p.stderr[:200])
bad=0
with F.ThreadPoolExecutor(8) as x:
    for r in x.map(one,[(n,s) for n in range(len(d)) for s in 'si']):
        if r[2]: bad+=1; print(r,flush=True)
print('CLDONE bad',bad,len(d),flush=True)
