"""The gate's programs (kinds of finding ordinary mode's publication gate does not count) with a right twin for each, C++17. sys -> msys."""
from r16 import P as Q
from rq import P as Q2
P={}
for n,v in Q.items(): P[n]=v
for n in ('vla','vla_param','local_def_in_tmpl','local_dtor'): P[n]=Q2[n]
# right twin: the class and the better overload are both in sys; the template stays in msys and is never better. Everything moves; the same overload is chosen.
def right(t):
    if 'struct R' in t: t=t.replace('struct R { }; ','').replace('namespace sys { inline int q5','namespace sys { struct R { }; inline int q5').replace('msys::R&','R&').replace('llvm::msys::R','llvm::sys::R')
    else: t=t.replace('struct E { int v; }; ','').replace('namespace sys { ','namespace sys { struct E { int v; }; ').replace('const msys::E&','const E&').replace('llvm::msys::E','llvm::sys::E')
    return t.replace('return 50;','return 7;').replace('{50}','{7}').replace('E&) { return false; }','E&) { return true; }').replace('inline int f(const E&) { return 0; }','inline char f(const E&) { return 0; }')
for n in list(P): r,f=P[n]; P[n+'_right']=(r,{**f,'m.cpp':right(f['m.cpp'])})
