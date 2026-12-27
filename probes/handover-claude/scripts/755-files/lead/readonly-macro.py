import subprocess,os,json,shutil
B={'main22edb':('$BUILD/753-scratch/slip-main',1),'477':('$BUILD/target/726/release/slip',1),'477+hold':('$BUILD/755-scratch/slip-hold5',1)}
MAC='#pragma once\n#define MK() (legacy::B{}.m())\n'
P={'glob-tmpl':'#include "dep/d.h"\nnamespace legacy { struct B { int m() { return 4; } }; struct V { int v = 0; }; }\ntemplate <class T> struct C { int g() { return MK(); } };\nint main() { legacy::V v; return C<int>{}.g() + v.v; }\n',
   'glob-fn':'#include "dep/d.h"\nnamespace legacy { struct B { int m() { return 4; } }; struct V { int v = 0; }; }\nint g() { return MK(); }\nint main() { legacy::V v; return g() + v.v; }\n'}
M={'engine':['--judged-control','--judge-rounds','40'],'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d,s):
    o=[]
    for c in('clang++-19','g++-13'):
        r=subprocess.run([c,'-std='+s,'-I'+d,d+'/own/a.cpp','-o',d+'/x'],capture_output=True); o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
for std in('c++20','c++23'):
 for n,t in P.items():
  for b,(S,cw) in B.items():
   for m,a in M.items():
    d=f'$BUILD/scratch/w463t/w/{std}-{n}-{b}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep'); open(d+'/dep/d.h','w').write(MAC); open(d+'/own/a.cpp','w').write(t)
    json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
    v=val(d,std); r=subprocess.run([S,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=env,capture_output=True,text=True)
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    af=None
    if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); af=val(d,std)
    s=open(d+'/own/a.cpp').read() if p else ''
    print(std,n,b,m,q.get('stop_reason') or r.stderr[-120:],v,'->',af,'| V moved' if 'acme::V' in s else '','| B stays' if p and 'legacy::B' in s+MAC and 'struct B' in s.split('namespace acme')[0] else '','WRONG' if af and af!=v else '',flush=True)
