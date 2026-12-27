# g++-13 values (-O0 and -O2) of sources and images of the f2a/f2x matrix
import os,subprocess,json,concurrent.futures as cf,glob,collections
rows=[json.loads(l) for t in('f2a','f2x') for l in open(t+'.jsonl')]; T={}
for t in('f2a','f2x'):
    for l in open(t+'.jsonl'): d=json.loads(l); T[d['case'],d['std'],d['mode']]=(t,d)
def val(src,std,o):
    tus=[os.path.relpath(p,src) for p in glob.glob(src+'/*.cpp')]; exe=f'{src}/../v13{o}'
    r=subprocess.run(['nice','-n','10','g++-13','-w',o,'-std=c++'+std,'-I'+src,'-o',exe]+tus,cwd=src,capture_output=True,text=True)
    if r.returncode: return 'none'
    v=subprocess.run([exe]).returncode; os.unlink(exe); return v
def go(k):
    t,d=T[k]; w=f'$BUILD/622-scratch/p-{t}/{"-".join(k)}'
    b=[val(w+'/src',k[1],o) for o in('-O0','-O2')]; a=[val(w+'/img/src',k[1],o) for o in('-O0','-O2')] if d['after'] is not None else None
    return k,b,a
out=open('v13.jsonl','w'); n=lambda v:v if isinstance(v,int) else 'none'; C=collections.Counter()
with cf.ThreadPoolExecutor(6) as ex:
    for k,b,a in ex.map(go,list(T)):
        d=T[k][1]; out.write(json.dumps([k,b,a])+'\n')
        g=n(d['before']['gcc14']); ga=n(d['after']['gcc14']) if d['after'] else None
        if b[0]!=g or (a and a[0]!=ga): print('13/14 differ at O0',*k,b,a,g,ga,flush=True)
        C[k[2],k[1],'nothing' if a is None else 'right' if a==b else 'WRONG']+=1
        if a and a!=b: print('WRONG',*k,b,a,flush=True)
print(sorted(C.items())); print('ALLDONE')
