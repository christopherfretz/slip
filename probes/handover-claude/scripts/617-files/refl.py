"""refl.py <module>[,<module>..] [name-substring]: every column of WP-617's table for the programs P of progs_<module>.py.
A program: {'f': {file: text with @N@ for the moved namespace}, 'ro': {file: text}, 'right': [(file, old, new)], 'wrong': {label: [(file, old, new)]},
 'meta': real <meta> of GCC 16.1, 'std': {file: std}, 'policy': text, 'from'/'to', 'rule'}.
pre = @N@->llvm; right = @N@->mason, then the 'right' replacements; wrong = right, then the replacements of the label.
Values: g++ 16.1 -std=c++26 -freflection, compiled, linked, run (exit code and output). Everything is kept in $OUT/<name>/ (pre, right, wrong-*, ro, cdb.json, *.log).
Env: OUT, MODES (ord,lad: main; eng: the judged engine; gat,gla: WP-609's gate, ordinary and ladders), J (at once), NOVERIFY, KEEPSTORE, LOC (findings printed)."""
import importlib,json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,str(pathlib.Path(__file__).parent))
MAIN=os.environ.get('MAIN','$BUILD/target/main-48cf25e600/release/slip'); ENG=os.environ.get('ENG','$BUILD/617-scratch/slip-engb'); GATE='$BUILD/target/617g/release/slip'; G='$BUILD/gcc16/g++-16'; I='$BUILD/gcc16/usr/local/include/c++/16.1.0'
OUT=pathlib.Path(os.environ.get('OUT','$BUILD/617-scratch/run')); LOC=int(os.environ.get('LOC','6'))
MODES=[m for m in os.environ.get('MODES','ord,lad,eng').split(',') if m and (m!='eng' or pathlib.Path(ENG).exists())]
ENV={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; ENV['SLIP_HARNESS']='1'
def sh(c,cwd=None,t=600): return subprocess.run(['nice','-n','10','timeout',str(t),*map(str,c)],cwd=cwd,capture_output=True,text=True,errors='replace',env=ENV)
def flags(p,f,d,r): return ['-std='+p.get('std',{}).get(f,'c++26'),*(['-freflection'] if p.get('std',{}).get(f,'c++26')=='c++26' else []),'-w','-I'+str(d),'-I'+str(r/'ro'),*p.get('flags',[])]
def val(p,d,r):
    us=[f for f in p['f'] if f.endswith('.cpp')]; objs=[]
    for u in us:
        o=d.parent/f'{d.name}.{u}.o'; q=sh([G,*flags(p,u,d,r),'-c',d/u,'-o',o])
        if q.returncode: return 'NB: '+next((re.sub(r'^.*?error: ','',l) for l in q.stderr.splitlines() if 'error' in l),q.stderr[-200:])[:170]
        objs.append(o)
    x=d.parent/(d.name+'.x'); q=sh([G,*objs,'-o',x])
    if q.returncode: return 'NL: '+q.stderr[-200:]
    q=sh([x],t=20); [o.unlink() for o in objs]; x.unlink()
    return f'{q.returncode}'+(f' {q.stdout.strip()!r}' if q.stdout.strip() else '')
def put(p,d,ns,*reps):
    d.mkdir(parents=True); fs={f:t.replace('@N@',ns) for f,t in p['f'].items()}
    for rep in reps:
        for f,a,b in rep:
            assert a in fs[f],(d,f,a); fs[f]=fs[f].replace(a,b)
    for f,t in fs.items(): (d/f).parent.mkdir(parents=True,exist_ok=True); (d/f).write_text(t)
    return fs
def groups(j):
    g={}
    for x in j['findings']['groups']:
        k=x['kind']+(':'+str(x.get('field') or x.get('reason')) if x.get('field') or x.get('reason') else ''); g.setdefault(k,[]).append(x.get('name','')[:110])
    return g
def causes(j):
    return ' '.join(f"{c.get('cause')}={c.get('groups',c.get('keys'))}" for c in (j.get('causes') or [])[:9]) if isinstance(j.get('causes'),list) else str(j.get('causes'))[:300]
def one(a):
    n,p=a; r=OUT/n; shutil.rmtree(r,ignore_errors=True); r.mkdir(parents=True); (r/'ro').mkdir()
    fr,to=p.get('from','llvm'),p.get('to','mason'); o=[]
    for f,t in p.get('ro',{}).items(): (r/'ro'/f).parent.mkdir(parents=True,exist_ok=True); (r/'ro'/f).write_text(t)
    pre=put(p,r/'pre',fr); right=put(p,r/'right',to,p.get('right',[])); movable={f for f in pre if pre[f]!=right[f]}
    wr={k:put(p,r/('wrong-'+k),to,p.get('right',[]),v) for k,v in p.get('wrong',{}).items()}
    v={k:val(p,r/k,r) for k in ['pre','right',*('wrong-'+k for k in wr)]}
    o.append(f'## {n}   before={v["pre"]}   right={v["right"]}   '+'   '.join(f'{k}={v[k]}' for k in v if k.startswith('wrong')))
    ext=['-nostdinc++','-isystem',I,'-isystem',I+'/x86_64-linux-gnu','-isystem',I+'/backward'] if p.get('meta') else []
    us=[f for f in p['f'] if f.endswith('.cpp')]; cdb=r/'cdb.json'
    cdb.write_text(json.dumps([{'directory':str(r/'pre'),'file':str(r/'pre'/u),'arguments':[G,*flags(p,u,r/'pre',r),*ext,'-c',str(r/'pre'/u)]} for u in us],indent=1))
    pol=[]
    if p.get('policy'): (r/'policy').write_text(p['policy']); pol=['--policy','policy']
    for m in MODES:
        S={'eng':ENG,'gat':GATE,'gla':GATE}.get(m,MAIN); more={'ord':[],'lad':['--site-ladders'],'eng':['--judged-control'],'gat':[],'gla':['--site-ladders']}[m]
        q=sh([S,'migrate','run','--closed-world','--db','cdb.json','--from',fr,'--to',to,'--owned','pre','--readonly','ro','--store','st-'+m,'-j','1','--patch',m+'.patch','--summary',m+'.json','--relative-to','pre',*pol,*more],r)
        (r/(m+'.log')).write_text(q.stdout+q.stderr); s=json.loads((r/(m+'.json')).read_text()) if (r/(m+'.json')).exists() else {}
        pt=(r/(m+'.patch')).read_text() if (r/(m+'.patch')).exists() else ''; ch=set(re.findall(r'^\+\+\+ (\S+)',pt,re.M)); res='nothing published'
        if pt.strip():
            d=r/('image-'+m); shutil.copytree(r/'pre',d); a=subprocess.run(['patch','-p0','-s','-d',str(d)],input=pt,text=True,capture_output=True)
            now={f:(d/f).read_text() for f in pre}; same=now==right; got=val(p,d,r); res=f'PUBLISHED value={got} '+('=right' if same else '!=right: '+' | '.join(l for f in pre if now[f]!=right[f] for l,l2 in zip(now[f].splitlines(),right[f].splitlines()) if l!=l2)[:260])+(' PATCH FAILED '+a.stdout[:100] if a.returncode else '')
        bad='   <<<< DIFFERS FROM BEFORE' if pt.strip() and got!=v['pre'] else ''
        ref=[]; 
        def walk(x,key):
            if isinstance(x,dict):
                for a_,b in x.items():
                    if a_==key and b: ref.append(json.dumps(b)[:240])
                    walk(b,key)
            elif isinstance(x,list): [walk(b,key) for b in x]
        walk(s,'refutations'); walk(s,'refusal_reasons')
        o.append(f'   {m}: moved {len(ch&movable)}/{len(movable)} {res}{bad}  stop={s.get("stop_reason")} exit={q.returncode}'+(f'\n        why: {"; ".join(dict.fromkeys(ref))[:500]}' if ref else '')+(f'\n        err: {q.stderr.strip()[-300:]}' if q.stderr.strip() and not pt.strip() else ''))
        for rd in s.get('rounds',[]):
            pub=rd.get('publication') or {}
            if m in('gat','gla') and (pub.get('published_not_verified') or pub.get('rejected')): o.append(f'        gate round {rd["round"]}: '+re.sub(r'"$BUILD[^"]*/','"',json.dumps({k:pub[k] for k in('published_not_verified','rejected') if pub.get(k)}))[:420])
        if not os.environ.get('KEEPSTORE'): shutil.rmtree(r/('st-'+m),ignore_errors=True)
    if not os.environ.get('NOVERIFY'):
        (r/'rule').write_text(p.get('rule',f'relocate {fr} => :: {to}')+'\n'); S=MAIN
        q=sh([S,'parse','-j','1','--db',cdb,'--store','st-v','--owned','pre','--readonly','ro'],r); plan=next((l[5:].strip() for l in q.stdout.splitlines() if l.startswith('plan ')),'?')
        if 'slip: diagnosed' in q.stderr: o.append('   parse: '+q.stderr.strip()[-300:])
        for k in ['right',*('wrong-'+k for k in wr)]:
            q1=sh([S,'declare','-j','1','--plan',plan,'--from','rule','--out',k+'.decl','--store','st-v','--owned','pre','--readonly','ro','--root','pre','--post',k],r)
            q2=sh([S,'verify','-j','1','--findings','1000','--plan',plan,'--declared',k+'.decl','--root','pre','--post',k,'--store','st-v','--report',k+'.report.json'],r); (r/(k+'.log')).write_text(q1.stdout+q1.stderr+q2.stdout+q2.stderr)
            try:
                j=json.loads((r/(k+'.report.json')).read_text()); g=groups(j); tier=j.get('observers',{}).get('verified_by_outcome')
                o.append(f'   verify {k}: {j["verdict"]}{" (by outcome)" if tier else ""}  '+'; '.join(f'{len(x)} {kk} [{" / ".join(x[:LOC])}]' for kk,x in sorted(g.items(),key=lambda y:'indeterminate' in y[0]))[:900]+f'\n        causes: {causes(j)}  states: {[(x["state"],x.get("message","")[:120]) for x in j["not_verified"]][:3]}')
            except Exception as x: o.append(f'   verify {k}: ERR {x!r} {(q1.stderr+q2.stderr)[-300:]}')
        if not os.environ.get('KEEPSTORE'): shutil.rmtree(r/'st-v',ignore_errors=True)
    return '\n'.join(o)
if __name__=='__main__':
    P={}
    for m in sys.argv[1].split(','): P.update(importlib.import_module('progs_'+m).P)
    sel=[(n,p) for n,p in P.items() if len(sys.argv)<3 or sys.argv[2] in n]
    with ThreadPoolExecutor(int(os.environ.get('J','4'))) as ex:
        for t in ex.map(one,sel): print(t,flush=True)
