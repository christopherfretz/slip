"""Programs for the mutants of WP-625 that survived; run with CASES625=1 python3 p622.py ..."""
CASES={}
HELD='#pragma once\nnamespace legacy { struct B { static constexpr int k() { return 4; } }; }\n#define DEPK() B::k()\n'
Q='namespace legacy { template <int N> struct Q { enum class E { ea = N }; }; }\n'
OUT_Q='namespace q { template <int N> struct Q { enum class E { ea = N }; }; }\n'
AP='// apart\n// apart\n'
OTHER='namespace legacy { int other() { return 3; } }\n'
UNREL='namespace legacy { int unrelated() { return 0; } }\n'
def case(n,a,dep=HELD,more={},**k): CASES[n]={'files':{'dep/dep.h':dep,'a.cpp':'#include "dep/dep.h"\n'+a,'b.cpp':OTHER,**more},**k}
def src(setup,block,res): return f'{setup}\n{AP}{block}\n{AP}{UNREL}int main() {{ return {res}; }}\n'
TWO='legacy::one() + legacy::two()'
# macrobarrier: a macro writes the using enum inside a conditional group
for n,q in(('in',Q),('out',OUT_Q)):
    pre='q::' if n=='out' else ''
    U=f'#define USE using enum {pre}Q<DEPK()>::E;\n'
    case(f'mb-if-{n}',src(q+U,'namespace legacy { int one() { return 1; }\n#if 1\nUSE\n#endif\nint two() { return 3; } }',TWO))
    case(f'mb-inc-{n}',src(q+U,'namespace legacy { int one() { return 1; }\n#include "u.inc"\nint two() { return 3; } }',TWO),more={'u.inc':'USE\n'})
    case(f'mb-plain-{n}',src(q+U,'namespace legacy { int one() { return 1; }\nUSE\nint two() { return 3; } }',TWO))
    case(f'mb-arg-{n}',src(q+'#define ID(...) __VA_ARGS__\n',f'namespace legacy {{ int one() {{ return 1; }}\n#if 1\nID(using enum {pre}Q<DEPK()>::E;)\n#endif\nint two() {{ return 3; }} }}',TWO))
case('mb-assert-if',src('#define ALL static_assert(DEPK() == 4);\n','namespace legacy { int one() { return 1; }\n#if 1\nALL\n#endif\nint two() { return 3; } }',TWO))
# keylessbarrier: a unit with no key at the span
case('kb-lambda',src('','namespace legacy { int one() { return 1; } static_assert([] { return DEPK(); }() == 4); int two() { return 3; } }',TWO))
case('kb-two',src('','namespace legacy { int one() { return 1; } static_assert(DEPK() == 4 && [] { return true; }()); int two() { return 3; } }',TWO))
# nolocal: an unnamed namespace, the text cut out of its block
case('nl-between',src(OUT_Q,'namespace legacy { namespace { int one() { return 1; } using enum q::Q<DEPK()>::E; int two() { return 3; } } }',TWO))
case('nl-assert',src('','namespace legacy { namespace { int one() { return 1; } static_assert(DEPK() == 4); int two() { return 3; } } }',TWO))
case('nl-assert-outer',src('','namespace legacy { int u() { return 0; } namespace { int one() { return 1; } static_assert(DEPK() == 4); int two() { return 3; } } int v() { return 0; } }',TWO+' + legacy::u() + legacy::v()'))
case('nl-static',src(OUT_Q,'namespace { struct L {}; }\nnamespace legacy { int one() { return 1; } static_assert(DEPK() == 4 && sizeof(L)); int two() { return 3; } }',TWO))
# nosplitmember: using enum stays in one opening, using E::a moves in another
case('sm-q',src(Q+AP+'namespace legacy { using Q<4>::E::ea; }','namespace legacy { using enum Q<DEPK()>::E; }','4'))
case('sm-qout',src(OUT_Q+AP+'namespace legacy { using q::Q<4>::E::ea; }','namespace legacy { using enum q::Q<DEPK()>::E; }','4'))
case('sm-qhdr',src(OUT_Q+AP,'namespace legacy { using enum q::Q<DEPK()>::E; }','4 + h()').replace('int main','int h();\nint main'),more={'b.cpp':OUT_Q+OTHER+'namespace legacy { using q::Q<4>::E::ea; }\nint h() { return static_cast<int>(legacy::ea) - 4; }\n'})
# obstacle: using enum between two stayers
OUTE='namespace q { enum class E { ea = 4 }; }\n'
for n,e in(('out',OUTE),):
    case(f'ob-{n}',src(e,'namespace legacy { int zero() { return 0; } int one() { return 1; } using enum q::E; int two() { return 3; } int last() { return 0; } }',TWO+' + legacy::last()'),policy='stay legacy::one\nstay legacy::two\n')
    case(f'ob-only-{n}',src(e,'namespace legacy { int one() { return 1; } using enum q::E; int two() { return 3; } }',TWO),policy='stay legacy::one\nstay legacy::two\n')
# writtenintro: dep has using E::a, owned has using enum E, a frozen file finds a
THIRD='#pragma once\nnamespace third { enum class E { a = 7 }; inline int k(int) { return 7; } inline int k(long) { return 8; } }\n'
def frozen(before,res): return before+'namespace acme { struct R { }; char f(R, long); }\nnamespace legacy { int f(acme::R, int); }\nint h() { using namespace legacy; return '+res+'; }\nint main() { return sizeof(f(acme::R{}, 0)) == 1 ? h() : 50; }\n'
own=lambda t:'#pragma once\n#include "dep/dep.h"\nnamespace legacy { '+t+' }\n'
D=THIRD+'namespace legacy { using third::E::a; }\n'
def two(n,dep,o,m,b=OTHER,**k): CASES[n]={'files':{'dep/dep.h':dep,'own.h':o,'m.cpp':'#include "own.h"\n'+m,'b.cpp':b},**k}
two('wi-frozen',D,own('using enum third::E;'),frozen('','static_cast<int>(a)'))
two('wi-frozen-b',D,own(''),frozen('','static_cast<int>(a)'),b='#include "own.h"\nnamespace legacy { using enum third::E; }\n'+OTHER)
two('wi-frozen-m',D,own('inline int g() { return 1; }'),frozen('','static_cast<int>(a)'),b='#include "dep/dep.h"\nnamespace legacy { using enum third::E; int g2() { return static_cast<int>(a); } }\n'+OTHER)
two('wi-frozen-dep-only',D,own('inline int g() { return 1; }'),frozen('','static_cast<int>(a)'))
# firstdecl, ownedignored: the read-only declaration first, the owned one of the same unit after the use or before it
US='#pragma once\nnamespace other { inline int f(long) { return 1; } }\nnamespace legacy { using other::f; }\n'
F='#define F() legacy::f\n'
two('fd-after',US,own('inline int g() { return 5; }'),F+'int main() { return F()(1) + legacy::g(); }\nnamespace legacy { using other::f; int z() { return f(1); } }\n')
two('fd-before',US,own('using other::f; inline int g() { return 5; }'),F+'int main() { return F()(1) + legacy::g(); }\n')
two('fd-before-over',US,own('using other::f; inline int f(int) { return 2; } inline int g() { return 5; }'),F+'int main() { return F()(1) + legacy::g(); }\n')
two('fd-after-over',US,own('inline int f(int) { return 2; } inline int g() { return 5; }'),F+'int main() { return F()(1) + legacy::g(); }\nnamespace legacy { using other::f; int z() { return f(1); } }\n')
two('fd-after-use',US,own('inline int f(int) { return 2; } inline int g() { return 5; }'),F+'int main() { return F()(1L) + legacy::g(); }\nnamespace legacy { using other::f; int z() { return f(1); } }\n')
two('fd-hdr-after',US,own('inline int f(int) { return 2; } inline int g() { return F()(1); } using other::f;').replace('namespace legacy','#define F() legacy::f\nnamespace legacy'),'int main() { return legacy::g(); }\n')
# noalias
AL='#pragma once\nnamespace other { inline int f(long) { return 1; } }\nnamespace legacy { namespace n = other; }\n'
A='#define N() legacy::n\n'
two('na-dep',AL,own('inline int g() { return 5; }'),A+'int main() { return N()::f(1) + legacy::g(); }\n')
two('na-dep-comment',AL,own('inline int g() { return 5; }'),'int main() { return legacy::/*c*/n::f(1) + legacy::g(); }\n')
two('na-before',AL,own('namespace n = other; inline int g() { return 5; }'),A+'int main() { return N()::f(1) + legacy::g(); }\n')
two('na-after',AL,own('inline int g() { return 5; }'),A+'int main() { return N()::f(1) + legacy::g(); }\nnamespace legacy { namespace n = other; int z() { return n::f(1); } }\n')
two('na-alias',AL,own('inline int g() { return 5; }'),'namespace m = legacy::/*c*/n;\nint main() { return m::f(1) + legacy::g(); }\n')
ROOT='#pragma once\nnamespace legacy { inline int d() { return 1; } namespace n = ::legacy; }\n'
two('na-root',ROOT,own('inline int g() { return 5; }'),'namespace m = legacy::n;\nint main() { return m::d() + legacy::g(); }\n')
# nostayedflag
two('ns-using',US,own('inline int g() { return 5; }'),F+'int main() { return F()(1) + legacy::g(); }\n')
P2='stay legacy::one\nstay legacy::two\n'
for n,t in(('enum','using enum q::Q<DEPK()>::E;'),('assert','static_assert(DEPK() == 4);')):
    case(f'ob-pin-{n}',src(OUT_Q,'namespace legacy { int zero() { return 0; } int one() { return 1; } '+t+' int two() { return 3; } int last() { return 0; } }',TWO+' + legacy::last()'),policy=P2)
    case(f'ob-pin-two-{n}',src(OUT_Q,'namespace legacy { int zero() { return 0; } '+t+' '+t.replace('4)','4 )').replace('q::Q<DEPK()>','q::Q<DEPK() + 1>')+' int last() { return 0; } }','4 + legacy::last()'))
# the C-linkage programs of wp625_c_linkage.rs
HV='#pragma once\nnamespace legacy { extern "C" constexpr int hv(int); }\nnamespace legacy { template <class T> constexpr int look(T t) { return hv(t); } }\n'
HV_IN='#pragma once\nnamespace legacy::in { extern "C" constexpr int hv(int); }\nnamespace legacy { template <class T> constexpr int look(T t) { return in::hv(t); } }\n'
PICK='template <class T, int V = legacy::look(T{3})> int pick(int) { return 1; }\ntemplate <class T> int pick(...) { return 2; }\nint o() { return pick<int>(0); }\n'
def cl(n,dep,text,sp='legacy'): CASES['cl-'+n]={'files':{'dep/dep.h':dep,'m.cpp':f'#include "dep/dep.h"\n{text}\nint o();\nint main() {{ return use() * 10 + o(); }}\n','b.cpp':f'#include "dep/dep.h"\nnamespace {sp} {{ extern "C" constexpr int hv(int a) {{ return a; }} }}\n{PICK}'}}
root=HV+'namespace legacy { namespace n = ::legacy; }\n'; nested=HV_IN+'namespace legacy { namespace n = in; }\n'
using=HV+'namespace other { inline int f(long) { return 1; } }\nnamespace legacy { using other::f; }\n'
held=HV+'namespace legacy { struct B { static constexpr int k() { return 4; } }; }\n#define DEPK() B::k()\n'
al='namespace m = legacy::n;\nint use()'; co='{ return m::hv("a") + int(sizeof(m::hv(1))); }'; g='{ inline int g() { return 5; } }'
un='int use() { return 0; }'; e='namespace legacy { template <int N> struct Q { enum class E { ea = 4 }; }; }\n'; f='namespace legacy { inline int f(int) { return 5; } }\nint use()'
cl('alias-root-overload',root,'namespace legacy { inline int hv(const char*) { return 3; } }\n'+al+' '+co)
cl('alias-root-use',root,al+' { return int(sizeof(m::hv(1))); }')
cl('alias-root-other',root,f'namespace legacy {g}\n{al} {{ return m::g(); }}')
cl('alias-nested-overload',nested,'namespace legacy::in { inline int hv(const char*) { return 3; } }\n'+al+' '+co,'legacy::in')
cl('alias-nested-other',nested,f'namespace legacy::in {g}\n{al} {{ return m::g(); }}','legacy::in')
cl('using',using,f+' { return legacy::/*c*/f(1); }')
cl('friend',held,'struct Gl {};\nnamespace legacy { struct F { friend Gl; int a = DEPK(); }; }\n'+un)
cl('static-assert',held,'namespace legacy { static_assert(DEPK() == 4); }\n'+un)
cl('using-enum',held,e+'namespace legacy { using enum Q<DEPK()>::E; }\n'+un)
cl('using-control',using,f+' { return legacy::f(1); }')
cl('using-enum-control',held,e+'namespace legacy { using enum Q<4>::E; }\n'+un)
for n in [n for n in CASES if n.startswith('cl-')]:
    c=dict(CASES[n]['files']); c['b.cpp']+=OTHER; CASES['mv'+n[2:]]={'files':c}
# the refused names of wp625_limit_a_refused_name_of_a_c_linkage_function_stops_the_run
PK='template <class T, int V = legacy::look(T{3})> int pick(int) { return 1; }\ntemplate <class T> int pick(...) { return 2; }\nnamespace legacy { int o() { return pick<int>(0); } }\n'
LK='namespace legacy { template <class T> constexpr int look(T t) { return in::hv(t); } }\n'
TG='namespace legacy::in { extern "C" constexpr int hv(int); }\n'
OVR='namespace legacy { inline int hv(const char*) { return 3; } }\n'
OH='#pragma once\n#include "dep/dep.h"\nnamespace legacy { int o(); }\n'
def mm(o,c): return f'#include "own.h"\n#define LV() legacy::hv\n{o}int main() {{ return ({c}) * 10 + legacy::o(); }}\n'
S='LV()("a") + int(sizeof(LV()(1)))'
BB='#include "own.h"\nnamespace legacy::in { extern "C" constexpr int hv(int a) { return a; } }\n'+PK
def ss(n,dep,own,m): CASES['st-'+n]={'files':{'dep/dep.h':'#pragma once\n'+dep,'own.h':own,'m.cpp':m,'b.cpp':BB}}
ss('target',TG+'namespace legacy { using in::hv; }\n'+LK,OH,mm(OVR,S))
ss('target-header',TG+'namespace legacy { using in::hv; }\n'+LK,OH+OVR,mm('',S))
ss('target-alias',TG+'namespace legacy { namespace al = in; }\nnamespace legacy { using al::hv; }\n'+LK,OH,mm(OVR,S))
ss('target-mixed',TG+'namespace legacy::in { inline int hv(long, long) { return 1; } }\nnamespace legacy { using in::hv; }\n'+LK,OH,mm(OVR,'LV()("a") + LV()(1L, 1L) + int(sizeof(LV()(1)))'))
two('st-function','#pragma once\nnamespace legacy { extern "C" inline int f(long) { return 1; } }\n',own('inline int f(int) { return 2; } inline int g() { return 5; }'),F+'int main() { return F()(1) + legacy::g(); }\n')
CASES['st-function']['files']['dep/dep.h']='#pragma once\nnamespace legacy { extern "C" inline int f(long) { return 1; } }\n'
# a C-linkage function a read-only file declares, defined in an owned header of its namespace; the name written by a macro, or plainly
CD='#pragma once\nnamespace legacy { extern "C" int f(int); }\n'
CO=own('extern "C" inline int f(int) { return 2; } inline int g() { return 5; }')
two('df-macro',CD,CO,F+'int main() { return F()(1) + legacy::g(); }\n')
two('df-plain',CD,CO,'int main() { return legacy::f(1) + legacy::g(); }\n')
two('df-comment',CD,CO,'int main() { return legacy::/*c*/f(1) + legacy::g(); }\n')
# nolocal: an anonymous union's object is TU-local and has no name; content-keyed units are never TU-local
case('un-pin',src('','namespace legacy { int one() { return 1; } static union { int a = DEPK(); int b; }; int two() { return a - 1; } }',TWO))
case('un-pin-only',src('','namespace legacy { static union { int a = DEPK(); int b; }; int two() { return a; } }','legacy::two()'))
case('un-pin-unused',src('','namespace legacy { int one() { return 1; } static union { int a = DEPK(); int b; }; int two() { return 3; } }',TWO))
case('un-stay',src('','namespace legacy { int one() { return 1; } static union { int a = 4; int b; }; int two() { return a - 1; } }',TWO),policy='stay legacy::two\n')
two('un-frozen',THIRD,own('static union { int a = 7; int b; }; inline int g() { return a; }'),frozen('','a'))
two('un-frozen-anon',THIRD,own('namespace { union { int a = 7; int b; }; }'),frozen('','a'))
two('un-frozen-nouse',THIRD,own('static union { int a = 7; int b; };'),frozen('','a'))
for n,q in(('in',Q),('out',OUT_Q)):
    pre='q::' if n=='out' else ''
    U=f'#define USE using enum {pre}Q<DEPK()>::E;\n'
    case(f'mu-if-{n}',src(q+U,'namespace legacy { int one() { return 1; }\n#if 1\nUSE\n#endif\nint two() { return static_cast<int>(ea) - 1; } }',TWO))
    case(f'mu-if-after-{n}',src(q+U,'namespace legacy { int one() { return 1; }\n#if 1\nUSE\n#endif\nint two() { return 3; } }\nnamespace legacy { int three() { return static_cast<int>(ea) - 4; } }',TWO+' + legacy::three()'))
def nt(n,space,target,al):
    k='inline int k(int) { return 4; }'
    CASES['nt-'+n]={'files':{'dep/dep.h':f'#pragma once\nnamespace {space} {{ inline int k(long) {{ return 6; }} }}\nnamespace legacy {{ namespace n = {target}; }}\n','own.h':f'#pragma once\n#include "dep/dep.h"\nnamespace {space} {{ {k} }}\nnamespace legacy {{ int g(); }}\n','m.cpp':f'#include "own.h"\n{al}\nint use() {{ return m::k(1); }}\nint main() {{ return use() * 10 + legacy::g(); }}\n','b.cpp':'#include "own.h"\nnamespace legacy { int g() { return 2; } }\n','c.cpp':'namespace legacy { inline int z() { return 0; } }\nint y() { return legacy::z(); }\n'}}
for n,s,t in(('root','legacy','::legacy'),('nested','legacy::in','in')):
    nt(n+'-comment',s,t,'namespace m = legacy::/*c*/n;'); nt(n+'-macro',s,t,'#define N() legacy::n\nnamespace m = N();')
# noalias: one lookup finds a read-only alias and an owned one
IN=own('namespace in { namespace n = other; } inline int g() { return 5; }')
two('nu-in',AL,IN,'#define N() n::f\nnamespace legacy { int h() { using namespace in; return N()(1); } }\nint main() { return legacy::h() + legacy::g(); }\n')
two('nu-in-comment',AL,IN,'namespace legacy { int h() { using namespace in; return n/*c*/::f(1); } }\nint main() { return legacy::h() + legacy::g(); }\n')
two('nu-out',AL,IN,'#define N() n::f\nint h() { using namespace legacy; using namespace legacy::in; return N()(1); }\nint main() { return h() + legacy::g(); }\n')
two('nu-qual',AL.replace('namespace legacy {','namespace legacy { inline namespace v {').rstrip()+' }\n',IN.replace('namespace in','inline namespace w'),'#define N() legacy::n::f\nint main() { return N()(1) + legacy::g(); }\n')
two('nu-dir',AL,own('namespace in { namespace n = other; } inline int g() { return 5; }'),'#define N() q::n::f\nnamespace q { using namespace legacy; using namespace legacy::in; }\nint main() { return N()(1) + legacy::g(); }\n')
for w,t in(('same','third'),('other','fourth')):
    SP='#pragma once\nnamespace third { inline int k(int) { return 7; } }\nnamespace fourth { inline int k(int) { return 8; } }\n'
    CASES['nv-'+w]={'files':{'dep/ns.h':SP,'dep/dep.h':'#pragma once\n#include "ns.h"\nnamespace legacy { namespace n = third; }\n#define K() n::k\n','own.h':'#pragma once\nnamespace legacy { int o(); }\n','m.cpp':'#include "dep/dep.h"\n#include "own.h"\nnamespace legacy { int h() { return K()(1); } }\nint main() { return legacy::h() * 10 + legacy::o(); }\n','b.cpp':f'#include "dep/ns.h"\n#include "own.h"\nnamespace legacy {{\nnamespace n = {t};\nint o() {{ return n::k(1); }}\n}}\n'}}
SP='#pragma once\nnamespace third { inline int k(int) { return 7; } }\nnamespace fourth { inline int k(int) { return 8; } }\nnamespace legacy { namespace n = third; }\n'
two('nw-uses',SP,own('int g();'),'#define K() n::k\nnamespace legacy { int h() { return K()(1); } int g() { return 1; } }\nnamespace p { namespace n = fourth; int h() { return K()(1); } }\nint main() { return legacy::h() * 10 + p::h(); }\n')
two('nw-uses-using',SP.replace('namespace n = third','using third::k'),own('int g();'),'#define K() k\nnamespace legacy { int h() { return K()(1); } int g() { return 1; } }\nnamespace p { using fourth::k; int h() { return K()(1); } }\nint main() { return legacy::h() * 10 + p::h(); }\n')
two('nw-uses-dir',SP,own('int g();'),'#define K() n::k\nnamespace legacy { int h() { return K()(1); } int g() { return 1; } }\nnamespace p { namespace n { using namespace fourth; } int h() { return K()(1); } }\nint main() { return legacy::h() * 10 + p::h(); }\n')
# targetc: a read-only using-declaration of a C-linkage function whose owned definition is somewhere else
HD='extern "C" constexpr int hv(int a) { return a; }'
def tg(n,dep,own,m,b): CASES['tg-'+n]={'files':{'dep/dep.h':'#pragma once\n'+dep,'own.h':own,'m.cpp':m,'b.cpp':b}}
LO=LK.replace('in::hv','other::hv'); TO='namespace other { extern "C" constexpr int hv(int); }\nnamespace legacy { using other::hv; }\n'+LO
MS=mm(OVR,S)
def bb(sp,extra=''): return f'#include "own.h"\nnamespace {sp} {{ {HD} }}\n{extra}'+PK
tg('out-def-legacy',TO,OH,MS,bb('legacy::d'))
tg('out-def-out',TO,OH,MS,bb('other'))
tg('out-def-global',TO,OH,MS,f'#include "own.h"\n{HD}\n'+PK)
TI=TG+'namespace legacy { using in::hv; }\n'+LK
tg('def-elsewhere',TI,OH,MS,bb('legacy::e'))
tg('def-root-other',TI,OH,MS,bb('legacy2'))
tg('b-using',TI,OH,MS,bb('legacy::in','namespace legacy { using in::hv; inline int z() { return hv(3); } }\n'))
tg('b-using-o',TI,OH,MS,bb('legacy::in').replace(PK,PK.replace('legacy::look(T{3})','legacy::hv(T{3})')))
tg('own-using',TI,OH+'namespace legacy { using in::hv; }\n',MS,bb('legacy::in'))
tg('own-def',TI,OH+'namespace legacy::in { '+HD+' }\n',MS,'#include "own.h"\n'+PK)
tg('main-calls',TI,OH,mm(OVR,'LV()("a") + LV()(1) - 1 + 4'),bb('legacy::in').replace('constexpr int hv','inline int hv') if False else bb('legacy::in'))
IL='namespace legacy::in { extern "C" int hv(int); }\nnamespace legacy { using in::hv; inline int look(int t) { return in::hv(t); } }\n'
tg('plain',IL,OH,mm(OVR,'LV()("a") + LV()(4)'),'#include "own.h"\nnamespace legacy::in { extern "C" int hv(int a) { return a; } }\nnamespace legacy { int o() { return look(1); } }\n')
VAR='namespace legacy::in { extern "C" const int hw; }\nnamespace legacy { using in::hw; }\n'
tg('variable',VAR,OH+'namespace legacy { inline int g() { return 3; } }\n','#include "own.h"\n#define W() legacy::hw\nint main() { return W() * 10 + legacy::o() + legacy::g(); }\n','#include "own.h"\nnamespace legacy::in { extern "C" const int hw = 4; }\nnamespace legacy { int o() { return sizeof(char[in::hw]); } }\n')
# stayed: a refused name whose only holder is a read-only using-declaration
VB='#pragma once\nnamespace third { struct B { static constexpr int k() { return 4; } }; }\nnamespace legacy { using third::B; }\n#define DEPK() B::k()\n'
VA='#pragma once\nnamespace third { struct B { static constexpr int k() { return 4; } }; }\nnamespace legacy { namespace al = third; }\n#define DEPK() al::B::k()\n'
for n,d in(('using',VB),('alias',VA)):
    case(f'sf-{n}-lambda',src('','namespace legacy { int one() { return 1; } static_assert([] { return DEPK(); }() == 4); int two() { return 3; } }',TWO),dep=d)
    case(f'sf-{n}-plain',src('','namespace legacy { int one() { return 1; } static_assert(DEPK() == 4); int two() { return 3; } }',TWO),dep=d)
    case(f'sf-{n}-enum',src(Q,'namespace legacy { int one() { return 1; } using enum Q<DEPK()>::E; int two() { return 3; } }',TWO),dep=d)
    case(f'sf-{n}-fn',src('','namespace legacy { int one() { return DEPK() - 3; } int two() { return 3; } }',TWO),dep=d)
    case(f'sf-{n}-out',src('','namespace legacy { int one() { return 1; } int two() { return 3; } }\nnamespace app { using namespace legacy; inline int z() { return DEPK(); } }',TWO+' + app::z()'),dep=d)
    case(f'sf-{n}-inst',src('','namespace legacy { template <class T> struct R { int v = 3; }; int one() { return 1; }\ntemplate struct R<%s>;\nint two() { return R<%s>{}.v; } }'%(('B','B') if n=='using' else ('al::B','al::B')),TWO),dep=d)
VC='#pragma once\nnamespace third { struct B { static constexpr int k() { return 4; } }; }\nnamespace legacy { namespace al = third; }\n#define DEPB() al::B\n#define DEPK() al::B::k()\n'
VD='#pragma once\nnamespace third { struct B { static constexpr int k() { return 4; } }; }\nnamespace legacy { using third::B; }\n#define DEPB() B\n#define DEPK() B::k()\n'
for n,d in(('using',VD),('alias',VC)):
    case(f'sg-{n}-instfn',src('','namespace legacy { template <class T> inline int r() { return T::k(); } int one() { return 1; }\ntemplate int r<DEPB()>();\nint two() { return r<DEPB()>(); } }',TWO),dep=d)
    case(f'sg-{n}-instcl',src('','namespace legacy { template <class T> struct R { int v = 3; }; int one() { return 1; }\ntemplate struct R<DEPB()>;\nint two() { return R<DEPB()>{}.v; } }',TWO),dep=d)
    case(f'sg-{n}-instonly',src('','namespace legacy { template <class T> struct R { int v = 3; }; int one() { return 1; }\ntemplate struct R<DEPB()>;\nint two() { return 3; } }',TWO),dep=d)
    case(f'sg-{n}-instfnonly',src('','namespace legacy { template <class T> inline int r() { return T::k(); } int one() { return 1; }\ntemplate int r<DEPB()>();\nint two() { return 3; } }',TWO),dep=d)
    case(f'sg-{n}-lambda-own',src('','namespace legacy { static_assert([] { return DEPK(); }() == 4); }\nnamespace legacy { int one() { return 1; } int two() { return 3; } }',TWO),dep=d)
    case(f'sg-{n}-lambda-hdr',src('#include "h.h"\n','namespace legacy { int one() { return 1; } int two() { return 3; } }',TWO),dep=d,more={'h.h':'#pragma once\n#include "dep/dep.h"\nnamespace legacy { static_assert([] { return DEPK(); }() == 4); }\n'})
    case(f'sg-{n}-vartpl',src('','namespace legacy { template <class T> inline int v = T::k(); int one() { return 1; }\ntemplate int v<DEPB()>;\nint two() { return 3; } }',TWO),dep=d)
