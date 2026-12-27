# Twins of acc.py `adl`: what the DEPENDENCY's part of the destination adds. Destination `acme`, old root `legacy`.
import subprocess,os,json,shutil,sys
B={'main':'$BUILD/755-scratch/slip-rel-main','s3e':'$BUILD/755-scratch/slip-s3e','mut':'$BUILD/755-scratch/slip-adlmut'}
MUT=os.environ.get('MUT','set')
bs=sys.argv[1].split(','); STD=(sys.argv[2] if len(sys.argv)>2 else 'c++17').split(','); ONLY=os.environ.get('ONLY')
def prog(own_extra='',ctor2='  template <class T> Value(const T& v, ...) : k(50) {}\n',root_fn='',use='json::Value v(r);',dep_first=True):
    return f'''#include "dep/d.h"
#include <type_traits>
namespace legacy {{ struct Ref {{ int n = 3; }};
{root_fn}namespace json {{ class Value;
template <class T> struct Opt {{ T t; }}; template <class T> Value toJSON(const Opt<T>& o);
class Value {{ public: int k = 0;
  explicit Value(int i) : k(i) {{}}
  template <class T, class = std::enable_if_t<std::is_same_v<Value, decltype(toJSON(*(const T*)nullptr))>>, Value* = nullptr>
  Value(const T& v) : k(40) {{}}
{ctor2}}};
template <class T> Value toJSON(const Opt<T>& o) {{ return Value(int(o.t) + 1); }}
{own_extra}}} }}
using namespace legacy;
int main() {{ Ref r; {use} return v.k; }}
'''
H='#pragma once\n'
P={
 # nothing added: must publish once cured
 'base':(H+'namespace acme { }\n',prog()),
 'unrelated':(H+'namespace acme { struct Z; int other(int); }\n',prog()),
 # the dependency adds toJSON in the destination: after the move ADL from acme::Ref reaches it
 'viable-wrongret':(H+'namespace acme { template <class T> int toJSON(const T&) { return 9; } }\n',prog()),   # found, attempt fails before and after, another candidate
 'notviable':(H+'namespace acme { struct Q { }; int toJSON(Q*, int); }\n',prog()),                              # found, not viable
 'notviable1':(H+'namespace acme { struct Q { }; int toJSON(const Q&); }\n',prog()),
 # fails before, succeeds after: a dependency function that returns whatever is asked (the class is deduced from a dependent default)
 'succeeds':(H+'namespace acme { namespace json { class Value; } template <class T, class V = json::Value> V toJSON(const T&); }\n',prog()),
 # ambiguity: owned root function moves and the dependency has an equal one
 'ambiguous':(H+'namespace legacy { struct Ref; } namespace acme { template <class T> int toJSON(const T&); }\n',prog(root_fn='namespace json { class Value; }\ntemplate <class T> json::Value toJSON(const T& t);\n')),
 # succeeds before (own root toJSON), and the dependency's better candidate makes it fail after
 'fails-after':(H+'namespace acme { struct Any { template <class T> Any(const T&); }; template <class T> int toJSON(const T&); }\n',prog(root_fn='namespace json { class Value; }\ntemplate <class T, class = void> json::Value toJSON(const T& t);\n')),
 # an owned candidate in the ROOT that is found and gives the wrong type: route in the root, no dependency candidate (must publish if routes are equated)
 'rootroute':(H+'namespace acme { }\n',prog(root_fn='template <class T> int toJSON(const T&) { return 9; }\n')),
 'rootroute-dep':(H+'namespace acme { int toJSON(void*); }\n',prog(root_fn='template <class T> int toJSON(const T&) { return 9; }\n')),
}
M={'engine':['--judged-control','--judge-rounds','40'],'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20']}
if os.environ.get('MODES'): M={k:M[k] for k in os.environ['MODES'].split(',')}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d,s):
    o=[]
    for c in('clang++-19','g++-13'):
        r=subprocess.run([c,'-std='+s,'-I'+d,d+'/own/a.cpp','-o',d+'/x'],capture_output=True,text=True)
        o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'CE:'+next((l.split('error:')[1].strip()[:50] for l in r.stderr.split('\n') if 'error:' in l),'ld'))
    return o
for std in STD:
 for n,(h,t) in P.items():
  if ONLY and n not in ONLY.split(','): continue
  for b in bs:
   for m,a in M.items():
    d=f'$BUILD/755-scratch/w/twin/{std}-{n}-{b}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep'); open(d+'/dep/d.h','w').write(h); open(d+'/own/a.cpp','w').write(t)
    json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
    e=dict(env); 
    if b=='mut': e['SLIP_MUT_ADL']=MUT
    v=val(d,std)
    # the full move by hand, to know what C++ says about it
    f=d+'/hand'; os.makedirs(f+'/own'); shutil.copytree(d+'/dep',f+'/dep'); open(f+'/own/a.cpp','w').write(t.replace('legacy','acme')); hv=val(f,std)
    r=subprocess.run([B[b],'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=e,capture_output=True,text=True)
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    af=None
    if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); af=val(d,std)
    print(std,n,b+('+'+MUT if b=='mut' else ''),m,q.get('stop_reason') or r.stderr[-160:],'before',v,'full move',hv,'-> published',af,'WRONG' if af and af!=v else '',flush=True)
