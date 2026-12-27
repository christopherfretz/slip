"""The two satisfaction causes of the C++23 closure: row-unresolved and no-account. u: smallest; w: a captured name beside the finding. C++20 and C++23, no reflection."""
from progs_main import MAIN
P={}
D='''#pragma once
namespace mason { struct Dep { char c[2]; }; template<class T> int pick(T) { return 50; } template<class T> constexpr int num = 50; struct Tag { int foo; }; template<class T> void helper(T) {} }
struct Dep { char c[1]; }; template<class T> int pick(T) { return 7; } template<class T> constexpr int num = 7;
'''
def add(n,ns,g,right=[],pre='',wrong=None):
    for s in('20','23'):
        P[f'{n}-{s}']=dict(f={'m.cpp':'#include "dep.h"\n'+pre+'namespace @N@ {\n'+ns+'\n}\nint g() { using namespace @N@; '+g+' }\n'+MAIN},ro={'dep.h':D},std={'m.cpp':'c++'+s},right=[('m.cpp',a,b) for a,b in right],wrong={'captured':[('m.cpp',b,a) for a,b in right]} if right else {})
F='template<class T> concept C = requires(T t) { t.foo(); };'
add('u0-control-satisfied','struct A { void foo(); }; '+F,'return C<A> ? 7 : 50;')
add('u1-unresolved','struct A { }; '+F,'return C<A> ? 50 : 7;')
add('u2-unresolved-readonly-like','struct A { };','return C<A> ? 50 : 7;',pre=F+'\n')
add('u3-no-account-function','struct A { }; template<class T> concept S = sizeof(T) > 0; int f(S auto) { return 7; }','return f(A());')
add('u4-no-account-constructor','struct A { }; template<class T> concept S = sizeof(T) > 0; struct R { int v; R(S auto) : v(7) {} };','return R(A()).v;')
add('u5-no-account-control','struct A { }; template<class T> concept S = sizeof(T) > 0; template<S T> int f(T) { return 7; }','return f(A());')
add('u6-no-account-spaceship','struct A { int v; template<class T> friend struct X; }; template<class T> concept S = sizeof(T) > 0; template<class T> struct W { T v; auto operator<=>(const W &) const requires S<T> = default; };','return W<int>{1} == W<int>{1} ? 7 : 50;',pre='#include <compare>\n')
add('u7-no-account-lambda','struct A { }; template<class T> concept S = sizeof(T) > 0;','return [](S auto) { return 7; }(A());')
# wrong names beside the unresolved row
X='struct A { }; '
add('w1-size-in-concept',X+'template<class T> concept C = requires(T t) { t.foo(); } || sizeof(Dep) == 1;','return C<A> ? 7 : 50;',[('sizeof(Dep)','sizeof(::Dep)')])
add('w2-dependent-call-in-concept',X+'template<class T> concept C = requires(T t) { t.foo(); } || sizeof(char[60 - num<T>]) == 53;','return C<A> ? 7 : 50;',[('num<T>','::num<T>')])
add('w3-in-requires-clause',X+F+' template<class T> requires (!C<T> && sizeof(Dep) == 1) int f(T) { return 7; } int f(...) { return 50; }','return f(A());',[('sizeof(Dep)','sizeof(::Dep)')])
add('w4-call-beside',X+F+' template<class T> int f(T t) { if constexpr (C<T>) return 0; else return pick(t); }','return f(A());',[('pick(t)','::pick(t)')])
add('w5-after-failing-requirement',X+'template<class T> concept C = requires(T t) { t.foo(); sizeof(Dep); }; ','return C<A> ? 50 : 7;',[('sizeof(Dep)','sizeof(::Dep)')])
add('w6-unresolved-becomes-found',X+'template<class T> concept C = requires(T t) { helper(t); };','return C<int> ? 50 : 7;')
add('w7-tag-type-in-requirement',X+'template<class T> constexpr bool one = sizeof(T) == 1; template<class T> concept C = requires(T t) { t.foo(); } || one<Dep>;','return C<A> ? 7 : 50;',[('one<Dep>','one< ::Dep>')])
add('w8-found-hidden-by-vla',X+'template<class T> concept C = requires(T t) { helper(t); };','int n = 1; int a[n]; a[0] = 0; return a[0] + (C<int> ? 50 : 7);')
# beside the missing account
S='struct A { }; template<class T> concept S = sizeof(T) > 0; '
add('x1-size-in-abbreviated',S+'template<class T> concept Q = sizeof(Dep) == 1; int f(Q auto) { return 7; } int f(...) { return 50; }','return f(A());',[('sizeof(Dep)','sizeof(::Dep)')])
add('x2-requires-on-abbreviated',S+'int f(S auto x) requires (sizeof(Dep) == 1) { return 7; } int f(...) { return 50; }','return f(A());',[('sizeof(Dep)','sizeof(::Dep)')])
add('x3-dependent-in-abbreviated',S+'int f(S auto x) requires (num<decltype(x)> == 7) { return 7; } int f(...) { return 50; }','return f(A());',[('num<decl','::num<decl')])
add('x4-body-beside',S+'int f(S auto x) { return pick(x); }','return f(A());',[('pick(x)','::pick(x)')])
add('x5-constrained-argument',S+'template<class T, class U> concept Z = sizeof(U) == 1; int f(Z<Dep> auto) { return 7; } int f(...) { return 50; }','return f(A());',[('Z<Dep>','Z< ::Dep>')])
# one edited unit that includes a standard header, C++20/23: which causes verify gives (libstdc++ 14 through g++-14's paths, no reflection)
H=['memory','format','vector','compare','ranges','string']
def hdr(h): 
    for s in('20','23'):
        P[f'h-{h}-{s}']=dict(f={'m.cpp':f'#include <{h}>\n'+'namespace @N@ {\ninline int f() { return 7; }\n}\nint g() { return @N@::f(); }\n'+MAIN},std={'m.cpp':'c++'+s})
for h in H: hdr(h)
