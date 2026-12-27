#!/usr/bin/env python3
# go.py <slip> <label> [names...]   runs every program in both modes
import sys,os,json,subprocess,shutil,pathlib,importlib,concurrent.futures as cf
sys.path.insert(0,'$BUILD/604-scratch'); 
mod=os.environ.get('PROGS','progs'); P=importlib.import_module(mod).P
slip,label,names=sys.argv[1],sys.argv[2],sys.argv[3:] or list(P)
R='$BUILD/604-scratch/w'
def sh(cmd,cwd): return subprocess.run(cmd,cwd=cwd,capture_output=True,text=True)
def build(w,name,extra):
    srcs=sorted(str(p.relative_to(w)) for p in (w/'src').glob('*.cpp'))
    r=sh(['clang++-19','-std=c++20','-Isrc',*extra,*srcs,'-o',name],w)
    if r.returncode: return 'NOBUILD '+r.stderr.split('error:')[1].split('\n')[0] if 'error:' in r.stderr else 'NOLINK '+r.stderr[:200].replace('\n',' ')
    return 'val %d'%sh([f'./{name}'],w).returncode
def one(name,mode):
    pol,files=P[name]; w=pathlib.Path(R)/f'{label}-{name}-{mode}'
    shutil.rmtree(w,ignore_errors=True); (w/'src').mkdir(parents=True)
    for f,t in files.items(): (w/'src'/f).write_text(t)
    (w/'policy').write_text(pol)
    s=w/'src'; (w/'cdb.json').write_text(json.dumps([{'directory':str(s),'file':str(f),'arguments':['clang++-19','-std=c++20','-I'+str(s),'-c',str(f)]} for f in sorted(s.glob('*.cpp'))]))
    flags={'ord':[], 'lad':['--site-ladders','--judge-rounds','40']}[mode]
    r=sh([slip,'migrate','run','--from','llvm','--to','mason','-j','1',*flags,*os.environ.get('OPT','').split(),'--db','cdb.json','--owned','src','--store','store','--summary','s.json','--relative-to','src','--patch','p','--vfs','v.json','--policy','policy'],w) if not os.environ.get('X') else None
    out=(r.stdout+r.stderr).strip(); (w/'out').write_text(out)
    d=json.loads((w/'s.json').read_text()) if (w/'s.json').exists() else {}
    c=d.get('stayer_census') or {}
    pre=build(w,'pre',[]); p=(w/'p').read_text() if (w/'p').exists() else ''
    post=build(w,'post',['-ivfsoverlay','v.json']) if p else '-'
    ch='\n'.join(l for l in p.split('\n') if l[:1] in '+-' and not l.startswith(('+++','---')))
    st=sorted((w/'store').glob('stay-explain.*'),key=lambda q:int(q.suffix[1:]))
    stays=[tuple(l.split('\t')[:3]) for l in st[-1].read_text().split('\n') if l.count('\t')>4] if st else []
    rounds=d.get('rounds') or []
    return name,mode,dict(stop=d.get('stop_reason'),mv=c.get('movers'),st=c.get('stayers'),rounds=len(rounds),judges=len(((rounds[-1].get('site_ladders') or {}).get('blame') or [])) if rounds else 0,pre=pre,post=post,rule=c.get('by_rule'),pinned=c.get('pinned')),ch,stays,out
os.environ['SLIP_HARNESS']='1'
with cf.ThreadPoolExecutor(6) as ex: res=list(ex.map(lambda a:one(*a),[(n,m) for n in names for m in ('ord','lad')]))
by={}
for n,m,i,ch,st,out in res:
    by.setdefault(n,{})[m]=(i,ch,st,out)
for n,v in by.items():
    a,b=v['ord'],v['lad']; same='SAME' if a[1]==b[1] else 'DIFF'
    print(f'=== {n}: {same}')
    for m in ('ord','lad'):
        i=v[m][0]; print('  ',m,' '.join(f'{k}={x}' for k,x in i.items() if x not in (None,{})))
        if not i['stop']: print('     ',v[m][3][-400:])
    if same=='DIFF' or os.environ.get('V'):
        for m in ('ord','lad'): print(f'   --{m}\n'+v[m][1]); print('   stays',v[m][2])
