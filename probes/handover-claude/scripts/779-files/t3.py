import sys; sys.path.insert(0,'$BUILD/779-scratch')
import w636 as w
from concurrent.futures import ThreadPoolExecutor
SOLO='#include "dep/dep.h"\n#include "k.h"\nnamespace legacy {\nint solo() { return 0; }\nint zero() { return legacy::solo(); }\nint k() { return 3; }\n}\nint n() { return legacy::k(); }\n'
def solo(c,each,n):
    d,m=w.chain(c); d+='namespace legacy { namespace acme { int z(); } }\n'
    m=m.replace('dep.h"\n','dep.h"\n#include "k.h"\n',1)
    if each: m=m.replace('(); }','() + legacy::zero(); }').replace('n() + legacy::zero()','n()')
    return {'dep/dep.h':d,'k.h':'#pragma once\nnamespace legacy { int zero(); }\n','n.cpp':n,'m.cpp':m}
def costly(c):
    d,m=w.chain(c); m=m.replace('}\nint n();','int own() { return 0; }\n}\nint n();',1).replace('+ n();','+ n() + legacy::own();')
    return {'dep/dep.h':d,'m.cpp':m,'n.cpp':'namespace legacy { int f0(); int k() { return 2; } }\nnamespace other { namespace acme { int k(); } }\nint twice() { using namespace other; return legacy::f0(); }\nint n() { return legacy::k() + twice(); }\n'}
w.P.update(latest=solo(10,False,('namespace other { namespace acme { int z(); } }\n'+SOLO).replace('int n() { ','int n() { using namespace other; ')),one=solo(10,True,SOLO),most6=costly(6),most36=costly(36),most37=costly(37),old=w.base(10))
J=[(n,s,b,t) for n,bs in (('old',(8,3)),('latest',(8,5)),('one',(7,)),('most6',(9,))) for s in ('c++17','c++20','c++23') for b in bs for t in w.EXE]
if len(sys.argv)>1: J=[(n,'c++20',40,t) for n in ('most36','most37') for t in w.EXE]
with ThreadPoolExecutor(6) as ex:
    for a,r in ex.map(w.run,J): print(*a,*(r if isinstance(r,tuple) else (r,)),flush=True)
