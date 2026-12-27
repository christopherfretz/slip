#!/usr/bin/env python3
"""p622.py -b bin -t tag [-s 17,20,23] [-m ordinary,ladders,judged] [-j 6] case-glob...
One JSON line per run to $BUILD/622-scratch/<tag>.jsonl; three compilers, before and after, verbatim first error."""
import sys,os,json,subprocess,shutil,argparse,fnmatch,concurrent.futures as cf
sys.dont_write_bytecode=True
H=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H)
if os.environ.get("CASES"): CASES=__import__(os.environ["CASES"]).CASES
else: raise SystemExit("CASES")
if os.environ.get('TWIN'):  # the same programs with C++ linkage; block forms are left out
    CASES={k:dict(v,files={f:t.replace('extern "C" ','') for f,t in v['files'].items()}) for k,v in CASES.items() if not any('extern "C" {' in t or 'extern "C"{' in t for t in v['files'].values())}
ap=argparse.ArgumentParser(); ap.add_argument('-b',required=True); ap.add_argument('-t',required=True); ap.add_argument('-s'); ap.add_argument('-m',default='ordinary,ladders')
ap.add_argument('-j',type=int,default=5); ap.add_argument('case',nargs='*'); a=ap.parse_args()
MODE={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','10'],'judged':['--judged-control']}
CC=[('clang19','clang++-19'),('gcc14','g++-14'),('gcc16','$BUILD/gcc16/g++-16')]
if os.environ.get('GCC13'): CC.append(('gcc13','g++-13'))
S='$BUILD/622-scratch'
def value(src,tus,std):
    out={}
    for n,cc in CC:
        exe=f'{src}/../prog-{n}'
        r=subprocess.run([cc,'-std=c++'+std,'-I'+src,'-o',exe]+[src+'/'+t for t in tus],capture_output=True,text=True)
        if r.returncode:
            L=[l for l in r.stderr.splitlines() if 'error:' in l or 'undefined reference' in l or 'undefined symbol' in l]
            out[n]='NO: '+(L or ['?'])[0].replace(os.path.realpath(src)+'/','').replace(src+'/','')
        else: out[n]=subprocess.run([exe]).returncode
        w=[l for l in r.stderr.splitlines() if 'never defined' in l or 'undefined-inline' in l]
        if w: out[n+'_warn']=w[0].replace(src+'/','')
    return out
def run(name,std,mode):
    c=CASES[name]; w=f'{S}/p-{a.t}/{name}-{std}-{mode}'
    if os.path.exists(w): shutil.rmtree(w)
    src=w+'/src'
    for f,t in c['files'].items():
        os.makedirs(os.path.dirname(f'{src}/{f}'),exist_ok=True); open(f'{src}/{f}','w').write(t)
    os.makedirs(src+'/dep',exist_ok=True)
    tus=[f for f in c['files'] if f.endswith('.cpp')]
    json.dump([{'directory':src,'file':f'{src}/{t}','arguments':['clang++-19','-std=c++'+std,'-I'+src,'-c',f'{src}/{t}']} for t in tus],open(w+'/compile_commands.json','w'))
    d=dict(case=name,std=std,mode=mode,before=value(src,tus,std)); pol=[]
    if c.get('policy'): open(w+'/policy','w').write(c['policy']); pol=['--policy',w+'/policy']
    cmd=[a.b,'migrate','run','--from',c.get('frm','legacy'),'--to',c.get('to','acme'),'-j','1','--db',w+'/compile_commands.json','--owned',src,'--readonly',src+'/dep','--store',w+'/store','--summary',w+'/s.json','--relative-to',src,'--patch',w+'/p.patch','--vfs',w+'/v.json','--declared',w+'/d.decl','--closed-world']+pol+MODE[mode]+c.get('opts',[])
    r=subprocess.run(cmd,capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1')); L=r.stdout+r.stderr
    open(w+'/log','w').write(' '.join(cmd)+'\n'+L)
    try: s=json.load(open(w+'/s.json'))
    except Exception: s={}
    patch=open(w+'/p.patch').read() if os.path.exists(w+'/p.patch') else ''
    d.update(exit=r.returncode,stop=s.get('stop_reason'),err=[l for l in L.splitlines() if 'error:' in l.lower() or 'unit_unknown' in l][:2],
      pins=[x.get('pins_added') for x in s.get('rounds',[])],sites=[x.get('sites_by_reason') for x in s.get('rounds',[])][:1],refutations=s.get('refutations'),not_accepted=s.get('not_accepted'),
      frozen=[(f.get('cause'),f.get('first_failed_round')) for f in s.get('frozen_observers') or []],after=None,verdict=None)
    if patch.strip():
        shutil.copytree(src,w+'/img/src',symlinks=True); p=subprocess.run(['patch','-s','-p0','-d',w+'/img/src','-i',w+'/p.patch'],capture_output=True,text=True)
        d['after']=value(w+'/img/src',tus,std) if p.returncode==0 else {'patch':p.stdout[:80]}
        q=subprocess.run([a.b,'parse','--db',w+'/compile_commands.json','--store',w+'/vst','--owned',src,'--readonly',src+'/dep','-j','1'],capture_output=True,text=True)
        pl=next((l[5:] for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
        subprocess.run([a.b,'verify','--plan',pl,'--store',w+'/vst','--declared',w+'/d.decl','--root',src,'--post',w+'/img/src','-j','1','--findings','20','--report',w+'/r.json'],capture_output=True,text=True)
        try:
            R=json.load(open(w+'/r.json')); d['verdict']=R['verdict']; d['stale']=[e['name'] for x in R['agreement']['stale'] for e in x['entities']]
        except Exception as e: d['verdict']=repr(e)
        d['plus']=[l for l in patch.splitlines() if l[:1]=='+' and l[:3]!='+++']
    for x in ('store','vst'): shutil.rmtree(w+'/'+x,ignore_errors=True)
    B,A=d['before'],d['after']; ks=[n for n,_ in CC]
    d['state']='nothing' if A is None else 'same' if all(A.get(k)==B.get(k) for k in ks) else 'WRONG'
    return d
jobs=[(k,s,m) for k in CASES if not a.case or any(fnmatch.fnmatch(k,g) for g in a.case) for s in (a.s.split(',') if a.s else CASES[k].get('stds',['17','20','23'])) if s in CASES[k].get('stds',['17','20','23']) for m in a.m.split(',')]
done=set()
if os.path.exists(f'{S}/{a.t}.jsonl'): done={(d['case'],d['std'],d['mode']) for d in map(json.loads,open(f'{S}/{a.t}.jsonl'))}
jobs=[j for j in jobs if j not in done]
f=open(f'{S}/{a.t}.jsonl','a')
with cf.ThreadPoolExecutor(a.j) as ex:
    for d in ex.map(lambda j:run(*j),jobs):
        f.write(json.dumps(d)+'\n'); f.flush()
print('done',a.t,len(jobs))
