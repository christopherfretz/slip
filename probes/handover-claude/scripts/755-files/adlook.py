import subprocess,os,json,shutil,sys
B={'477':'$BUILD/target/726/release/slip','s3e':'$BUILD/755-scratch/slip-s3e','main':'$BUILD/764-scratch/slip-main-daaebf90b6','mut':'$BUILD/755-scratch/slip-adlmut'}
B['look']='$BUILD/755-scratch/slip-look'
if len(sys.argv)>1: B={k:B[k] for k in sys.argv[1].split(',')}
ONLY=os.environ.get('ONLY','').split(',') if os.environ.get('ONLY') else None
STD=(sys.argv[2] if len(sys.argv)>2 else 'c++17').split(',')
J='''#pragma once
#include "dep/d.h"
#include <type_traits>
namespace legacy { struct Ref { int n = 3; };
namespace json { template <class T> struct Opt { T t; };
class Value; template <class T> Value toJSON(const Opt<T>& o);
class Value { public: int k = 0;
  Value(const Ref& r) : k(r.n) {}
  Value(int i) : k(i) {}
  template <class T, class = std::enable_if_t<std::is_same_v<Value, decltype(toJSON(*(const T*)nullptr))>>, Value* = nullptr>
  Value(const T& v) : Value(toJSON(v)) {}
};
template <class T> Value toJSON(const Opt<T>& o) { return Value(int(o.t) + 1); }
} }
'''
P={'adl':{'own/j.h':J,'own/a.cpp':'#include "own/j.h"\nusing namespace legacy;\nint main() { Ref r; json::Value v(r); json::Value w(json::Opt<int>{4}); return v.k * 10 + w.k; }\n'},
 'two':{'own/a.cpp':'#include "dep/d.h"\n#include "own/b.h"\nusing namespace legacy;\nnamespace legacy { int f() { return 7; } }\n#include "own/x.inc"\nint main() { return B{}.v + g(); }\n','own/b.h':'#pragma once\nnamespace legacy { struct B { int v = 1; }; int g(); int f(); }\n','own/x.inc':'using namespace legacy;\nnamespace legacy { int g() { return f(); } }\n'},
 'twosame':{'own/a.cpp':'#include "dep/d.h"\n#include "own/b.h"\nusing namespace legacy;\nnamespace legacy { int f() { return 7; } }\nusing namespace legacy;\nnamespace legacy { int g() { return f(); } }\nint main() { return B{}.v + g(); }\n','own/b.h':'#pragma once\nnamespace legacy { struct B { int v = 1; }; int g(); int f(); }\n'}}
D={'comment':'#pragma once\n// namespace acme\n','empty':'#pragma once\nnamespace acme { }\n','member':'#pragma once\nnamespace acme { struct Z; }\n'}
M={'engine':['--judged-control','--judge-rounds','40'],'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'; env.setdefault('SLIP_MUT_ADL','set')
def val(d,s):
    o=[]
    for c in('clang++-19','g++-13','g++-14'):
        r=subprocess.run([c,'-std='+s,'-I'+d,d+'/own/a.cpp','-o',d+'/x'],capture_output=True); o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
for std in STD:
 for n,fs in P.items():
  if ONLY and n not in ONLY: continue
  for dn,dt in D.items():
   for b,S in B.items():
    for m,a in M.items():
     d=f'$BUILD/755-scratch/w/adl-'+os.environ['SLIP_MUT_ADL'].replace(',','')+f'/{std}-{n}-{dn}-{b}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep'); open(d+'/dep/d.h','w').write(dt)
     for f,t in fs.items(): open(d+'/'+f,'w').write(t)
     json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
     v=val(d,std); r=subprocess.run([S,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=env,capture_output=True,text=True)
     p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
     af=None
     if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); af=val(d,std)
     print(std,n,dn,b,m,q.get('stop_reason') or r.stderr[-160:],v,'->',af,'patchlines',p.count('\n'),'WRONG' if af and af!=v else '',flush=True)
