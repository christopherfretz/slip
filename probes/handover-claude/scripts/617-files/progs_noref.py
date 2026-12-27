"""Search against WP-609's gate WITHOUT reflection: a node verify cannot write (or may not), next to a captured name; the name after it, INSIDE it, in another function, in an operand unit, and where only an identity changes. C++20 and C++23."""
from progs_main import MAIN
P={}
D='#pragma once\nnamespace mason { struct Dep { char c[2]; constexpr int k() const noexcept(false) { return 50; } }; inline int free1() { return 50; } struct Nowhere { int z; }; }\nstruct Dep { char c[1]; constexpr int k() const noexcept { return 7; } };\ninline int free1() { return 7; }\n'
T='template<class T> struct TT { static int *id() { static int n; return &n; } };\ntemplate<class T, class U> inline constexpr bool same = false;\ntemplate<class T> inline constexpr bool same<T, T> = true;\ninline void cl(int *) {}\n'
def add(n,body,inside='',use='Dep',right='::Dep',stds=('c++20','c++23'),pre='',dep=D,flags=[]):
    for s in stds:
        P[f'{n}-{s[3:]}']=dict(f={'m.cpp':'#include "dep.h"\n'+T+pre+'namespace @N@ { '+inside+' int h() { '+body+' } }\nint g() { return @N@::h(); }\n'+MAIN},ro={'dep.h':dep},std={'m.cpp':s},right=[('m.cpp','{ '+inside+' int h() { '+body,('{ '+inside+' int h() { '+body).replace('@@',''))],flags=flags,use=use,rightuse=right)
U={'vla':'int n = 2; int a[n]; a[0] = 0; int z = a[0];','elab':'struct Nowhere *p = 0; int z = p != 0;','stmtexpr':'int z = ({ int q = 0; q; });','asm':'int z = 0; asm("" : "+r"(z));','attr-unknown':'[[vendor::thing(1)]] int z = 0;','cleanup':'__attribute__((cleanup(cl))) int z = 0;','labeladdr':'int z = 0; void *t = &&l; goto *t; l: ;','vector':'typedef int v4 __attribute__((vector_size(16))); v4 v = {}; int z = v[0];','int128':'__int128 w = 0; int z = w;','ptr-to-vla':'int n = 2; int a[2][2] = {}; int (*q)[n] = a; int z = q[0][0];'}
for u,t in U.items():
    add(f'a-{u}-after',t+' return z + Dep().k();')
    add(f'b-{u}-signature',t+' return z + (sizeof(s(0)) == 1 ? 7 : 50);',inside='template<class I> auto s(I) -> decltype(Dep()) { return {}; }')
    add(f'c-{u}-identity',t+' return z + (TT<Dep>::id() == TT< ::Dep>::id() ? 7 : 50);',use='TT<Dep>',right='TT< ::Dep>')
# the wrong name inside the node
add('d-vla-bound','int n = Dep().k(); int a[n]; return sizeof a / sizeof(int);')
add('d-vla-bound-direct','int a[(int)sizeof(Dep) * free1()]; return sizeof a / sizeof(int) == 7 ? 7 : 50;',use='sizeof(Dep) * free1()',right='sizeof(::Dep) * ::free1()')
add('d-vla-bound-call','int a[free1()]; return sizeof a / sizeof(int);',use='free1',right='::free1')
add('d-vla-element','int n = 1; Dep a[n]; return sizeof a == 1 ? 7 : 50;')
add('d-ptr-vla-element','int n = 1; Dep (*a)[n] = 0; return sizeof *a == 1 ? 7 : 50;',use='Dep (*',right='::Dep (*')
add('d-ptr-vla-bound','int (*a)[free1()] = 0; return sizeof *a / sizeof(int);',use='free1',right='::free1')
add('d-vla-typedef','typedef int A[free1()]; return sizeof(A) / sizeof(int);',use='free1',right='::free1')
add('d-vla-in-template','return tf<0>();',inside='template<int I> int tf() { int a[free1()]; return sizeof a / sizeof(int); }',use='free1',right='::free1')
add('d-vla-param','int a[1][1] = {}; return pf(1, a);',inside='int pf(int n, int a[][1]) { int (*q)[free1()] = 0; return sizeof *q / sizeof(int); }',use='free1',right='::free1')
add('d-stmtexpr','return ({ Dep().k(); });')
add('d-asm-operand','int z; asm("movl %1, %0" : "=r"(z) : "r"(free1())); return z;',use='free1',right='::free1')
add('d-cleanup-function','int r = 1; { __attribute__((cleanup(cl2))) int *q = &r; } return r;',use='cl2',right='::cl2',dep='#pragma once\nnamespace mason { inline void cl2(int **p) { **p = 50; } }\ninline void cl2(int **p) { **p = 7; }\n')
add('d-vector-size','typedef char v __attribute__((vector_size(sizeof(Dep) * 8))); return sizeof(v) == 8 ? 7 : 50;')
add('d-aligned','__attribute__((aligned(sizeof(Dep) * 32))) char q; return __alignof__(q) == 32 ? 7 : 50;')
add('d-elab-names-it','struct Nowhere *p = 0; return TT<struct Nowhere>::id() == mason::idn() ? 50 : 7;',use='sizeof(Dep) *',dep='#pragma once\ntemplate<class T> struct TT; namespace mason { struct Nowhere; int *idn(); }\n',pre='int *mason::idn() { return TT<mason::Nowhere>::id(); }\n')
add('d-asm-label','return al();',inside='int al() __asm__("free_impl");',pre='extern "C" int free_impl() { return 7; }\n')
add('d-friend-template','return q.t;',inside='struct Q { template<class X> friend struct FT; private: int v = 0; public: int t = 7; } q;')
add('d-weak-alias','return wa();',use='Dep',inside='int wa() { return noexcept(Dep().k()) ? 7 : 50; }')
add('d-requires','return rq(0);',inside='template<class I> requires (sizeof(Dep) == sizeof(I) / 4) int rq(I) { return 7; } int rq(...) { return 50; }')
add('d-noexcept-spec','return noexcept(ns()) ? 7 : 50;',inside='void ns() noexcept(noexcept(Dep().k()));')
for n,p in P.items():
    u,r=p.pop('use'),p.pop('rightuse'); s=p['f']['m.cpp']; i=s.index('namespace @N@')+len('namespace @N@'); j=s.index('\nint g()'); blk=s[i:j]
    import re
    rb=blk.replace(u,r) if u!='Dep' else re.sub(r'(?<![:\w])Dep\b','::Dep',blk).replace('(::Dep','(::Dep').replace('<::','< ::')
    p['right']=[('m.cpp',blk,rb)] if rb!=blk else []; p['wrong']={}
