"""st782.py OLD NEW OUT: a store left by one binary, continued by the other, in both directions; the end must be that of the second binary in a fresh store"""
import sys,os,json,shutil,subprocess as sp
sys.argv0=sys.argv; sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__)))
import g,importlib
from concurrent.futures import ThreadPoolExecutor
progs={}
import sa; progs.update({k:v for k,v in g.P.items()})
import opr; progs.update({k:v for k,v in g.P.items()})
NAMES=['right-pointer','right-pointer-none','right-sizer-twice','right-two-texts','right-same-text','right-owned','friend-type','wrong-effect','wrong-effect-pick','wrong-effect-sizeof','wrong-one-of-two','right-defonly-wrong-effect','wrong-op-value','wrong-op-type']
A,B,OUT=sys.argv[1:4]
env=dict(os.environ,SLIP_HARNESS='1'); [env.pop(k,None) for k in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','TM_JOBSERVER_FIFO')]
MODE={'eng':['--judged-control','--judge-rounds','40'],'lad':['--site-ladders'],'ord':['--judge-rounds','3']}
def run(b,d,s,std,mode,store,out):
    p,q=f'{out}.patch',f'{out}.json'
    for f in(p,q):
        if os.path.exists(f): os.remove(f)
    x=sp.run(['nice',b,'migrate','run','--from','legacy','--to','acme','-j','2','--db',d+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',store,'--summary',q,'--relative-to',s,'--patch',p,*MODE[mode]],cwd=d,env=env,capture_output=True,text=True)
    open(out+'.out','w').write(x.stdout+x.stderr)
    j=json.load(open(q)) if os.path.exists(q) else {}
    rows=[]
    def f(o):
        if isinstance(o,dict):
            if 'reason' in o: rows.append(json.dumps({k:o[k] for k in o if k in('reason','kind','file','name','key')},sort_keys=True))
            for v in o.values(): f(v)
        elif isinstance(o,list): [f(v) for v in o]
    f(j)
    line=[l for l in x.stdout.splitlines() if l.startswith(('template lookups','world:'))]
    return (x.returncode,j.get('stop_reason'),sorted(rows),line,open(p,'rb').read() if os.path.exists(p) else None)
def job(j):
    n,std,mode=j; d=f'{OUT}/{n}-{std}-{mode}'; shutil.rmtree(d,ignore_errors=True); s=d+'/s'; F=progs[n]['files']; g.write(s,F)
    json.dump([dict(directory=s,file=f'{s}/{p}',arguments=['clang++-19','-std=c++'+std,'-I'+s,'-c',f'{s}/{p}']) for p in F if p.endswith('.cpp')],open(d+'/cdb.json','w'))
    fa=run(A,d,s,std,mode,d+'/fa',d+'/ofa'); fb=run(B,d,s,std,mode,d+'/fb',d+'/ofb')
    a=run(A,d,s,std,mode,d+'/ab',d+'/ab1'); ab=run(B,d,s,std,mode,d+'/ab',d+'/ab2')
    b=run(B,d,s,std,mode,d+'/ba',d+'/ba1'); ba=run(A,d,s,std,mode,d+'/ba',d+'/ba2')
    ok=ab==fb and ba==fa and a==fa and b==fb
    for x in('fa','fb','ab','ba'):
        if ok: shutil.rmtree(d+'/'+x,ignore_errors=True)
    return f"{'same' if ok else 'DIFFERENT'} {n} {std} {mode}: old {fa[1]} patch {len(fa[4] or b'')}, new {fb[1]} patch {len(fb[4] or b'')}; old->new {ab[1]} {ab==fb}, new->old {ba[1]} {ba==fa}"
if __name__=='__main__':
    J=[(n,s,m) for n in NAMES for s in('17','20','23') for m in MODE]
    with ThreadPoolExecutor(4) as ex:
        for o in ex.map(job,J): print(o,flush=True)
    print('STORE done')
