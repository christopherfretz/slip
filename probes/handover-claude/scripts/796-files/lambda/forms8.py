import sys; exec(open('$BUILD/f7/hv/progs.py').read().split("if __name__")[0])
W+='-f8'+(os.environ.get('T') or '')
D='''#pragma once
namespace %s {
template <bool> struct when {};
template <> struct when<true> { using type = int; };
template <class T, class = typename when<sizeof(T) == %d>::type> constexpr int pick(T, int) { return 2; }
}
'''
O='''#pragma once
#include "dep/h.h"
namespace legacy {
struct A { char c; };
constexpr int pick(A, long) { return 1; }
%s
}
'''
C='pick(A{}, 1)'
F={
 'local':'inline int f() { int x = @; return x; }',
 'member':'struct S { int g() { int x = @; return x; } };\ninline int f() { return S{}.g(); }',
 'lambda':'inline int f() { auto l = [] { return @; }; return l(); }',
 'generic-lambda':'inline int f() { auto l = [](auto) { return @; }; return l(0); }',
 'generic-lambda-dep':'inline int f() { auto l = [](auto a) { return pick(a, 1); }; return l(A{}); }',
 'variable-lambda':'inline int v = [] { return @; }();\ninline int f() { return v; }',
 'local-class':'inline int f() { struct L { int g() { return @; } }; return L{}.g(); }',
 'local-class-static':'inline int f() { struct L { static int g() { return @; } }; return L::g(); }',
 'local-class-init':'inline int f() { struct L { int m = @; }; return L{}.m; }',
 'default-arg':'inline int g(int i = @) { return i; }\ninline int f() { return g(); }',
 'default-arg-two-sites':'inline int g(int i = @) { return i; }\ninline int h() { return g(); }\ninline int f() { return g() + h() - 1; }',
 'default-arg-in-local':'inline int g(int i = @) { return i; }\ninline int f() { int x = g(); return x; }',
 'member-default-arg':'struct S { int g(int i = @) const { return i; } };\ninline int f() { return S{}.g(); }',
 'template-default-arg':'template <class T> int g(T, int i = @) { return i; }\ninline int f() { return g(0); }',
 'member-init-lambda':'struct S { int m = [] { return @; }(); };\ninline int f() { return S{}.m; }',
 'template-lambda':'template <class T> int g(T) { auto l = [] { return @; }; return l(); }\ninline int f() { return g(0) + g(0L) - 1; }',
 'template-lambda-dep':'template <class T> int g(T t) { auto l = [=] { return pick(t, 1); }; return l(); }\ninline int f() { return g(A{}); }',
 'template-local-dep':'template <class T> int g(T t) { int x = pick(t, 1); return x; }\ninline int f() { return g(A{}); }',
 'class-template-local':'template <class T> struct S { int g() { int x = @; return x; } };\ninline int f() { return S<int>{}.g(); }',
 'class-template-local-dep':'template <class T> struct S { int g(T t) { int x = pick(t, 1); return x; } };\ninline int f() { return S<A>{}.g(A{}); }',
 'constexpr-lambda':'inline int f() { constexpr int x = [] { return @; }(); return x; }',
 'static-assert-lambda':'inline int f() { static_assert([] { return @; }() == ONE); return 1; }',
 'variable-template-lambda':'template <class T> inline int v = [] { return @; }();\ninline int f() { return v<int>; }',
 'lambda-in-lambda':'inline int f() { auto l = [] { auto k = [] { return @; }; return k(); }; return l(); }',
 'local-class-in-lambda':'inline int f() { auto l = [] { struct L { int g() { int x = @; return x; } }; return L{}.g(); }; return l(); }',
 'init-capture':'inline int f() { auto l = [x = @] { return x; }; return l(); }',
 'local-enum':'inline int f() { enum { e = @ }; return e; }',
 'local-static':'inline int f() { static int x = @; return x; }',
 'local-array-bound':'inline int f() { int a[@]; return sizeof a / sizeof(int); }',
 'condition':'inline int f() { if (int x = @; x) return x; return 0; }',
 'binding':'inline int f() { struct P { int a, b; }; auto [x, y] = P{@, 0}; return x + y; }',
 'local-alias':'inline int f() { using T = char[@]; return sizeof(T); }',
}
F20={
 'concept-lambda':'template <class T> concept c = [] { return @; }() == ONE;\ntemplate <class T> int g(T) { if constexpr (c<T>) return 1; else return 2; }\ninline int f() { return g(0); }',
 'requires-local':'inline int f() { constexpr bool b = requires { @; }; int x = b ? @ : 0; return x; }',
 'template-arg-lambda':'template <auto L> int g() { return L(); }\ninline int f() { return g<[] { return @; }>(); }',
 'requires-clause-lambda':'template <class T> requires ([] { return @; }() == ONE) int g(T) { return 1; }\ntemplate <class T> int g(T, ...) { return 2; }\ninline int f() { return g(0); }',
}
def P(form,size,owned2=False):
    m='#include "own/t.h"\nint main() { return legacy::f(); }\n'
    r={'dep/h.h':D%('acme',size),'own/t.h':O%form.replace('@',C).replace('ONE','1'),'own/m.cpp':m}
    if owned2: r['own/n.cpp']='#include "own/t.h"\nint other() { return legacy::f(); }\n'
    return r
Q={}
for n,t in {**F,**F20}.items():
    Q[n+'-wrong']=(P(t,1),n in F20); Q[n]=(P(t,99),n in F20)
Q['inline-variable-two-units']=(P(F['variable-lambda'],99,True),False); Q['inline-variable-two-units-wrong']=(P(F['variable-lambda'],1,True),False)
for n,(f,late) in Q.items():
    if a and not any(n.startswith(x) for x in a): continue
    for s in S:
        if late and s=='17': continue
        run(n,f,s)
