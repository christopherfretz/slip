#!/usr/bin/env python3
"""hand.py <slip> <label> <table module> [name...]
Hand-made image pairs. A case is (H, A, B, USE[, std]): A and B are two declarations of one name and one signature in two namespaces
(or one declaration and its absence); whichever is written BEFORE USE is the one selected.
  wrong : pre = H A USE B, post = H B USE A.  Same units, same tokens, only the selection differs.   verified = HOLE
  right : pre = H A USE B, post = the same with namespace `a` renamed `c` under `relocate a => ::c`.   must be verified
A case may also be a dict(pre=,post=,rule=) given whole. Each image is built and run by clang++-19; a separate `slip verify` compares them."""
import importlib,json,os,pathlib,re,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S=pathlib.Path(__file__).resolve().parent; sys.path.insert(0,str(S))
slip,label,mod=sys.argv[1:4]; P=importlib.import_module(mod).P; W=pathlib.Path('$BUILD/607-scratch/hand')/label; CC='/usr/bin/clang++-19'
M='int main() { return g(); }\n'
def sh(a,cwd): return subprocess.run([str(x) for x in a],capture_output=True,text=True,cwd=cwd,errors='replace')
def build(d,std):
    c=sh([CC,'-w','-std='+std,'a.cpp','-o','x'],d)
    if c.returncode: return 'NOBUILD '+' | '.join(l[:170] for l in c.stderr.splitlines() if 'error' in l)[:400]
    return sh(['./x'],d).returncode
def verify(r,std,pre,post,rule):
    if r.exists(): shutil.rmtree(r)
    for d,t in(('pre',pre),('post',post)): (r/d).mkdir(parents=True); (r/d/'a.cpp').write_text(t)
    (r/'rule.txt').write_text(rule+'\n')
    v0,v1=build(r/'pre',std),build(r/'post',std)
    cdb=r/'cdb.json'; cdb.write_text(json.dumps([{'directory':str(r/'pre'),'file':'a.cpp','command':f'{CC} -std={std} -I. -c a.cpp'}]))
    a=sh([slip,'parse','-j','1','--db',cdb,'--store','store','--owned','pre'],r)
    plan=next((l[5:].strip() for l in a.stdout.splitlines() if l.startswith('plan ')),None)
    if plan is None: return v0,v1,'PARSE '+(a.stdout+a.stderr)[-300:],[]
    b=sh([slip,'declare','-j','1','--plan',plan,'--from','rule.txt','--out','rules.out','--store','store','--owned','pre','--root','pre','--post','post'],r)
    if b.returncode: return v0,v1,'DECLARE '+(b.stdout+b.stderr)[-300:],[]
    c=sh([slip,'verify','-j','1','--plan',plan,'--declared','rules.out','--root','pre','--post','post','--store','store','--report','rep.json'],r)
    if not (r/'rep.json').exists(): return v0,v1,'NOREPORT '+(c.stdout+c.stderr)[-400:],[]
    v=json.loads((r/'rep.json').read_text()); f=[f"{g.get('kind')} {g.get('name')} field={g.get('field')}"+(f" cause={g['cause']}" if g.get('cause') else '') for g in v.get('findings',{}).get('groups',[])]
    if v.get('agreement',{}).get('stale'): f.append('stale '+json.dumps(v['agreement']['stale'])[:200])
    res=v['verdict']+(' (by outcome)' if v.get('observers',{}).get('verified_by_outcome') else '')
    if c.returncode==4 and not f: f=[l[:260] for l in (c.stdout+c.stderr).splitlines() if re.search(r'error|never|crash|incomplete|cause',l)][:5]+[l[:200] for l in (a.stdout+a.stderr).splitlines() if 'error' in l][:3]
    if not os.environ.get('KEEP'): shutil.rmtree(r/'store',ignore_errors=True)
    return v0,v1,res,f
def one(n):
    c=P[n]; out=[]
    if isinstance(c,dict): runs=[('wrong',c['pre'],c['post'],c.get('rule','')),*([('right',c['rpre'],c['rpost'],c.get('rrule',''))] if 'rpre' in c else [])]; std=c.get('std','c++20')
    else:
        H,A,B,U=c[:4]; std=c[4] if len(c)>4 else 'c++20'; pre=H+A+U+B+M; runs=[('wrong',pre,H+B+U+A+M,'')]
        if re.search(r'namespace a\b',pre): runs.append(('right',pre,re.sub(r'\ba\b','c',pre),'relocate a => ::c'))
    for k,p,q,rule in runs:
        v0,v1,res,f=verify(W/f'{n}-{k}',std,p,q,rule)
        ok=isinstance(v0,int) and isinstance(v1,int)
        tag=('BAD PROGRAM' if not ok or (k=='wrong' and v0==v1) or (k=='right' and v0!=v1) else 'HOLE' if k=='wrong' and res.startswith('verified') else 'compared' if k=='wrong' and res=='not_verified' and any(x.startswith(('changed','derived_changed','removed','added','derived_only')) for x in f) else 'ok' if k=='right' and res.startswith('verified') else 'LOOK')
        out.append(f'{tag:11} {n:30} {k:5} {v0}->{v1}  {res}'); out+=['              '+x[:230] for x in f[:40]]
    return '\n'.join(l.rstrip() for l in out)
if __name__=='__main__':
    ns=[n for n in P if not sys.argv[4:] or any(n==x or (x.endswith('*') and n.startswith(x[:-1])) for x in sys.argv[4:])]
    def safe(n):
        try: return one(n)
        except Exception as x: return f'RUNNER {n} {x!r}'
    with ThreadPoolExecutor(6) as ex:
        for t in ex.map(safe,ns): print(t,flush=True)
