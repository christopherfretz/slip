"""run.py <slip> <programs.py> [names...]: migrate each program in every mode and standard, build and run
the sources and the published image with clang++-19 and g++ (the image is written out as files)."""
import json,os,subprocess,sys,shutil,concurrent.futures as cf
B,PF=sys.argv[1:3]; only=sys.argv[3:]
ns={}; exec(open(PF).read(),ns); P=ns['P']
W='$BUILD/574-scratch/work-'+os.path.basename(PF)[:-3]+'-'+os.path.basename(B)
STDS=os.environ.get('STDS','c++20,c++23').split(',')
MODES=[['--site-ladders'],['--site-ladders','--passes','2']]
if os.environ.get('ORD'): MODES.append([])
env=dict(os.environ,SLIP_HARNESS='1')
def build(d,units,std,defs):
    out=[]
    for cc in ('clang++-19','g++'):
        exe=f"{d}/prog-{cc}"
        l=subprocess.run([cc,'-w',f'-std={std}',*defs,f'-I{d}',*[f"{d}/{u}" for u in units],'-o',exe],capture_output=True,text=True)
        if l.returncode: out.append('ERR:'+[x for x in (l.stderr.splitlines() or ['?']) if 'rror' in x or 'undefined' in x][:1].__str__()[:150]); continue
        try: out.append(subprocess.run([exe],timeout=10).returncode)
        except subprocess.TimeoutExpired: out.append('TIMEOUT')
    return out
def one(job):
    n,std,mode=job; p=P[n]; files=dict(p['files']); defs=p.get('defs',[])
    if std not in p.get('stds',STDS): return None
    d=f"{W}/{n}-{std.replace('+','p')}-{'_'.join(mode).replace('--','') or 'ordinary'}"; shutil.rmtree(d,ignore_errors=True)
    src=d+'/src'; os.makedirs(src+'/dep'); os.makedirs(d+'/out')
    for f,t in files.items():
        os.makedirs(os.path.dirname(f"{src}/{f}"),exist_ok=True); open(f"{src}/{f}",'w').write(t)
    units=[f for f in files if f.endswith('.cpp')]
    json.dump([{'directory':src,'file':f"{src}/{u}",'arguments':['clang++','-std='+std,*defs,'-I'+src,'-c',f"{src}/{u}"]} for u in units],open(src+'/compile_commands.json','w'))
    open(d+'/policy','w').write(p.get('policy',''))
    o=d+'/out'
    q=subprocess.run([B,'migrate','run','--from','legacy','--to','acme','-j','1',"--judge-rounds",os.environ.get("JR","10"),*mode,'--policy',d+'/policy','--db',src+'/compile_commands.json','--owned',src,'--readonly',src+'/dep','--store',o+'/store','--summary',o+'/summary.json','--relative-to',src,'--patch',o+'/final.patch','--vfs',o+'/vfs.json','--declared',o+'/d.decl'],env=env,capture_output=True,text=True)
    before=build(src,units,std,defs)
    label=f"{n:34s} {std} {'+'.join(m.strip('-') for m in mode if m!='--passes') or 'ordinary':16s}"
    if q.returncode: return (n,f"{label} RC {q.returncode} {(q.stderr+q.stdout)[-250:]!r}",False)
    s=json.load(open(o+'/summary.json'))
    pub=os.path.exists(o+'/final.patch') and os.path.getsize(o+'/final.patch')>0
    after=None
    if pub:
        img=d+'/image'; shutil.copytree(src,img)
        r=subprocess.run(['patch','-s','-p1','-d',img,'-i',o+'/final.patch'],capture_output=True,text=True)
        if r.returncode: r=subprocess.run(['patch','-s','-p0','-d',img,'-i',o+'/final.patch'],capture_output=True,text=True)
        after=build(img,units,std,defs) if not r.returncode else 'PATCH '+r.stdout[:100]
    shutil.rmtree(o+'/store',ignore_errors=True)
    pubs=[r.get('publication') or {} for r in s.get('rounds',[])]
    u=pubs[-1].get('unverified') if pubs else None
    bad=pub and after!=before
    sp=sum(x.get('cause')=='split' for x in s.get('refutations',[]))
    return (n,f"{label} {s['stop_reason']:20s} {'PUBLISHED' if pub else 'nothing  '} {before} -> {after} unverified={u} splits={sp}{'   WRONG' if bad else ''}{'   BADPROGRAM' if any(isinstance(b,str) for b in before) else ''}",bad)
jobs=[(n,std,m) for n in P if not only or n in only for std in STDS for m in MODES]
wrong=0;tot=0;pubn=0
with cf.ThreadPoolExecutor(6) as ex:
    for r in ex.map(one,jobs):
        if r: print(r[1],flush=True); wrong+=bool(r[2]); tot+=1; pubn+='PUBLISHED' in r[1]
print(f"runs {tot} published {pubn} wrong {wrong}")
