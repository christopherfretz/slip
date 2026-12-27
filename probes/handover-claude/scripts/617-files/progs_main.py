"""The main shape: a reflected type in a template argument list. info without <meta>, so that nothing else is in the file."""
INFO='namespace std { namespace meta { using info = decltype(^^int); } }\n'
T='struct T { int v; int k() const { return 7; } };'
OTHER='namespace other { struct T { int v; int k() const { return 50; } }; }\n'
GEN='template<std::meta::info R> struct Gen { int go() { typename [:R:] x{}; return x.k(); } };\n'
MAIN='int main() { return g(); }\n'
W={'other':[('m.cpp','^^mason::T','^^other::T')]}
P={}
def add(n,**k): P[n]=k
# controls without reflection: the harness and the wrong image are sound
add('00-control-type',f={'m.cpp':INFO.replace('^^int','0')+OTHER+'namespace @N@ { '+T+' }\ntemplate<class R> struct Gen { int go() { R x{}; return x.k(); } };\nint g() { return Gen<@N@::T>().go(); }\n'+MAIN},wrong={'other':[('m.cpp','<mason::T>','<other::T>')]})
add('01-info-only',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\nint g() { return @N@::T().k(); }\n'+MAIN},wrong={'other':[('m.cpp','return mason::T','return other::T')]})
# the operand
add('10-qualified',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'int g() { return Gen<^^@N@::T>().go(); }\n'+MAIN},wrong=W)
add('11-global-qualified',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'int g() { return Gen<^^::@N@::T>().go(); }\n'+MAIN},wrong={'other':[('m.cpp','^^::mason::T','^^::other::T')]})
add('12-unqualified-inside',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+'\n'+GEN+'int h() { return Gen<^^T>().go(); } }\nint g() { return @N@::h(); }\n'+MAIN},wrong={'other':[('m.cpp','Gen<^^T>','Gen<^^other::T>')]})
add('13-using-directive',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'using namespace @N@;\nint g() { return Gen<^^T>().go(); }\n'+MAIN},wrong={'other':[('m.cpp','using namespace mason','using namespace other')]})
# `^^` on a name from a using-declaration is ill-formed (g++ 16.1 and the front end agree); the using-declaration is used beside it
add('14-using-declaration',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'using @N@::T;\nint g() { return Gen<^^@N@::T>().go() + T().k(); }\n'+MAIN},wrong={'other':W['other']})
add('15-alias',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'using A = @N@::T;\nint g() { return Gen<^^A>().go(); }\n'+MAIN},wrong={'other':[('m.cpp','using A = mason::T','using A = other::T')]})
add('16-namespace-alias',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'namespace L = @N@;\nint g() { return Gen<^^L::T>().go(); }\n'+MAIN},wrong={'other':[('m.cpp','namespace L = mason','namespace L = other')]})
add('17-specialisation-operand',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' template<class U> struct V : U {}; }\n'+GEN+'int g() { return Gen<^^@N@::V<@N@::T>>().go(); }\n'+MAIN},wrong={'other':[('m.cpp','<mason::T>','<other::T>')]})
add('18-nested-class',f={'m.cpp':INFO+OTHER+'namespace @N@ { struct O { '+T+' }; }\nnamespace other { struct O { using T = other::T; }; }\n'+GEN+'int g() { return Gen<^^@N@::O::T>().go(); }\n'+MAIN},wrong={'other':[('m.cpp','^^mason::O::T','^^other::O::T')]})
# the template
FT='template<std::meta::info R> int make() { typename [:R:] x{}; return x.k(); }\n'
add('20-function-template',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+'\n'+FT+'int h() { return make<^^T>(); } }\nint g() { return @N@::h(); }\n'+MAIN},wrong={'other':[('m.cpp','make<^^T>','make<^^other::T>')]})
add('21-variable-template',f={'m.cpp':INFO+OTHER+'namespace @N@ { struct T { int v; constexpr int k() const { return 7; } }; }\ntemplate<std::meta::info R> constexpr int size = [] { typename [:R:] x{}; return x.k(); }();\nint g() { return size<^^@N@::T>; }\n'.replace('int k() const { return 50','constexpr int k() const { return 50')+MAIN},wrong=W)
add('22-gen-in-readonly',f={'m.cpp':'#include "gen.h"\n'+OTHER+'namespace @N@ { '+T+' }\nint g() { return dep::Gen<^^@N@::T>().go(); }\n'+MAIN},ro={'gen.h':'#pragma once\n'+INFO+'namespace dep { '+GEN+'}\n'},wrong=W)
add('23-gen-in-readonly-destination',f={'m.cpp':'#include "gen.h"\n'+OTHER+'namespace @N@ { '+T+' }\nint g() { return mason::Gen<^^@N@::T>().go(); }\n'+MAIN},ro={'gen.h':'#pragma once\n'+INFO+'namespace mason { '+GEN+'}\n'},wrong=W)
add('24-gen-moved-too',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+'\n'+GEN+'}\nint g() { return @N@::Gen<^^@N@::T>().go(); }\n'+MAIN},wrong=W)
add('25-explicit-specialisation',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\ntemplate<std::meta::info R> struct S { static int go() { return 9; } };\ntemplate<> struct S<^^@N@::T> { static int go() { return 7; } };\nint g() { return S<^^@N@::T>::go(); }\n'+MAIN},wrong={'argument':[('m.cpp','return S<^^mason::T>','return S<^^other::T>')],'both':W['other']})
add('26-two-instantiations',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'int g() { return Gen<^^@N@::T>().go() + Gen<^^other::T>().go(); }\n'+MAIN},wrong={'both-other':W['other'],'swapped':[('m.cpp','return Gen<^^mason::T>().go() + Gen<^^other::T>().go()','return Gen<^^other::T>().go() - Gen<^^mason::T>().go()')]})
add('27-class-type-argument',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\nstruct Spec { std::meta::info r; int n; };\ntemplate<Spec S> struct Gen { static constexpr int n = S.n; using X = [:S.r:]; int go() { return X().k() + n; } };\nint g() { return Gen<Spec{^^@N@::T, 1}>().go(); }\n'+MAIN},wrong=W)
add('28-through-variable',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'constexpr auto r = ^^@N@::T;\nint g() { return Gen<r>().go(); }\n'+MAIN},wrong=W)
add('29-unevaluated-in-signature',f={'m.cpp':INFO+OTHER+'namespace @N@ { '+T+' }\n'+GEN+'int use(Gen<^^@N@::T> x) { return x.go(); }\nint g() { return use({}); }\n'+MAIN},wrong=W)
# shared header, C++23 and C++26 commands
add('30-shared-header',f={'t.h':'#pragma once\nnamespace @N@ { '+T+' }\n#if __cpp_impl_reflection\n'+INFO+GEN+'inline int refl() { return Gen<^^@N@::T>().go(); }\n#endif\n','m.cpp':'#include "t.h"\n'+OTHER+'int plain();\nint g() { return refl() + plain(); }\n'+MAIN,'p.cpp':'#include "t.h"\nint plain() { return @N@::T().k(); }\n'},std={'p.cpp':'c++23'},wrong={'other':[('t.h','^^mason::T','^^other::T'),('t.h','#pragma once\n','#pragma once\n'+OTHER),('m.cpp',OTHER,'')]})
# captures: the text stays, the destination has the name already (read-only dependency)
DEP='#pragma once\nnamespace mason { struct Dep { int k() const { return 50; } }; }\nstruct Dep { int k() const { return 7; } };\n'
add('40-capture-reflection',f={'m.cpp':'#include "dep.h"\n'+INFO+GEN+'namespace @N@ { int h() { return Gen<^^Dep>().go(); } }\nint g() { return @N@::h(); }\n'+MAIN},ro={'dep.h':DEP},right=[('m.cpp','^^Dep','^^::Dep')],wrong={'captured':[('m.cpp','^^::Dep','^^Dep')]})
add('41-capture-control-type',f={'m.cpp':'#include "dep.h"\ntemplate<class R> struct Gen { int go() { return R().k(); } };\nnamespace @N@ { int h() { return Gen<Dep>().go(); } }\nint g() { return @N@::h(); }\n'+MAIN},ro={'dep.h':DEP},right=[('m.cpp','<Dep>','<::Dep>')],wrong={'captured':[('m.cpp','<::Dep>','<Dep>')]})
# the same capture at the other operand kinds, and through a splice; the control beside each uses the name without a reflection
CI=INFO+'template<std::meta::info R> int call() { return [:R:](); }\ntemplate<std::meta::info R> int incl() { return [:R:]::one(); }\n'
def cap(n,dep,use,name,ctl=None):
    for s,u in (('',use),('-control',ctl)):
        if u: add(n+s,f={'m.cpp':'#include "dep.h"\n'+(INFO+GEN+CALL if not s else 'template<class R> struct Gen { int go() { return R().k(); } };\n')+'namespace @N@ { int h() { return '+u+'; } }\nint g() { return @N@::h(); }\n'+MAIN},ro={'dep.h':'#pragma once\n'+dep},right=[('m.cpp',u,u.replace(name,'::'+name))],wrong={'captured':[('m.cpp',u.replace(name,'::'+name),u)]})
CALL='template<std::meta::info R> int call() { return [:R:](); }\ntemplate<std::meta::info R> int val() { return [:R:]; }\n'
cap('42-capture-function','namespace mason { inline int df() { return 50; } }\ninline int df() { return 7; }\n','call<^^df>()','df','df()')
cap('43-capture-variable','namespace mason { constexpr int dv = 50; }\nconstexpr int dv = 7;\n','val<^^dv>()','dv','dv')
cap('44-capture-qualified','namespace mason { namespace q { struct Dep { int k() const { return 50; } }; } }\nnamespace q { struct Dep { int k() const { return 7; } }; }\n','Gen<^^q::Dep>().go()','q::','Gen<q::Dep>().go()')
cap('45-capture-enumerator','namespace mason { enum { denu = 50 }; }\nenum { denu = 7 };\n','val<^^denu>()','denu','denu')
cap('46-capture-template','namespace mason { template<class> struct DT { int k() const { return 50; } }; }\ntemplate<class> struct DT { int k() const { return 7; } };\n','tgo<^^DT>()','DT','Gen<DT<int>>().go()')
P['46-capture-template']['f']['m.cpp']=P['46-capture-template']['f']['m.cpp'].replace(CALL,CALL+'template<std::meta::info R> int tgo() { typename [:R:]<int> x{}; return x.k(); }\n')
cap('47-capture-namespace','namespace mason { namespace dn { inline int one() { return 50; } } }\nnamespace dn { inline int one() { return 7; } }\n','ngo<^^dn>()','dn','dn::one()')
P['47-capture-namespace']['f']['m.cpp']=P['47-capture-namespace']['f']['m.cpp'].replace(CALL,CALL+'template<std::meta::info R> int ngo() { return [:R:]::one(); }\n')
