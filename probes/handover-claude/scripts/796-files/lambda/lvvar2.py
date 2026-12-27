# one thing at a time: when is `int x = pick(A{}, 1);` refused on main
import sys; exec(open('$BUILD/f7/hv/progs.py').read().split("if __name__")[0])
W+='-lvw'
D='''#pragma once
namespace %s {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
%s
}
'''
T='template <class T, class = typename when<sizeof(T) == 99>::type> constexpr int pick(T, int) { return 2; }'
O='#pragma once\n#include "dep/h.h"\nnamespace legacy {\nstruct A { char c; };\nconstexpr int pick(A, long) { return 1; }\n%s\n}\n'
F='inline int f() { int x = pick(A{}, 1); return x; }'
def P(dep=T,ns='acme',own=O,f=F,main='legacy::f()',pre='',cpp=None):
    r={'dep/h.h':D%(ns,dep),'own/t.h':own%f,'own/m.cpp':'#include "own/t.h"\n%sint main() { return %s; }\n'%(pre,main)}
    if cpp: r['own/f.cpp']=cpp
    return r
Q={
 'base': P(),
 'dest-empty': P(ns='other'),
 'dest-populated-no-pick': P(dep='template <class T> constexpr int other(T, int) { return 2; }'),
 'dep-pick-not-template': P(dep='struct Z {}; constexpr int pick(Z, int) { return 2; }'),
 'dep-pick-unconstrained': P(dep='template <class T> constexpr int pick(T *, int) { return 2; }'),
 'dep-pick-sfinae-return': P(dep='template <class T> constexpr typename when<sizeof(T) == 99>::type pick(T, int) { return 2; }'),
 'qualified': P(f=F.replace('pick(','legacy::pick(')),
 'paren-no-adl': P(f=F.replace('pick(A','(pick)(A')),
 'direct-return': P(f='inline int f() { return pick(A{}, 1); }'),
 'assign-later': P(f='inline int f() { int x; x = pick(A{}, 1); return x; }'),
 'not-inline': P(own=O.replace('%s','int f();\n%s'),f='',main='legacy::f()',pre='namespace legacy { int f() { int x = pick(A{}, 1); return x; } }\n'),
 'int-arg': P(own=O.replace('pick(A, long)','pick(char, long)'),f=F.replace('A{}',"'a'")),
 'two-calls': P(f='inline int f() { int x = pick(A{}, 1); return x + pick(A{}, 1) - 1; }'),
 'arg-class-of-dest': P(dep='struct S { char c; }; '+T,own=O.replace('pick(A, long)','pick(acme::S, long)'),f=F.replace('A{}','acme::S{}')),
 'operator': P(dep='template <class T, class = typename when<sizeof(T) == 99>::type> constexpr int operator|(T, T) { return 2; }',own=O.replace('constexpr int pick(A, long)','constexpr int operator|(A, A)'),f=F.replace('pick(A{}, 1)','A{} | A{}')),
 'enum-operator': P(dep='template <class T, class = typename when<sizeof(T) == 99>::type> constexpr int operator|(T, T) { return 2; }',own='#pragma once\n#include "dep/h.h"\nnamespace legacy {\nenum K : unsigned { k1 = 1, k2 = 0 };\n%s\n}\n',f='inline int f() { unsigned x = k1 | k2; return (int)x; }'),
}
def stay(which):
    r=P(); L={'A':'struct A { char c; };','pick':'constexpr int pick(A, long) { return 1; }'}
    keep=L['A'] if which=='A' else L['A']+chr(10)+L['pick']
    r['dep/l.h']='#pragma once\nnamespace legacy {\n%s\n}\n'%keep
    o=r['own/t.h'].replace('#include "dep/h.h"\n','#include "dep/h.h"\n#include "dep/l.h"\n').replace(L['A']+'\n','')
    if which!='A': o=o.replace(L['pick']+'\n','')
    r['own/t.h']=o; return r
Q['A-stays']=stay('A'); Q['A-and-pick-stay']=stay('pick')
MODES={'engine':('--judged-control','--judge-rounds','30'),'ladders':('--site-ladders','--max-rounds','30'),'plain':()}
if a and a[0]=='modes':
    for m,fl in MODES.items():
        for s in S: run('base@'+m,Q['base'],s,fl)
    sys.exit()
for n in Q:
    if a and n not in a: continue
    for s in S: run(n,Q[n],s)
