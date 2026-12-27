"""Runs programs through `slip migrate run legacy -> acme`; builds and runs the image before and after with clang++-19 and g++-14."""
import json,os,pathlib,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
W=pathlib.Path('$BUILD/577-scratch/r')
def one(BIN,name,files,mode,std,extra=(),ro=(),policy=None):
    """files: {path: text}. Paths under dep/ are read-only."""
    d=W/f'{name}-{pathlib.Path(BIN).name}-{mode}-{std}'
    if d.exists(): shutil.rmtree(d)
    s=d/'src'; s.mkdir(parents=True)
    for f,t in files.items(): (s/f).parent.mkdir(parents=True,exist_ok=True); (s/f).write_text(t)
    cpp=sorted(f for f in files if f.endswith('.cpp') and not f.startswith('dep/'))
    dcpp=sorted(f for f in files if f.endswith('.cpp'))
    (s/'compile_commands.json').write_text(json.dumps([{"directory":str(s),"file":str(s/f),"arguments":["/usr/bin/clang++-19",f"-std=c++{std}",f"-I{s}",f"-I{s}/dep","-c",str(s/f)]} for f in cpp]))
    c=[BIN,'migrate','run','--from','legacy','--to','acme','-j','1','--db',s/'compile_commands.json','--owned',s,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--rounds-dir',d/'rd','--relative-to',s]
    if any(f.startswith('dep/') for f in files): c+=['--readonly',s/'dep']
    if policy: (d/'pol').write_text(policy); c+=['--policy',d/'pol']
    c+={'ord':[],'lad':['--site-ladders','--judge-rounds','10'],'eng':['--judged-control','--judge-rounds','40']}[mode]+list(extra)
    p=subprocess.run(['nice','-n','10']+[str(x) for x in c],capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'),timeout=600)
    Z=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}
    z=Z.get('stayer_census') or {}
    o=[]
    for x,post in((s,0),(d/'im',1)):
        if post:
            t=(d/'p').read_text() if (d/'p').exists() else ''
            if not t: o.append('unpublished'); continue
            shutil.copytree(s,x); subprocess.run(['patch','-p0','-s','-d',str(x)],input=t,text=True)
        for cc in('clang++-19','g++-14'):
            q=subprocess.run([cc,f'-std=c++{std}','-w',f'-I{x}',f'-I{x}/dep',*[str(x/f) for f in dcpp],'-o',str(d/'x')],capture_output=True,text=True)
            if q.returncode: (d/f'{cc}-{post}.err').write_text(q.stderr)
            o.append('REJ' if q.returncode else subprocess.run([str(d/'x')]).returncode)
    e=[l for l in p.stderr.splitlines() if 'internal' in l or 'error' in l]
    r=dict(name=name,mode=mode,std=std,exit=p.returncode,stop=Z.get('stop_reason'),movers=z.get('movers'),stayers=z.get('stayers'),why=z.get('by_rule'),vals=o,err=(e[-1][:200] if e else ''),dir=str(d))
    r['image']='' if not (d/'im').exists() else ''.join(f'--- {f}\n'+(d/'im'/f).read_text() for f in files)
    a=[v for v in o[:2] if v!='REJ']; b=o[2:]
    r['flag']='WRONG' if b and b!=['unpublished'] and any(x!='REJ' and x!=y for x,y in zip(o[:2],b)) else ('STOP' if p.returncode==3 else 'ok')
    return r
def run(BIN,progs,modes=('ord','lad'),stds=('17','20','23'),show=False,n=int(os.environ.get('GO_N','4'))):
    J=[(k,v,m,s) for k,v in progs.items() for m in modes for s in stds]
    def f(j):
        k,v,m,s=j; v=dict(v); kw={}
        for o in('policy','extra'):
            if o in v: kw[o]=v.pop(o)
        lo=v.pop('min',17)
        if int(s)<lo: return None
        return one(BIN,k,v,m,s,**kw)
    R=[]
    with ThreadPoolExecutor(n) as x:
        for r in x.map(f,J):
            if r is None: continue
            R.append(r)
            print(r['flag'],r['name'],r['mode'],r['std'],'exit',r['exit'],r['stop'],'m/s',r['movers'],r['stayers'],r['why'] or '',r['vals'],r['err'],flush=True)
            if show and r['std']==stds[-1] and r['mode']==modes[0]: print(r['image'])
    return R
