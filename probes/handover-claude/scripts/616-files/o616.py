"""closures that stand outside a body, not in a template: is there a form whose user is NOT indeterminate and has no row?"""
from o611 import R,M
from o614 import H
P={}
S='sizeof(f(E{}, 0)) == 1 ? 7 : 50'
B='[](int) { return %s; }'%S
BL='[](int) { struct L { M0 m; constexpr L() = default; }; L l; return %s; }'%S.replace('7','l.m.v')
# the local class's default constructor itself selects: M1() depends on f
H1=H+'struct M1 { int v; template<class U = E, int = sizeof(f(U{}, 0)) == 1 ? 1 : 0> static constexpr int k() { return sizeof(f(U{}, 0)) == 1 ? 7 : 50; } constexpr M1() : v(k()) { } };\n'
U={
'var':'decltype(%s) x;\nint g() { return x(0); }\n'%B,
'var_local':'int g() { decltype(%s) x; return x(0); }\n'%B,
'alias':'using A = decltype(%s);\nint g() { return A{}(0); }\n'%B,
'alias_local':'int g() { using A = decltype(%s); return A{}(0); }\n'%B,
'field':'struct K { decltype(%s) x; };\nint g() { return K{}.x(0); }\n'%B,
'static_field':'struct K { static inline decltype(%s) x; };\nint g() { return K::x(0); }\n'%B,
'base':'struct D : decltype(%s) { };\nint g() { return D{}(0); }\n'%B,
'ret':'auto r() -> decltype(%s) { return {}; }\nint g() { return r()(0); }\n'%B,
'param':'int r(decltype(%s) x) { return x(0); }\nint g() { return r({}); }\n'%B,
'param_def':'int r(int x = %s(0)) { return x; }\nint g() { return r(); }\n'%B,
'nttp_call':'template<auto F> int call() { return F(0); }\nint g() { return call<%s>(); }\n'%B,
'nttp_class':'template<auto F> struct K { static int go() { return F(0); } };\nint g() { return K<%s>::go(); }\n'%B,
'targ_type':'template<class F> int call() { return F{}(0); }\nint g() { return call<decltype(%s)>(); }\n'%B,
'targ_class':'template<class F> struct K { static int go() { return F{}(0); } };\nint g() { return K<decltype(%s)>::go(); }\n'%B,
'targ_alias':'template<class F> struct K { static int go() { return F{}(0); } };\nusing A = K<decltype(%s)>;\nint g() { return A::go(); }\n'%B,
'bound':'int g() { char b[(%s(0))]; return sizeof(b); }\n'%B,
'bound_local':'int g() { char b[(%s(0))]; return sizeof(b); }\n'%BL,
'bound_field':'struct K { char b[(%s(0))]; };\nint g() { return sizeof(K); }\n'%B,
'bound_decltype':'template<class F, int N> struct P { F f_; };\ntemplate<class F> int run(P<F, 1>) { return F{}(0); }\nint g() { return sizeof(char[(%s(0))]); }\n'%B,
'width':'struct K { int a : (%s(0) == 7 ? 7 : 3); };\nint g() { K k{}; k.a = 5; return k.a == 5 ? 7 : 50; }\n'%B,
'alignas':'struct alignas(%s(0) == 7 ? 8 : 64) K { };\nint g() { return alignof(K) == 8 ? 7 : 50; }\n'%B,
'alignas_var':'int g() { alignas(%s(0) == 7 ? 8 : 64) char k[1]; return alignof(k) == 8 ? 7 : 50; }\n'%B,
'noexcept':'void k() noexcept(%s(0) == 7) { }\nint g() { return noexcept(k()) ? 7 : 50; }\n'%B,
'explicit':'template<class T> int s(T, decltype(T(0))* = nullptr) { return 1; }\nstruct K { int v; explicit(%s(0) == 7) K(int) : v(50) { } K(long) : v(7) { } };\nint take(K k) { return k.v; }\nint g() { struct Z { operator int() { return 0; } }; K a = 0L; return %s(0); }\n'%(B,B),
'enumerator':'enum K { A = %s(0) };\nint g() { return A; }\n'%B,
'under':'enum K : decltype(%s(0)) { A = %s(0) };\nint g() { return A; }\n'%(B,B),
'case':'int g() { switch (7) { case %s(0): return 7; default: return 50; } }\n'%B,
'if_constexpr':'int g() { if constexpr (%s(0) == 7) return 7; else return 50; }\n'%B,
'sassert':'int g() { static_assert(%s(0) == 7 || %s(0) == 50); return %s(0); }\n'%(B,B,B),
'requires':'int g() { return requires { requires %s(0) == 7; } ? 7 : 50; }\n'%B,
'default_member_type':'struct K { int x = %s(0); };\nint g() { return K{}.x; }\n'%B,
'concept_arg':'template<class T, auto F> concept C = F(0) == 7;\nint g() { return C<int, %s> ? 7 : 50; }\n'%B,
'var_tmpl':'template<class T> constexpr int n = %s(0);\nint g() { return n<int>; }\n'%B,
'cast':'int g() { return static_cast<decltype(%s)>(decltype(%s){})(0); }\n'%(B,B) if 0 else 'int g() { auto p = +%s; return p(0); }\n'%B,
'sizeof_bound_static':'template<int N> int cnt() { return N; }\nint g() { return cnt<sizeof(char[(%s(0))])>(); }\n'%B,
}
for n,t in U.items(): P[n]=(R,{'m.cpp':H+t+M,'STD':'c++20'})
