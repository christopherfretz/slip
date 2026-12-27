"""pt.py <label> <slip> <stds,comma> <modes,comma> [name,name|all] : programs of progs.py; first the values as written and moved by hand, then the run, then the values of the own patch. env J"""
import sys,os,json,subprocess,shutil
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$BUILD/784r/ft'); from progs import P
label,S,stds,modes=sys.argv[1:5]; names=list(P) if len(sys.argv)<6 or sys.argv[5]=='all' else [n for n in P if any(n==x or (x.endswith('*') and n.startswith(x[:-1])) for x in sys.argv[5].split(','))]
O=f'$BUILD/784r/ft/{label}'; os.makedirs(O,exist_ok=True)
OPT={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def cc(std): return {'g++':['$BUILD/gcc16/g++-16'] if std=='26' else ['g++-13'],'clang':['clang++-19','--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/14']}
def val(dirn,std,which):
    x=dirn+f'/x-{which}'; r=subprocess.run([*cc(std)[which],'-std=c++'+std,'-w','-o',x,'a.cpp'],cwd=dirn,capture_output=True,text=True)
    if r.returncode: return 'rejects'
    return subprocess.run([x]).returncode
def one(a):
    n,std,mode=a; h,o,v0,v1=P[n]; d=f'{O}/{n}-{std}-{mode}'; shutil.rmtree(d,ignore_errors=True)
    for s in ('s','post'): os.makedirs(d+'/'+s+'/dep')
    t='#include "dep/shape.h"\n'+o if h else o
    for s,x in(('s',t),('post',t.replace('legacy','acme'))):
        open(f'{d}/{s}/a.cpp','w').write(x); open(f'{d}/{s}/dep/shape.h','w').write('#pragma once\n'+h)
    vals=[val(d+'/s',std,'g++'),val(d+'/post',std,'g++'),val(d+'/s',std,'clang'),val(d+'/post',std,'clang')]
    json.dump([dict(directory=d,file=d+'/s/a.cpp',arguments=['g++-13','-std=c++'+std,'-c',d+'/s/a.cpp'])],open(d+'/c.json','w'))
    p=subprocess.run(['nice','-n','10',S,'migrate','run','--db',d+'/c.json','--from','legacy','--to','acme','--owned',d+'/s','--readonly',d+'/s/dep','--closed-world','--store',d+'/st','-j','1','--summary',d+'/q','--patch',d+'/p','--relative-to',d+'/s',*OPT[mode]],env=env,capture_output=True,text=True,cwd=d)
    try: q=open(d+'/q').read(); r=json.loads(q)['stop_reason']
    except Exception: q=''; r='ERR '+(p.stderr or p.stdout)[-200:]
    pub='-'
    if os.path.exists(d+'/p') and os.path.getsize(d+'/p'):
        shutil.copytree(d+'/s',d+'/own'); subprocess.run(['patch','-p0','-s','-d',d+'/own'],input=open(d+'/p').read(),text=True,capture_output=True)
        pub=(val(d+'/own',std,'g++'),val(d+'/own',std,'clang')); 
    guard='kiln/var-template-ctad' in q or 'kiln/new-ctad' in q
    import re
    what=sorted(set(re.findall(r'"what": ?"([^"]+)"',q)))
    shutil.rmtree(d+'/st',ignore_errors=True)
    bad=''
    if pub!='-':
        for i in (0,1):
            if vals[2*i]!='rejects' and pub[i]!=vals[2*i]: bad=' !!! VALUE'
    if vals[0]!=v0 or (vals[1]!=(v0 if v1 is None else v1)): bad+=' (program: values not as meant)'
    return n,std,mode,r,vals,pub,guard,what,bad
with ThreadPoolExecutor(int(os.environ.get('J','4'))) as ex, open(f'{O}/all.jsonl','a') as f:
    for x in ex.map(one,[(n,s,m) for n in names for s in stds.split(',') for m in modes.split(',')]):
        f.write(json.dumps(x)+'\n'); f.flush(); n,std,mode,r,vals,pub,g,what,bad=x
        print(f'{n:22} {std} {mode} {r:20} written g {vals[0]} c {vals[2]} | moved g {vals[1]} c {vals[3]} | own patch {pub}{" GUARD" if g else ""} {"; ".join(what)[:160]}{bad}',flush=True)
