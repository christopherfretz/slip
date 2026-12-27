# rev.py <builds> <stds>: kind 35 in both directions, and its price
import re
src=open('$BUILD/755-scratch/keep.py').read()
a,b=src.split("P={}\n",1); b=b.split("M={'engine'",1)[1]
P={}
O='#pragma once\n#define NS_OPEN namespace legacy {\n#define NS_CLOSE }\n'
def prog(kept_first,body,main): return f'#include "dep/d.h"\n{body}\nint main() {{ {main} }}\n'
hT='template <class T> int helper(T t) { return int(sizeof(t)) + 1; }'
hX='inline int helper(const X& x) { return x.n; }'
K='template <class T> struct K { int f(T t) { return helper(t); } };'
X='struct X { int n = 6; };'
V='struct V { int v = 1; };'
kept=lambda s:f'NS_OPEN\n{s}\nNS_CLOSE\n'
mv=lambda s:f'namespace legacy {{\n{s}\n}}\n'
# reverse: the candidate stays, the holder K moves
P['rev-int']=(O,prog(1,kept(hT)+mv(K+V),'legacy::V v; return legacy::K<int>{}.f(3) + v.v;'))
P['rev-own-stays']=(O,prog(1,kept(X+hX)+mv(K+V),'legacy::V v; return legacy::K<legacy::X>{}.f(legacy::X{}) + v.v;'))          # argument's class stays with helper: ADL finds it
P['rev-own-moves']=(O,prog(1,mv(X)+kept(hX)+mv(K+V),'legacy::V v; return legacy::K<legacy::X>{}.f(legacy::X{}) + v.v;'))   # argument's class moves
P['rev-two']=(O,prog(1,kept('inline int helper(int i) { return i + 1; }')+mv('inline int helper(long i) { return 40; }\n'+K+V),'legacy::V v; return legacy::K<int>{}.f(3) + v.v;')) # a worse candidate moves with K: silent change if helper(int) is lost
# price: holder stays, candidate moves, and it is right today
P['price-own-adl']=(O,prog(1,mv(X+hX+V)+kept(K),'legacy::V v; return legacy::K<legacy::X>{}.f(legacy::X{}) + v.v;'))      # = open-dep-own: ADL finds acme::helper at the instantiation
P['price-uninst']=(O,prog(1,mv(hT+V)+kept(K),'legacy::V v; return int(sizeof(legacy::K<int>)) + v.v;'))                    # f never instantiated
P['price-other']=(O,prog(1,mv(X+hX+V)+kept('inline int helper(int i) { return i + 1; }\n'+K),'legacy::V v; return legacy::K<int>{}.f(3) + v.v;')) # the moved candidate is never chosen
P['price-std']=(O.replace('#pragma once\n','#pragma once\n#include <vector>\nnamespace dep { struct D { int d = 4; }; inline int helper(const D& x) { return x.d; } }\n'),prog(1,mv(X+hX+V)+kept(K),'legacy::V v; return legacy::K<dep::D>{}.f(dep::D{}) + v.v;')) # chosen in a dependency by ADL, own candidate moves
P={k:v for k,v in P.items() if k=='price-std'}
exec(a+"M={'engine'"+b.replace('w/keep/','w/revm/'))
