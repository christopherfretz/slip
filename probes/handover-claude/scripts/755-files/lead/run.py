import subprocess,os,json,shutil
S='$BUILD/753-scratch/slip-main'
DEP='#pragma once\nnamespace acme { template <class T> constexpr int to_u(T *) { return 50; } }\n'
OWN='#include "dep/d.h"\nnamespace legacy { enum E { A }; template <class T> constexpr int to_u(T) { return 7; } }\ntemplate <class T> int use(T v) { return to_u(v); }\n%s\nint main() { return 0 LATER; }\n'
P={'uninst':(DEP,''),'inst':(DEP,'int now() { return use((legacy::E *)nullptr); }'),'norival':('#pragma once\n','')}
M={'ordinary':[], 'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d,std,ns):
    o=[]
    for c in('clang++-19','g++-13'):
        r=subprocess.run([c,'-std='+std,'-I'+d,'-DLATER=+use((%s::E *)nullptr)'%ns,d+'/own/a.cpp','-o',d+'/x'],capture_output=True)
        o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
def walk(j,p=''):
    if isinstance(j,dict):
        for k,v in j.items(): yield from walk(v,p+'/'+k)
    elif isinstance(j,list):
        for v in j: yield from walk(v,p+'[]')
    else: yield p,j
for std in('c++17','c++20','c++23'):
  for n,(dep,x) in P.items():
    for m,a in M.items():
      d=f'$BUILD/scratch/w755u/w/{std}-{n}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
      open(d+'/dep/d.h','w').write(dep); open(d+'/own/a.cpp','w').write(OWN%x)
      json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-DLATER=','-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
      v=val(d,std,'legacy')
      r=subprocess.run([S,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=env,capture_output=True,text=True)
      open(d+'/out','w').write(r.stdout+r.stderr)
      p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
      q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
      af=None
      if p:
        t=subprocess.run(['patch','-s','-p0','-i','p'],cwd=d,capture_output=True,text=True); af=val(d,std,'acme') if t.returncode==0 else 'patch?'
      hints=[(k,w) for k,w in walk(q) if any(s in (k+str(w)).lower() for s in('instantiat','unjudged','released','assum','note')) and w not in(0,'',None)]
      print(std,n,m,'rc',r.returncode,q.get('stop_reason'),'pub',bool(p),'before',v,'after',af,hints[:5],flush=True)
