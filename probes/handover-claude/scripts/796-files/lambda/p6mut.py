# smallest programs: a constrained template of the destination is newly considered for a call; "right" it drops out, "wrong" it is chosen. Only the place of the call varies.
import sys; exec(open('$BUILD/f7/hv/progs.py').read().split("if __name__")[0])
W+="-p6m"
DEP='''#pragma once
namespace acme {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
template <class T, class = typename when<sizeof(T) == %s>::type> constexpr int pick(T, int) { return 2; }
}
'''
OWN='#pragma once\n#include "dep/h.h"\nnamespace legacy {\nstruct A { char c; };\nconstexpr int pick(A, long) { return 1; }\n%s\n}\n'
C={
 'plain': ('inline int f() { return pick(A{}, 1); }','legacy::f()'),
 'lambda': ('inline int f() { return [] { return pick(A{}, 1); }(); }','legacy::f()'),
 'lambda-init': ('inline int f() { return [x = pick(A{}, 1)] { return x; }(); }','legacy::f()'),
 'genlambda': ('inline int f() { return [](auto) { return pick(A{}, 1); }(0); }','legacy::f()'),
 'lambda-tmpl': ('template <class T> int f() { return [] { return pick(T{}, 1); }(); }','legacy::f<legacy::A>()'),
 'lambda-nsvar': ('inline int v = [] { return pick(A{}, 1); }();','legacy::v'),
 'local-class': ('inline int f() { struct L { int g() { return pick(A{}, 1); } }; return L{}.g(); }','legacy::f()'),
 'ns-var': ('inline int v = pick(A{}, 1);','legacy::v'),
 'member-init': ('struct M { int m = pick(A{}, 1); };','legacy::M{}.m'),
 'static-member': ('struct M { static constexpr int m = pick(A{}, 1); };','(int)legacy::M::m'),
 'enum': ('enum E { E1 = pick(A{}, 1) };','(int)legacy::E1'),
 'bound': ('struct M { char a[pick(A{}, 1)]; };','(int)sizeof(legacy::M)'),
 'defarg': ('inline int f(int a = pick(A{}, 1)) { return a; }','legacy::f()'),
 'ctor-init': ('struct M { int m; M() : m(pick(A{}, 1)) {} };','legacy::M{}.m'),
 'assert': ('static_assert(pick(A{}, 1) > 0);','legacy::pick(legacy::A{}, 1)'),
 'localvar': ('inline int f() { int x = pick(A{}, 1); return x; }','legacy::f()'),
 'local-static': ('inline int f() { static int x = pick(A{}, 1); return x; }','legacy::f()'),
 'local-cond': ('inline int f() { if (int x = pick(A{}, 1)) return x; return 0; }','legacy::f()'),
 'local-tmpl': ('template <class T> int f() { int x = pick(T{}, 1); return x; }','legacy::f<legacy::A>()'),
 'local-member': ('struct M { int g() { int x = pick(A{}, 1); return x; } };','legacy::M{}.g()'),
 'targ': ('template <int N> struct V { static constexpr int v = N; }; using Q = V<pick(A{}, 1)>;','(int)legacy::Q::v'),
}
for n,(o,m) in C.items():
    for k,c in (('right','99'),('wrong','1')):
        if a and n+'-'+k not in a and k not in a and n not in a: continue
        for s in S: run(n+'-'+k,{'dep/h.h':DEP%c,'own/t.h':OWN%o,'own/m.cpp':'#include "own/t.h"\nint main() { return %s; }\n'%m},s)
