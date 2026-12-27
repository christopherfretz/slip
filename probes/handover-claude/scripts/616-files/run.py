#!/usr/bin/env python3
"""run.py <label> <table module> [-m ord,lad,jud] [-v] [name...]
Whole migrations of small programs: ordinary, `--site-ladders`, `--judged-control` (the engine probe). Before and after are built (clang++-19) and run;
a separate `slip verify` judges the published image. A program: name -> (rule(from,to), {file: text}); file POLICY optional, STD optional."""
import importlib,json,os,pathlib,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S=pathlib.Path(__file__).resolve().parent; sys.path.insert(0,str(S))
label,mod=sys.argv[1:3]; rest=sys.argv[3:]; modes=['ord','lad','jud']; V=False
if rest[:1]==['-m']: modes=rest[1].split(','); rest=rest[2:]
if rest[:1]==['-v']: V=True; rest=rest[1:]
P=importlib.import_module(mod).P
MAIN=os.environ.get('SLIP_MAIN','$BUILD/616-scratch/slip-main'); ENG=os.environ.get('SLIP_ENG','$BUILD/bin76/slip-c4b')
R9='$BUILD/616-scratch/slip-r9'; IND='$BUILD/616-scratch/slip-ind'
O={'r9':(R9,[]),'ind':(IND,[]),'ord':(MAIN,[]),'lad':(MAIN,['--site-ladders','--judge-rounds','20']),'jud':(ENG,['--judged-control','--judge-rounds','40'])}; CC='/usr/bin/clang++-19'
def sh(a,h=True):
    e=dict(os.environ); e.pop('SLIP_HARNESS',None)
    if h: e['SLIP_HARNESS']='1'
    p=subprocess.run([str(x) for x in a],capture_output=True,text=True,env=e,errors='replace'); return p.returncode,p.stdout,p.stderr
def build(src,us,out,std,vfs=None,cc=None):
    c=subprocess.run([cc or CC,'-w','-std='+std,'-I'+str(src)]+(['-ivfsoverlay',str(vfs)] if vfs else [])+[str(src/u) for u in us]+['-o',str(out)],capture_output=True,text=True)
    if c.returncode: return 'NOBUILD '+'; '.join(l.split(str(src))[-1] for l in c.stderr.splitlines() if 'error' in l)[:240]
    return subprocess.run([str(out)]).returncode
def one(a):
    n,mode=a; rule,fs=P[n]; slip,opt=O[mode]; r=pathlib.Path("$BUILD/616-scratch/run")/label/f'{n}-{mode}'; std=os.environ.get('STDX') or fs.get('STD','c++20')
    if r.exists(): shutil.rmtree(r)
    src=r/'src'; src.mkdir(parents=True)
    for f,t in fs.items():
        if f!='STD': (src/f).write_text(t)
    us=sorted(f for f in fs if f.endswith('.cpp')); cdb=r/'cdb.json'
    cdb.write_text(json.dumps([{'directory':str(src),'file':str(src/u),'arguments':[CC,'-std='+std,'-I'+str(src),'-c',str(src/u)]} for u in us]))
    pre=build(src,us,r/'pre',std)
    c,o,e=sh([slip,'migrate','run','--from',rule[0],'--to',rule[1],'-j','1',*opt,*(['--policy',src/'POLICY'] if 'POLICY' in fs else []),'--db',cdb,'--owned',src,'--store',r/'store','--summary',r/'s.json','--relative-to',src,'--patch',r/'p','--vfs',r/'v.json','--declared',r/'d.decl'])
    s=json.loads((r/'s.json').read_text()) if (r/'s.json').exists() else {}
    sc=s.get('stayer_census') or {}; patch=(r/'p').read_text() if (r/'p').exists() else ''
    pl=[l for l in patch.splitlines() if l[:1] in '+-' and l[:3] not in ('+++','---')]
    more=[]; ver=''
    if c and not s: more+=['   ERR '+l[-400:] for l in (o+e).strip().splitlines()[-3:]]
    for u in s.get('frozen_observers',[]): more.append(f"   FROZEN {pathlib.Path(u['main_path']).name}: {u['cause'][:260]}")
    for i,x in enumerate(s.get('rounds',[]),1):
        sr={k:v for k,v in (x.get('sites_by_reason') or {}).items() if v}; g=x.get('publication') or {}
        if V: more.append(f"   r{i} {x.get('stop_reason')} edits={x.get('edits')} sites={sr} rejected={json.dumps(g.get('rejected',[]))[:400]} pins={x.get('pins_added')}")
    if s.get('overlay') and pl:
        img=build(src,us,r/'post',std,r/'v.json'); vs=r/'vs'
        k,o,e=sh([slip,'parse','-j','1','--db',cdb,'--store',vs,'--owned',src],False)
        plan=next((l[5:].strip() for l in o.splitlines() if l.startswith('plan ')),None)
        shutil.copytree(r/'store/blobs',vs/'blobs',dirs_exist_ok=True)
        for p in (r/'store').rglob(s['overlay']+'.*'):
            d=vs/p.relative_to(r/'store'); d.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(p,d)
        (r/'sel').write_text('\n'.join(u['observer'] for u in s['units'])); rep=r/'rep.json'
        k,o,e=sh([slip,'verify','--round','1','--findings','1000','-j','1','--plan',plan,'--overlay',s['overlay'],'--store',vs,'--declared',r/'d.decl','--harness-selection',r/'sel','--report',rep])
        if rep.exists():
            j=json.loads(rep.read_text()); ver=j['verdict']+('(outcome)' if j.get('observers',{}).get('verified_by_outcome') else '')
            for g in j.get('findings',{}).get('groups',[]): more.append(f"   find {g.get('kind')} {g.get('name')} field={g.get('field')} reason={g.get("reason")} at={g.get('file','')}:{g.get('line','')}"[:330])
            if j.get('agreement',{}).get('stale'): more.append('   stale '+json.dumps(j['agreement']['stale'])[:200])
            if k and j.get('spellings',{}).get('failed'): more.append('   spell '+json.dumps([(f['why'],f['name']) for f in j['spellings']['failed']])[:200])
        else: ver='NOREPORT '+(o+e)[-200:]
        st='*** WRONG PUBLISHED' if img!=pre else 'published, same'
        if os.environ.get('GXX'):
            ga=build(src,us,r/'gpre',std,None,'g++-14')
            mv=r/'gsrc'; shutil.copytree(src,mv); sh(['patch','-s','-p0','-d',mv,'-i',r/'p'])
            gb=build(mv,us,r/'gpost',std,None,'g++-14'); st+=f' g++:{ga}->{gb}'+(' ***' if ga!=gb else '')
    else: img='-'; st='nothing published' 
    if not os.environ.get('KEEP'):
     for d in ('store','vs'): shutil.rmtree(r/d,ignore_errors=True)
    return f"{n:26} {mode} {st:20} {pre}->{img} exit={c} stop={s.get('stop_reason')} moved={sc.get('movers')}/{sc.get('stayers')} verify={ver}\n"+''.join(l+'\n' for l in more+(['      '+l for l in pl] if (V or st[0]=='*') else []))
names=[n for n in P if not rest or any(n==x or (x.endswith('*') and n.startswith(x[:-1])) for x in rest)]
with ThreadPoolExecutor(6) as ex:
    def safe(a):
        try: return one(a)
        except Exception as x: return f'RUNNER {a}: {x!r}\n'
    for t in ex.map(safe,[(n,mo) for n in names for mo in modes]): print(t,end='',flush=True)
