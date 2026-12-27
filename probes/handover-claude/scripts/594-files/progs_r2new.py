"""Round 2: forms of C++20/23, and declarations whose context is an opening of another inclusion."""
P={}
def p(n,m,**x): P[n]={'m.cpp':m,**{k.replace("_","."):v for k,v in x.items()}}
R0='int main() { return legacy::k() - 3; }\n'
for n,b in {'fn':'namespace a { } int k() { return 3; }','tmpl':'namespace a { } template int t<int>(int); int k() { return 3; }','q':'namespace a { int q(); } int a::q() { return 3; } int k() { return 3; }','two':'namespace a { struct Z { int z; }; } namespace a { int q() { return 3; } } int k() { return a::q(); }'}.items():
    p('inc-'+n,'namespace legacy { template <class T> int t(T) { return 2; } }\nnamespace legacy {\n#include "x.h"\n}\n'+R0,x_h='#define B '+b+'\nB\n')
    p('in-'+n,'namespace legacy { template <class T> int t(T) { return 2; } }\nnamespace legacy {\n#define B '+b+'\nB\n}\n'+R0)
    P['inc-'+n+'-stay']=dict(P['inc-'+n],policy='stay legacy::k\n')
    P['in-'+n+'-stay']=dict(P['in-'+n],policy='stay legacy::k\n')
p('inline20','#define B namespace legacy::inline v1 { struct A { int x; }; int f(); } namespace legacy::inline v1 { int f() { return 3; } }\nB\nint main() { return legacy::f() - legacy::v1::A{3}.x; }\n')
p('inline20_scope','#define B namespace legacy::inline v1 { } int legacy::v1::f() { return 3; }\nnamespace legacy::inline v1 { int f(); }\nB\nint main() { return legacy::f() - 3; }\n')
p('concept20','#define B namespace legacy { template <class T> concept C = sizeof(T) == 4; } namespace legacy { template <C T> int f(T t) { return t; } }\nB\nint main() { return legacy::f(3) - 3; }\n')
p('concept20_scope','namespace legacy { template <class T> concept C = sizeof(T) == 4; struct S { template <C T> int m(T); }; }\n#define B namespace legacy { } template <legacy::C T> int legacy::S::m(T t) { return t; }\nB\nint main() { return legacy::S().m(3) - 3; }\n')
p('requires20_ei','namespace legacy { template <class T> requires (sizeof(T) == 4) int f(T t) { return t; } }\n#define B namespace legacy { } template int legacy::f<int>(int);\nB\nint main() { return legacy::f(3) - 3; }\n')
p('explicit_this23','#define B namespace legacy { struct S { int v; int m(this S s); }; } namespace legacy { int S::m(this S s) { return s.v; } }\nB\nint main() { return legacy::S{3}.m() - 3; }\n')
p('explicit_this23_scope','namespace legacy { struct S { int v; int m(this S s); }; }\n#define B namespace legacy { } int legacy::S::m(this S s) { return s.v; }\nB\nint main() { return legacy::S{3}.m() - 3; }\n')
p('spaceship20','#define B namespace legacy { struct S { int v; auto operator<=>(const S&) const = default; }; } namespace legacy { int f(S a, S b) { return a < b ? 3 : 0; } }\n#include <compare>\nB\nint main() { return legacy::f({1}, {2}) - 3; }\n')
p('consteval20','#define B namespace legacy { consteval int c() { return 3; } } namespace legacy { constinit int g = c(); int f() { return g; } }\nB\nint main() { return legacy::f() - 3; }\n')
p('usingenum20','#define B namespace legacy { enum class E { a = 3 }; } namespace legacy { using enum E; int f() { return int(a); } }\nB\nint main() { return legacy::f() - 3; }\n')
p('guide17','#define B namespace legacy { template <class T> struct W { T t; W(T); }; W(char) -> W<int>; } namespace legacy { template <class T> W<T>::W(T x) : t(x) {} int f() { return sizeof(W(\'a\').t) - 1; } }\nB\nint main() { return legacy::f() - 3; }\n')
p('attr','#define B namespace [[deprecated]] legacy { int g(); } int legacy::f() { return 3; }\nnamespace legacy { int f(); }\nB\nint main() { return legacy::f() - 3; }\n')
p('ro-open','#include "dep/d.h"\n#define B namespace legacy { } int legacy::f() { return 3; }\nB\nnamespace legacy { int own() { return 3; } }\nint main() { return legacy::own() - 3; }\n'); P['ro-open'].update({'dep/d.h':'#pragma once\nnamespace legacy { int f(); int dep(); }\n','ro':'dep'})
