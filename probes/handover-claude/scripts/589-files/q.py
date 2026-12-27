#!/usr/bin/env python3
"""q.py <slip> <label> [-m ord,lad] [name...]  env ZZ_MUT passes through; ZZ_LOG set per case."""
import json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S=pathlib.Path(__file__).parent; sys.path.insert(0,str(S)); from progs import P
slip,label=sys.argv[1:3]; rest=sys.argv[3:]; modes=['ord','lad']
if rest[:1]==['-m']: modes=rest[1].split(','); rest=rest[2:]
O={'ord':[],'lad':['--site-ladders','--judge-rounds','20']}; CC='/usr/bin/clang++-19'
def sh(a,h=True,log=None):
    e=dict(os.environ); e.pop('SLIP_HARNESS',None)
    if h: e['SLIP_HARNESS']='1'
    if log: e['ZZ_LOG']=str(log)
    p=subprocess.run([str(x) for x in a],capture_output=True,text=True,env=e,errors='replace'); return p.returncode,p.stdout,p.stderr
def build(src,us,out,vfs=None):
    c=subprocess.run([CC,'-std=c++20','-I'+str(src)]+(['-ivfsoverlay',str(vfs)] if vfs else [])+[str(src/u) for u in us]+['-o',str(out)],capture_output=True,text=True)
    if c.returncode: return 'NOBUILD '+'; '.join(l.split(str(src))[-1] for l in c.stderr.splitlines() if 'error' in l)[:240]
    return subprocess.run([str(out)]).returncode
def one(a):
    n,mode=a; rule,fs=P[n]; r=S/'w'/label/f'{n}-{mode}'
    if r.exists(): shutil.rmtree(r)
    src=r/'src'; src.mkdir(parents=True)
    for f,t in fs.items(): (src/f).write_text(t)
    us=sorted(f for f in fs if f.endswith('.cpp')); cdb=src/'cdb.json'
    cdb.write_text(json.dumps([{'directory':str(src),'file':str(src/u),'arguments':[CC,'-std=c++20','-I'+str(src),'-c',str(src/u)]} for u in us]))
    pre=build(src,us,r/'pre'); log=r/'zz'
    c,o,e=sh([slip,'migrate','run','--from',rule[0],'--to',rule[1],'-j','1',*O[mode],*(['--policy',src/'POLICY'] if 'POLICY' in fs else []),'--db',cdb,'--owned',src,'--store',r/'store','--summary',r/'s.json','--relative-to',src,'--patch',r/'p','--vfs',r/'v.json','--declared',r/'d.decl'],log=log)
    s=json.loads((r/'s.json').read_text()) if (r/'s.json').exists() else {}
    out=[f"== {label} {n} {mode}: pre={pre} exit={c} stop={s.get('stop_reason')} rounds={s.get('rounds_run')} judge={s.get('judge_rounds')} moved={(s.get('stayer_census') or {}).get('movers')}/{(s.get('stayer_census') or {}).get('stayers')}"]
    if c: out+=['   ERR '+l[-600:] for l in (o+e).strip().splitlines()[-3:]]
    for u in s.get('frozen_observers',[]): out.append(f"   FROZEN {pathlib.Path(u['main_path']).name}: {u['cause'][:230]}")
    if mode=='lad':
        for u in s.get('units',[]):
            for ev in u.get('round_evidence',[]):
                if ev.get('map_failure'): out.append(f"   MAPFAIL {pathlib.Path(u['main_path']).name}: {ev['map_failure'][:230]}"); break
    for i,x in enumerate(s.get('rounds',[]),1):
        sr={k:v for k,v in (x.get('sites_by_reason') or {}).items() if v}; g=x.get('publication') or {}
        out.append(f"   r{i} {x.get('stop_reason')} edits={x.get('edits')} set={x.get('edit_set_state')} sites={sr} rejected={len(g.get('rejected',[]))} pins={x.get('pins_added')}")
    patch=(r/'p').read_text() if (r/'p').exists() else ''
    for l in patch.splitlines():
        if l[:1] in '+-' and l[:3] not in ('+++','---'): out.append('      '+l)
    v='no overlay'
    if s.get('overlay'):
        img=build(src,us,r/'post',r/'v.json'); vs=r/'vs'
        k,o,e=sh([slip,'parse','-j','1','--db',cdb,'--store',vs,'--owned',src],False)
        plan=next((l[5:].strip() for l in o.splitlines() if l.startswith('plan ')),None)
        shutil.copytree(r/'store/blobs',vs/'blobs',dirs_exist_ok=True)
        for p in (r/'store').rglob(s['overlay']+'.*'):
            d=vs/p.relative_to(r/'store'); d.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(p,d)
        (r/'sel').write_text('\n'.join(u['observer'] for u in s['units'])); rep=r/'rep.json'
        k,o,e=sh([slip,'verify','--round','1','--findings','1000','-j','1','--plan',plan,'--overlay',s['overlay'],'--store',vs,'--declared',r/'d.decl','--harness-selection',r/'sel','--report',rep])
        v=f'verify exit {k} '+(json.loads(rep.read_text()).get('verdict') if rep.exists() else (o+e)[-300:])
        if k and rep.exists():
            j=json.loads(rep.read_text()); v+=' reasons='+json.dumps([x['reasons'] for x in j.get('migration_verdicts',[])])+' stale='+str(len(j['agreement'].get('stale',[])))+' spell='+json.dumps([(f['lo'],f['hi'],f['why'],f['name']) for f in j['spellings']['failed']])+' find='+str(j['findings']['total'])+' verdicts='+json.dumps([(x['verdict']) for x in j.get('migration_verdicts',[])])
        if k: v+='\n'+'\n'.join('      '+l[:240] for l in (o+e).splitlines()[:8])
        v=f'image={img}{" SAME" if img==pre else " *** DIFFERENT"}; {v}'
    out.append('   '+v)
    if log.exists(): out+=['   zz '+l for l in dict.fromkeys(log.read_text().replace(str(src),'').splitlines())]
    if not os.environ.get('KEEP'):
     for d in ('store','vs'): shutil.rmtree(r/d,ignore_errors=True)
    return '\n'.join(out)
names=rest or list(P)
with ThreadPoolExecutor(5) as ex:
    def safe(a):
        try: return one(a)
        except Exception as x: return f'== {a}: RUNNER {x!r}'
    for t in ex.map(safe,[(n,mo) for n in names for mo in modes]): print(t,flush=True)
