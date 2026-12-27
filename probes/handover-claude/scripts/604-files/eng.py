#!/usr/bin/env python3
# eng.py <slip> <mod[:name,name]>...   ordinary / engine / engine+part 1 on every program
import sys,os,json,re,subprocess,shutil,pathlib,importlib,concurrent.futures as cf
sys.path.insert(0,'$BUILD/604-scratch')
slip=sys.argv[1]; R=pathlib.Path(os.environ.get('WD','$BUILD/604-scratch/we')); OPT=os.environ.get('OPT','').split()
E=['--judged-control','--judge-rounds',os.environ.get('JR','40')]
MODES={'ord':([],{}),'eng':(E,{}),'eng1':(E,{'M604A':'1'}),'engc':(E,{'M604A':'1','M604C':'1'}),'engC':(E,{'M604A':'1','M604C':'1','M604D':'1'})}
def sh(c,w,env=None): return subprocess.run(c,cwd=w,capture_output=True,text=True,env={**os.environ,**(env or {})})
def names(w,extra,frm,to):
    out={}; F,T=frm.split('::'),to.split('::')
    for f in sorted((w/'src').glob('*.cpp')):
        r=sh(['clang++-19','-std=c++20','-w','-Isrc','-Idep',*extra,'-Xclang','-ast-dump=json','-fsyntax-only',str(f.relative_to(w))],w)
        if not r.stdout: continue
        def walk(n,ns):
            for c in n.get('inner',[]):
                k=c.get('kind','')
                if k=='NamespaceDecl': walk(c,ns+[c.get('name','?')])
                elif k=='LinkageSpecDecl': walk(c,ns)
                elif k in('UsingDecl','UsingShadowDecl','UsingDirectiveDecl','NamespaceAliasDecl') or c.get('isImplicit'): pass
                elif ns[:len(F)] in (F,T) and c.get('name') and k.endswith('Decl'):
                    p='FriendDecl' if k=='FriendDecl' else ''
                    out.setdefault('::'.join(ns[len(F):]+[c['name']]),set()).add('llvm' if ns[:len(F)]==F else 'mason')
        walk(json.loads(r.stdout),[])
    return out
def build(w,name,extra):
    srcs=sorted(str(p.relative_to(w)) for p in (w/'src').glob('*.cpp')); objs=[]
    for i,s in enumerate(srcs):
        r=sh(['clang++-19','-std=c++20','-w','-Isrc','-Idep',*extra,'-c',s,'-o',f'{name}{i}.o'],w)
        if r.returncode: return 'NOCOMPILE '+(re.findall(r'error: .*',r.stderr) or ['?'])[0][:120]
        objs.append(f'{name}{i}.o')
    r=sh(['clang++-19',*objs,'-o',name],w)
    if r.returncode: return 'NOLINK '+(re.findall(r'(?:undefined|multiple).*',r.stderr) or ['?'])[0][:120]
    return 'val %d'%sh([f'./{name}'],w).returncode
def one(mod,n,mode):
    pol,files,*rn=importlib.import_module(mod).P[n]; frm,to=rn or ('llvm','mason'); w=R/f'{mod}-{n}-{mode}'
    shutil.rmtree(w,ignore_errors=True); (w/'src').mkdir(parents=True)
    for f,t in files.items(): (w/'src'/f).parent.mkdir(parents=True,exist_ok=True); (w/'src'/f).write_text(t)
    (w/'policy').write_text(pol); s=w/'src'
    (w/'cdb.json').write_text(json.dumps([{'directory':str(s),'file':str(f),'arguments':['clang++-19','-std=c++20','-I'+str(s),'-I'+str(w/'dep'),'-c',str(f)]} for f in sorted(s.glob('*.cpp'))]))
    fl,env=MODES[mode]
    r=sh([slip,'migrate','run','--from',frm,'--to',to,'-j','1',*fl,*OPT,'--db','cdb.json','--owned','src','--store','store','--summary','s.json','--relative-to','src','--patch','p','--vfs','v.json','--policy','policy'],w,{'SLIP_HARNESS':'1',**env})
    out=(r.stdout+r.stderr).strip(); (w/'out').write_text(out)
    d=json.loads((w/'s.json').read_text()) if (w/'s.json').exists() else {}
    c=d.get('stayer_census') or {}; p=(w/'p').read_text() if (w/'p').exists() else ''
    pre,npre=build(w,'pre',[]),names(w,[],frm,to)
    x=dict(stop=d.get('stop_reason') or 'ERR '+out[-200:].replace('\n',' '),mv=c.get('movers') or 0,rule=c.get('by_rule'),pre=pre,post='-',moved=set(),split=set(),refold=len(re.findall('DBG refold',out)),n=len(d.get('rounds') or []))
    x['patch']='\n'.join(l for l in p.split('\n') if l[:1] in '+-' and not l.startswith(('+++','---')))
    if p:
        x['post']=build(w,'post',['-ivfsoverlay','v.json']); a=names(w,['-ivfsoverlay','v.json'],frm,to)
        x['moved']={k for k,v in a.items() if v=={'mason'} and 'llvm' in npre.get(k,())}
        x['split']={k for k,v in a.items() if len(v)>1 and len(npre.get(k,()))==1}
    x['dbg']=[l[4:] for l in out.split('\n') if l.startswith('DBG ') and 'refold' not in l]
    x['jud']=int((re.findall(r'DBG judgments \d+ total (\d+)',out) or re.findall(r'judged control: \S+, (\d+) judg',out) or ['0'])[-1])
    x['why']=[l.strip()[:230] for l in out.split('\n') if l.startswith(('judged control','no image','rejected ','  ','blocked by'))]
    shutil.rmtree(w/'store',ignore_errors=True)
    return x
jobs=[]; [importlib.import_module(a.partition(':')[0]) for a in sys.argv[2:]]
for a in sys.argv[2:]:
    m,_,ns=a.partition(':'); jobs+=[(m,n,mo) for n in (ns.split(',') if ns else importlib.import_module(m).P) for mo in MODES]
with cf.ThreadPoolExecutor(8) as ex: res=list(ex.map(lambda j:one(*j),jobs))
by={}; recs=[]
for (m,n,mo),x in zip(jobs,res): by.setdefault((m,n),{})[mo]=x
for (m,n),v in by.items():
    o=v['ord']; flag=[]
    for k in [m for m in v if m!='ord']:
        x=v[k]
        if x['mv']<o['mv'] or o['moved']-x['moved']: flag.append(f'{k}<ORD {sorted(o["moved"]-x["moved"])}')
        if x['split']: flag.append(f'{k} SPLIT {sorted(x["split"])}')
        if x['post'] not in('-',x['pre']): flag.append(f'{k} BADIMAGE')
    recs.append(dict(p=f'{m}:{n}',pre=o['pre'],**{k:dict(mv=x['mv'],stop=x['stop'],post=x['post'],jud=x['jud'],split=sorted(x['split']),moved=sorted(x['moved'])) for k,x in v.items()}))
    print(f'=== {m}:{n} pre={o["pre"]}',' '.join(flag) or 'fine','' if v['eng1']['patch']!=o['patch'] else 'eng1==ord')
    for k,x in v.items():
        print('  ',f'{k:5}',f'mv={x["mv"]} stop={x["stop"]} post={x["post"]} jud={x["jud"]} rounds={x["n"]} refold={x["refold"]}',x['rule'] or '')
        if k!='ord' and (x['mv']<o['mv'] or 'val' not in x['post']): print('         why:',' | '.join(x['why'])[:900])
        if os.environ.get('D') and x['dbg']: print('         dbg:',' | '.join(x['dbg'])[:int(os.environ['D'])])
    if os.environ.get('V'):
        for k,x in v.items(): print('   --'+k); print(x['patch'])

if os.environ.get('JS'): json.dump(recs,open(os.environ['JS'],'w'))
