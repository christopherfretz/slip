#!/usr/bin/env python3
"""m.py <label> <slip> <variant off|set> <modes ord,lad> <sets,comma> [-std c++NN] [-o out.jsonl] [names...]
Every program as a migration of its own. Before and after are built (clang++-19), linked and run; the published image is read again by a separate
`slip verify --strict-patterns` (the gate's setting). One JSON line per run. SLIP_606=<variant> only means something to the mutant."""
import importlib,json,os,pathlib,shutil,subprocess,sys,tarfile
from concurrent.futures import ThreadPoolExecutor
A=sys.argv[1:]; STD=None; OUT=None
if '-std' in A: i=A.index('-std'); STD=A[i+1]; del A[i:i+2]
if '-o' in A: i=A.index('-o'); OUT=A[i+1]; del A[i:i+2]
label,slip,variant,modes,sets=A[:5]; pick=set(A[5:])
S='$NOTES/'; W=pathlib.Path('$BUILD/606-scratch/p')/label; CC='/usr/bin/clang++-19'
for d in ('609-files/t','611-files/py','604-files'): sys.path.append(S+d)
sys.argv=['x','lbl','t']  # some tables read argv
CXX=('.cpp','.h','.hpp','.inc')
def table(mods,rule0=None):
    P={}; seen={}
    for t in mods.split():
        M=importlib.import_module(t).P
        for n,(rule,f) in M.items():
            f=dict(f); std=f.pop('STD','c++20'); pol=f.pop('POLICY','')
            k=(rule,tuple(sorted(f.items())),std,pol)
            if k in seen: continue
            seen[k]=1; P[n if n not in P else f'{n}_{t}']=dict(rule=rule,files=f,std=std,pol=pol,opt=[])
    return P
def s604(mods):
    P={}
    for t in mods.split():
        for n,(pol,files,*rn) in importlib.import_module(t).P.items():
            P[f'{t}:{n}']=dict(rule=rn[0] if rn and isinstance(rn[0],tuple) else tuple(rn) or ('llvm','mason'),files=files,std='c++20',pol=pol,opt=[])
    return P
def dirs(root,std,rule,opt):
    P={}
    for d in sorted(pathlib.Path(root).iterdir()):
        if not d.is_dir(): continue
        fs={str(p.relative_to(d)):p.read_text() for p in d.rglob('*') if p.is_file() and p.name not in('policy','cdb.json')}
        P[d.name]=dict(rule=rule,files=fs,std=std,pol=(d/'policy').read_text() if (d/'policy').exists() else '',opt=opt)
    return P
def load(s):
    if s=='gate282': return table('r16 twins var shp shp2 shp3 std r6 r1 gate')
    if s=='os': return table('os1 os2 os3 os4 os5 q7 rq')
    if s=='o611': return table('o611')
    if s=='o61x': return table('o612 o613 o614 o615')
    if s=='o616': return table('o616')
    if s=='s604': return s604('progs progs2 progs3 progs4 progs5 progs6 progs7 progs8 progs9 progs10 progs11')
    if s=='hdr':
        H='algorithm any array atomic barrier bit bitset charconv chrono compare complex concepts condition_variable coroutine deque exception expected filesystem format forward_list fstream functional future initializer_list iomanip ios iosfwd iostream istream iterator latch limits list locale map memory memory_resource mutex new numbers numeric optional ostream print queue random ranges ratio regex scoped_allocator semaphore set shared_mutex source_location span spanstream sstream stack stacktrace stdexcept stop_token streambuf string string_view syncstream system_error thread tuple type_traits typeindex typeinfo unordered_map unordered_set utility valarray variant vector version cstdio cstdint cstring cmath cstdlib ctime cassert'.split()
        return {h:dict(rule=('legacy','acme'),files={'m.cpp':f'#include <{h}>\nnamespace legacy {{ int f() {{ return 7; }} }}\nint main() {{ return legacy::f(); }}\n'},std='c++20',pol='',opt=['--closed-world']) for h in H}
    if s=='attack': sys.path.append(S+'619-files'); return table('attack_t')
    if s=='attack2': sys.path.append(S+'619-files'); return table('attack2_t')
    if s=='small': sys.path.append(S+'606-files'); return {n:{**q,'opt':['--closed-world']} for n,q in table('small_t').items()}
    if s=='ue':
        T='namespace legacy { int f() { return 7; } }\nint main() { return legacy::f(); }\n'
        F={'ue_tmpl':'enum class E { a, b };\ntemplate <class T> int h(E e) { using enum E; return e == a ? 1 : 2; }\n','ue_tmpl_qual':'namespace n { enum class E { a, b }; }\ntemplate <class T> int h(n::E e) { using enum n::E; return e == a ? 1 : 2; }\n','ue_plain':'enum class E { a, b };\ninline int h(E e) { using enum E; return e == a ? 1 : 2; }\n'}
        P={n:dict(rule=('legacy','acme'),files={'m.cpp':t+T},std='c++20',pol='',opt=['--closed-world']) for n,t in F.items()}
        P['ue_mover']=dict(rule=('legacy','acme'),files={'m.cpp':'namespace legacy { enum class E { a, b }; }\ntemplate <class T> int h(legacy::E e) { using enum legacy::E; return e == a ? 7 : 50; }\nint main() { return h<int>(legacy::E::a); }\n'},std='c++20',pol='',opt=['--closed-world'])
        P['ue_mover_plain']=dict(rule=('legacy','acme'),files={'m.cpp':'namespace legacy { enum class E { a, b }; }\nint h(legacy::E e) { using enum legacy::E; return e == a ? 7 : 50; }\nint main() { return h(legacy::E::a); }\n'},std='c++20',pol='',opt=['--closed-world'])
        return P
    if s=='splits':
        sys.path.append(S+'606-files'); import split_t
        return {n:dict(rule=r,files=f,std='c++17',pol='',opt=['--closed-world'],args=a) for n,(r,f,a) in split_t.P.items()}
    if s=='split': return {'sp':dict(rule=('legacy','acme'),files={f:pathlib.Path('$BUILD/602-main-scratch/sp/src',f).read_text() for f in('m.cpp','b.cpp')},std='c++17',pol='',opt=[])}
    if s=='ind': return dirs(S+'611-files/op','c++20',('llvm','mason'),['--closed-world'])
    if s=='stay20': return dirs('$BUILD/609-scratch/op/src','c++20',('llvm','mason'),['--closed-world'])
    if s=='stay73': return dirs('$BUILD/job76/op/src17','c++17',('llvm','mason'),['--closed-world','--placement-assumptions'])
    if s=='stay17':
        t=pathlib.Path('$BUILD/606-scratch/src17')
        if not t.exists(): t.mkdir(); tarfile.open(S+'584-files/610/permtests/src17s-src2m.tgz').extractall(t,filter='data')
        return {**dirs(t/'src17s','c++17',('llvm','mason'),['--closed-world','--placement-assumptions']),**{'2m-'+k:v for k,v in dirs(t/'src2m','c++17',('llvm','mason'),['--closed-world','--placement-assumptions']).items()}}
    raise SystemExit('no set '+s)
def sh(a,cwd,env=None,to=900):
    e=dict(os.environ); e.pop('SLIP_HARNESS',None); e.update(env or {})
    try: p=subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,env=e,errors='replace',timeout=to); return p.returncode,p.stdout,p.stderr
    except subprocess.TimeoutExpired: return 'TIMEOUT','',''
def build(w,name,std,vfs=(),args=()):
    us=sorted(str(p.relative_to(w)) for p in (w/'src').rglob('*.cpp') if 'dep' not in p.relative_to(w/'src').parts)
    c,o,e=sh([CC,'-w','-std='+std,'-Isrc','-Isrc/dep',*args,*vfs,*us,'-o',name],w)
    if c: return ('NOLINK ' if 'undefined' in e or 'multiple def' in e or 'linker' in e else 'NOCOMPILE ')+'; '.join(l.split('/')[-1] for l in e.splitlines() if 'error' in l or 'undefined' in l)[:200]
    return sh(['./'+name],w,to=20)[0]
OPT={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'jud':['--judged-control','--judge-rounds','40']}
def one(j):
    s,n,p,mode=j; std=STD or p['std']; w=W/f'{s}-{n.replace(":","-")}-{mode}'; shutil.rmtree(w,ignore_errors=True); src=w/'src'; src.mkdir(parents=True)
    for f,t in p['files'].items(): (src/f).parent.mkdir(parents=True,exist_ok=True); (src/f).write_text(t)
    us=sorted(f for f in p['files'] if f.endswith('.cpp') and not f.startswith('dep/'))
    (w/'cdb.json').write_text(json.dumps([{'directory':str(src),'file':str(src/u),'arguments':[CC,'-std='+std,'-I'+str(src),'-I'+str(src/'dep'),*(p.get('args',[]) if u=='m.cpp' else XA),'-c',str(src/u)]} for u in us]))
    (w/'policy').write_text(p['pol'] or ''); r=dict(set=s,name=n,mode=mode,std=std,variant=variant); r['pre']=build(w,'pre',std,(),p.get('args',[]))
    c,o,e=sh([slip,'migrate','run','--from',p['rule'][0],'--to',p['rule'][1],'-j','1',*OPT[mode],*p['opt'],*(['--policy','policy'] if p['pol'] else []),'--db','cdb.json','--owned',src,'--store','store','--summary','s.json','--relative-to',src,'--patch','p','--vfs','v.json','--declared','d.decl'],w,
        {'SLIP_HARNESS':'1','SLIP_606':variant,'SLIP_606_LOG':str(w/'log')})
    d=json.loads((w/'s.json').read_text()) if (w/'s.json').exists() else {}
    (w/'out').write_text(o+e); r['exit']=c; r['stop']=d.get('stop_reason')
    if not d: r['err']=(o+e)[-300:]
    r['movers']=(d.get('stayer_census') or {}).get('movers') or 0; r['mv']=sorted((d.get('sides') or {}).get('movers') or [])
    r['frozen']=[(pathlib.Path(u['main_path']).name,u['cause'][:120]) for u in d.get('frozen_observers',[])]; r['rounds']=len(d.get('rounds') or [])
    pt=(w/'p').read_text() if (w/'p').exists() else ''; r['post']=None
    if pt.strip():
        r['post']=build(w,'post',std,['-ivfsoverlay','v.json'],p.get('args',[]))
    r['gate']=[]
    for g in sorted((w/'log').glob('round-*.json')) if (w/'log').exists() else []:
        x=json.loads(g.read_text()); names={o['observer']:o for o in x['acceptance']['observers']}
        r['gate'].append(dict(new=[(pathlib.Path(names[i]['main']).name,names[i]['state'],names[i]['reasons']) for i in x['new']],definite=len(x['definite']),nom=len(x['nomination']),
            rows=[(q['kind'],q['name'][:200],q.get('field') or q.get('where'),q.get('cause')) for q in x['report']['findings']['groups']] if x['new'] else []))
    if pt.strip() and not r['gate'] and d.get('overlay') and not d.get('__'):   # a slip without the log: read the image again
        vs=w/'vs'; k,o,e=sh([slip,'plan','-j','1','--db','cdb.json','--store',vs,*(['--closed-world'] if '--closed-world' in p['opt'] else [])],w)
        plan=next((l.split()[1] for l in o.splitlines() if l.startswith('plan ')),'?'); sh([slip,'parse','-j','1','--plan',plan,'--store',vs,'--owned',src],w); shutil.copytree(w/'store/blobs',vs/'blobs',dirs_exist_ok=True)
        for q in (w/'store').rglob(d['overlay']+'.*'): t=vs/q.relative_to(w/'store'); t.parent.mkdir(parents=True,exist_ok=True); shutil.copy2(q,t)
        (w/'sel').write_text('\n'.join(u['observer'] for u in d['units'])); k,o,e=sh([slip,'verify','--strict-patterns','--round','1','--findings','1000','-j','1','--plan',plan,'--overlay',d['overlay'],'--store',vs,'--declared','d.decl','--harness-selection','sel','--report','rep.json'],w,{'SLIP_HARNESS':'1'})
        if (w/'rep.json').exists():
            x=json.loads((w/'rep.json').read_text()); ok={q['observer'] for q in x['verified_by_outcome']} if isinstance(x.get('verified_by_outcome'),list) else set()
            new=[q for q in x['not_verified'] if q['observer'] not in ok]
            r['sep']=dict(new=[(pathlib.Path(q['main']).name,q['state']) for q in new],rows=[(q['kind'],q['name'][:200],q.get('field') or q.get('where'),q.get('cause')) for q in x['findings']['groups']] if new else [])
        else: r['sep']='NOREPORT '+(o+e)[-200:]
    for q in ('store','vs'): shutil.rmtree(w/q,ignore_errors=True)
    r['state']='nothing' if r['post'] is None else 'same' if r['post']==r['pre'] else 'WRONG'
    return r
XA=os.environ.get('XARGS','').split()
def xa(p): return {**p,'args':[*p.get('args',[]),*XA]}
jobs=[(s,n,xa(p),m) for s in sets.split(',') for n,p in load(s).items() if not pick or n in pick for m in modes.split(',')]
out=open(OUT or W.with_suffix('.jsonl'),'w'); W.mkdir(parents=True,exist_ok=True); k={}
with ThreadPoolExecutor(int(os.environ.get('J','8'))) as ex:
    for r in ex.map(one,jobs):
        out.write(json.dumps(r)+'\n'); out.flush(); x=(r['set'],r['mode'],r['state']); k[x]=k.get(x,0)+1
print(label,len(jobs),'runs'); [print(' ',*x,v) for x,v in sorted(k.items())]
