#!/usr/bin/env python3
"""r2run.py <slip> <out dir> <module with P> [-v] [--std=c++17,c++23] [program...]: every program, ordinary and --site-ladders; sources and image built and run
with clang++-19 and g++; the published image and declaration also go through a separate `slip verify`."""
import json,os,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
slip,out,mod=sys.argv[1:4]; P=__import__(mod).P; V='-v' in sys.argv
STD=next((a[6:].split(',') for a in sys.argv if a.startswith('--std=')),['c++17','c++23']); want=[a for a in sys.argv[4:] if a[0]!='-'] or list(P)
CC=['/usr/bin/clang++-19','g++-14']
def sh(a,h=True):
    e=dict(os.environ); e.pop('SLIP_HARNESS',None)
    if h: e['SLIP_HARNESS']='1'
    q=subprocess.run(a,capture_output=True,text=True,env=e,errors='replace'); return q.returncode,q.stdout,q.stderr
def build(src,us,exe,cc,std):
    c=subprocess.run([cc,'-std='+std,'-w','-I'+src,*[f'{src}/{u}' for u in us],'-o',exe],capture_output=True,text=True)
    if c.returncode: return ('LINK FAIL' if 'undefined reference' in c.stderr else 'NO COMPILE')+' '+'; '.join(sorted(set(re.findall(r"undefined reference to `[^']*'|error: .*",c.stderr))))[:160]
    return str(subprocess.run([exe]).returncode)
def one(job):
    n,mode,std=job; o=[]; r=f'{out}/{n}-{mode}-{std}'; shutil.rmtree(r,ignore_errors=True); src=r+'/src'; os.makedirs(src)
    fs=dict(P[n]); pol=fs.pop('policy',None); ro=fs.pop('ro',None); us=sorted(f for f in fs if f.endswith('.cpp'))
    for f,t in fs.items(): (os.makedirs(os.path.dirname(f'{src}/{f}'),exist_ok=True),open(f'{src}/{f}','w'))[1].write(t)
    json.dump([{'directory':src,'file':f'{src}/{u}','arguments':[CC[0],'-std='+std,'-I'+src,'-c',f'{src}/{u}']} for u in us],open(r+'/cdb.json','w'))
    a=[slip,'migrate','run','--from','legacy','--to','acme','-j','1']+(['--site-ladders','--judge-rounds','5'] if mode=='lad' else [])
    if ro: a+=['--readonly',src+'/'+ro]
    if pol: open(r+'/policy','w').write(pol); a+=['--policy',r+'/policy']
    a+=['--db',r+'/cdb.json','--owned',src,'--store',r+'/store','--summary',r+'/s.json','--relative-to',src,'--patch',r+'/p','--vfs',r+'/v.json','--declared',r+'/d.decl']
    code,so,se=sh(a); open(r+'/log','w').write(so+'\n--- stderr\n'+se)
    s=json.load(open(r+'/s.json')) if os.path.exists(r+'/s.json') else {}
    patch=open(r+'/p').read() if os.path.exists(r+'/p') else ''
    pre=[build(src,us,r+'/pre',c,std) for c in CC]
    sides=s.get('sides') or {}
    o.append(f"{n} {mode} {std}: exit {code} stop={s.get('stop_reason')} rounds={len(s.get('rounds',[]))} movers={len(sides.get('movers',[]))} stayers={len(sides.get('stayers',[]))} pre={'/'.join(pre)}")
    for i,x in enumerate(s.get('rounds',[]),1):
        if x.get('fold_error'): o.append(f"   round {i} fold_error={x['fold_error']} {x.get('fold_error_detail') or ''}")
        t={k:v for k,v in (x.get('sites_by_reason') or {}).items() if v}
        if t: o.append(f'   round {i} sites={t}')
    if os.environ.get('NAMES'): o.append('   stay '+', '.join(f"{x['name']} [{x['rule']}]" for x in (s.get('stayer_census') or {}).get('rows',[])))
    for x in s.get('refutations') or []: o.append('   refuted '+json.dumps({k:v for k,v in x.items() if k in('cause','why','name','message','reason')})[:300])
    if code: o+=['   | '+l[:420] for l in (so+se).strip().splitlines()[-3:]]
    for x in s.get('rounds',[]):
        for m in ((x.get('site_ladders') or {}).get('macro_definitions') or []): o.append(f"   def {m['name']} {m['reason']} owned_invocations={m['owned_invocations']}")
    if patch:
        img=r+'/img'; shutil.copytree(src,img); q=subprocess.run(['patch','-p0','-s','-i',r+'/p'],cwd=img,capture_output=True,text=True)
        o.append(f"   IMAGE runs {'/'.join(build(img,us,r+'/post',c,std) for c in CC)}"+(' PATCHFAIL '+q.stdout if q.returncode else ''))
        o+=['      '+l[:230] for l in patch.splitlines() if l[:1]=='+' and l[:3]!='+++']
        o.append('   VERIFY '+verify(r,src,s))
    elif s: o.append('   no image')
    if V:
        import glob
        for f in sorted(glob.glob(r+'/store/pins-explain.*')+glob.glob(r+'/store/fold-notes.*')): o+=['      '+l[:260] for l in open(f,errors='replace').read().splitlines()]
        pass
    o+=['      '+l[:600] for l in sorted(set(l for l in (so+se).splitlines() if 'D594' in l))]
    if not os.environ.get('KEEP'): shutil.rmtree(r+'/store',ignore_errors=True); shutil.rmtree(r+'/vs',ignore_errors=True)
    return '\n'.join(o)
def verify(r,src,s):
    if not s.get('overlay'): return 'no overlay'
    ms,vs=r+'/store',r+'/vs'
    c,o,e=sh([slip,'parse','-j','1','--db',r+'/cdb.json','--store',vs,'--owned',src],False)
    plan=next((l[5:].strip() for l in o.splitlines() if l.startswith('plan ')),None)
    shutil.copytree(ms+'/blobs',vs+'/blobs',dirs_exist_ok=True)
    for d,_,ff in os.walk(ms):
        for f in ff:
            if f.startswith(s['overlay']+'.'):
                t=os.path.join(vs,os.path.relpath(d,ms)); os.makedirs(t,exist_ok=True); shutil.copy2(os.path.join(d,f),t)
    ids=[u['observer'] for u in s['units']]; open(r+'/sel','w').write('\n'.join(ids))
    if not plan or not ids: return f'plan={plan} edited={len(ids)}'
    c,o,e=sh([slip,'verify','--round','1','--findings','1000','-j','1','--plan',plan,'--overlay',s['overlay'],'--store',vs,'--declared',r+'/d.decl','--harness-selection',r+'/sel','--report',r+'/rep.json'])
    v=json.load(open(r+'/rep.json')).get('verdict') if os.path.exists(r+'/rep.json') else (o+e)[-200:]
    return f'exit {c} {v}'+('' if c==0 else ' :: '+' / '.join(l[:200] for l in (o+e).splitlines()[:6]))
with ThreadPoolExecutor(int(os.environ.get('N','6'))) as ex:
    for t in ex.map(one,[(n,m,t) for n in want for t in STD for m in('ord','lad')]): print(t,flush=True)
