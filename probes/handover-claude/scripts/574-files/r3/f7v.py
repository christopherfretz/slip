# F7 variants: a tie keeps the overload; its parameter type and the calling template move.
U="using namespace detail;"; I='#include "dep/dep.h"\n'
DEP="#pragma once\nnamespace legacy { namespace detail { inline constexpr int inner = 4; } namespace n1 { struct E { char c[1]; }; } }\n"
G="int g() { return legacy::add(legacy::T{0}); }\n"
A=I+'namespace legacy { int f() { return 0; } '+U+' }\nint g();\nint main() { return g(); }\n'
T0="struct T { int q; }; "
def ty(s): return "namespace legacy { "+T0+s+" }\n// apart\n// apart\n"
def ext(u): return 'namespace legacy {\nextern "C++" {\n'+u+'\n}\n}\n'
def mac(u): return '#define BODY '+u.replace('\n',' ')+'\nnamespace legacy { BODY }\n'
OV={ # name: (types and template, overload)
 'operator':("template <class X> int operator+(X, long) { return 1; } template <class X> int add(X x) { return x + 0; }","inline int operator+(T, int) { return 4; }"),
 'function':("template <class X> int hv(X, long) { return 1; } template <class X> int add(X x) { return hv(x, 0); }","inline int hv(T, int) { return 4; }"),
 'if-constexpr':("template <class X> int add(X x) { if constexpr (requires { hook(x); }) return 4; else return 1; }","inline int hook(T) { return 4; }"),
 'concept':("template <class X> concept Hooked = requires(X x) { hook(x); }; template <class X> int add(X) { return 1; } template <Hooked X> int add(X) { return 4; }","inline int hook(T) { return 4; }"),
 'noexcept':("template <class X> int hv(X, long) { return 1; } template <class X> int add(X x) { return noexcept(hv(x, 0)) ? 4 : 1; }","inline int hv(T, int) noexcept { return 4; }"),
 'sizeof':("template <class X> char hv(X, long) { return 1; } template <class X> int add(X x) { return sizeof(hv(x, 0)); }","inline int hv(T, int) { return 4; }"),
 'default-arg':("template <class X> int hv(X, long) { return 1; } template <class X> int add(X x, int r = hv(X{}, 0)) { return r; }","inline int hv(T, int) { return 4; }"),
 'equal-rewritten':("template <class X> bool operator==(X, X) { return false; } template <class X> int add(X x) { return x != x ? 1 : 4; }","inline bool operator==(T, T) { return true; }"),
 'spaceship':("template <class X> int operator<=>(X, X) { return 0; } template <class X> int add(X x) { return x < x ? 4 : 1; }","inline int operator<=>(T, T) { return -1; }"),
 'constexpr':("template <class X> constexpr int hv(X, long) { return 1; } template <class X> int add(X) { constexpr int r = hv(X{}, 0); char c[r]; return sizeof c; }","constexpr int hv(T, int) { return 4; }"),
 'var-template':("template <class X> constexpr int hv(X, long) { return 1; } template <class X> inline constexpr int val = hv(X{}, 0); template <class X> int add(X) { return val<X>; }","constexpr int hv(T, int) { return 4; }"),
 'lambda':("template <class X> int hv(X, long) { return 1; } template <class X> int add(X x) { return [](auto y) { return hv(y, 0); }(x); }","inline int hv(T, int) { return 4; }"),
 'range-for':("template <class X> int add(X x) { int r = 0; for (int i : x) r += i; return r; } struct Four { int v[1] = {4}; }; inline Four four; template <class X> int *begin(X &) { return four.v; } template <class X> int *end(X &) { return four.v; }","inline int *end(T &) { return four.v + 1; }"),
 'member':("template <class X> int hv(X, long) { return 1; } template <class X> struct M { int m(X x) { return hv(x, 0); } }; template <class X> int add(X x) { return M<X>().m(x); }","inline int hv(T, int) { return 4; }"),
 'explicit-inst':("template <class X> int hv(X, long) { return 1; } template <class X> int add(X x) { return hv(x, 0); }","inline int hv(T, int) { return 4; }"),
 'specialization':("template <class X> struct Tr { static constexpr int v = 1; }; template <class X> int add(X) { return Tr<X>::v; }","template <> struct Tr<T> { static constexpr int v = 4; };"),
 'fn-specialization':("template <class X> int add(X) { return 1; }","template <> inline int add<T>(T) { return 4; }"),
}
P={}
def put(n,files,pol='stay legacy::f\n'):
    P[n]={'files':dict(files,**{'dep/dep.h':DEP}),'policy':pol}
for n,(t,o) in OV.items():
    g=G if n!='explicit-inst' else "template int legacy::add(legacy::T);\n"+G
    for w,wrap in (('ext',ext),('mac',mac)):
        b=wrap(U+'\n'+o)
        put(f'{n}-{w}',{'a.cpp':A,'b.cpp':I+ty(t)+b+g})
        put(f'{n}-{w}-hdr',{'a.cpp':A,'b.cpp':'#include "h.h"\n'+g,'h.h':'#pragma once\n'+I+ty(t)+b})
t,o=OV['operator']
# the caller in a third file; the tie made by another tie; the caller's unit without the tied file's text
put('third-file',{'a.cpp':A,'b.cpp':'#include "h.h"\n'+ext(U+'\n'+"int operator+(T, int) { return 4; }"),'c.cpp':'#include "h.h"\nnamespace legacy { int operator+(T, int); }\n'+G,'h.h':'#pragma once\n'+I+ty(t)})
N="using namespace n1;"
put('chained',{'a.cpp':A,'b.cpp':I+ty(t)+ext(N+'\n'+o)+G,'d.cpp':I+'namespace legacy { '+U+' '+N+' }\n'})
put('nested',{'a.cpp':A,'b.cpp':I+ty(t)+ext('extern "C++" {\n'+U+'\n'+o+'\n}')+G})
put('control-ext',{'a.cpp':A,'b.cpp':I+ty(t)+ext(o)+G})
put('control-hdr',{'a.cpp':A,'b.cpp':'#include "h.h"\n'+G,'h.h':'#pragma once\n'+I+ty(t)+ext(o)})
