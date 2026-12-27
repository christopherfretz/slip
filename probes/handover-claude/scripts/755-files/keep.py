# keep.py <builds> <stds>: an entity is held (by a stay: a read-only macro body names it; or its opening is a read-only macro); its own text names what moves
import subprocess,os,json,shutil,sys
S={'s3e':'$BUILD/755-scratch/slip-s3e','hold5':'$BUILD/755-scratch/slip-hold5','main':'$BUILD/764-scratch/slip-main-daaebf90b6','k':'$BUILD/755-scratch/slip-k-fae338ff34-a6a2e9248a'}
Hd='template <class T> int helper(T t) { return int(sizeof(t)) + 1; }\n'
Bd={ # name: (declared before K, K, call of K)
 'dep-int':(Hd,'template <class T> struct K { int f(T t) { return helper(t); } };','K<int>{}.f(3)'),
 'dep-own':('struct X { int n = 6; };\ninline int helper(const X& x) { return x.n; }\n','template <class T> struct K { int f(T t) { return helper(t); } };','K<legacy::X>{}.f(legacy::X{})'),
 'dep-std':('template <class T> int helper(const std::vector<T>& v) { return int(v.size()) + 5; }\n','template <class T> struct K { int f(T t) { return helper(t); } };','K<std::vector<int>>{}.f({})'),
 'nondep':('inline int helper(int i) { return i + 1; }\n','template <class T> struct K { int f(T t) { return helper(3) + int(sizeof(t)); } };','K<int>{}.f(3)'),
 'plain':('inline int helper(int i) { return i + 1; }\n','struct K { int f(int t) { return helper(t); } };','K{}.f(3)'),
 'type':('struct A { int n = 6; };\n','struct K { int f(int t) { A a; return a.n + t; } };','K{}.f(3)'),
 'fnptr':(Hd,'template <class T> struct K { int f(T t) { int (*p)(T) = helper; return p(t); } };','K<int>{}.f(3)'),
}
P={}
for n,(pre,k,call) in Bd.items():
  inc='#include <vector>\n' if 'std::' in pre else ''
  use=call.replace('K','legacy::K',1)
  P['stay-'+n]=(f'#pragma once\n#define MK() (legacy::{call})\n',f'{inc}#include "dep/d.h"\nnamespace legacy {{\n{pre}{k}\nstruct V {{ int v = 1; }};\n}}\nint main() {{ legacy::V v; return MK() + v.v; }}\n')
  P['open-'+n]=('#pragma once\n#define NS_OPEN namespace legacy {\n#define NS_CLOSE }\n',f'{inc}#include "dep/d.h"\nnamespace legacy {{\n{pre}struct V {{ int v = 1; }};\n}}\nNS_OPEN\n{k}\nNS_CLOSE\nint main() {{ legacy::V v; return {use} + v.v; }}\n')
M={'engine':['--judged-control','--judge-rounds','40'],'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
only=os.environ.get('ONLY')
def val(d,s):
    o=[]
    for c in('clang++-19','g++-13'):
        r=subprocess.run([c,'-std='+s,'-I'+d,d+'/own/a.cpp','-o',d+'/x'],capture_output=True); o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
def find(o,k):
  if isinstance(o,dict):
    if k in o: yield o[k]
    for v in o.values(): yield from find(v,k)
  elif isinstance(o,list):
    for v in o: yield from find(v,k)
for std in sys.argv[2].split(','):
 for n,(dt,t) in P.items():
  if only and only not in n: continue
  for b in sys.argv[1].split(','):
   for m,a in M.items():
    d=f'$BUILD/755-scratch/w/keep/{std}-{n}-{b}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep'); open(d+'/dep/d.h','w').write(dt); open(d+'/own/a.cpp','w').write(t)
    json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
    v=val(d,std); r=subprocess.run([S[b],'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=env,capture_output=True,text=True)
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    af=None
    if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); af=val(d,std)
    st=[(sorted({u['reason'] for u in x['units']}),[u['name'] for u in x['units']]) for s in find(q,'stays') for x in s]
    print(std,n,b,m,q.get('stop_reason') or r.stderr[-120:],v,'->',af,'stays',st,'WRONG' if af and af!=v else '',flush=True)
