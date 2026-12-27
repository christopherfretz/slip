"""the 13 unnumbered-closure kinds as migrations: the changed call stands in a closure of a concept, a template signature or a default template argument."""
from o611 import R,M
P={}
H='''namespace llvm::msys { struct E { }; template<class T> char f(const T&, ...); }
namespace llvm::sys { int f(const msys::E&, int); inline int other() { return 1; } }
using E = llvm::msys::E;
struct M0 { int v; constexpr M0() : v(7) { } };
'''
B='[] { return sizeof(f(T{}, 0)) == 1 ? 7 : 50; }()'
L='[] { struct L { M0 m; constexpr L() = default; }; L l; return sizeof(f(T{}, 0)) == 1 ? l.m.v : 50; }()'
LI=L.replace(' constexpr L() = default;','')
def con(b): return 'template<class T> concept C = %s;\nint g() { return C<E> ? 7 : 50; }\n'%b
U={
'direct':con('sizeof(f(T{}, 0)) == 1'),
'lambda':con(B+' == 7'),'lambda_local':con(L+' == 7'),'lambda_local_impl':con(LI+' == 7'),
'requires_nested':con('requires { requires %s == 7; }'%B),
'deftmplarg':'template<class T, int I = %s> struct D { static const int v = I; };\nint g() { return D<E>::v; }\n'%B,
'ftmpl_req':'template<class T> int w() requires (%s == 7) { return 7; }\ntemplate<class T> int w() { return 50; }\nint g() { return w<E>(); }\n'%B,
'deftype':'template<class T, class A = char[(%s)]> struct D { static const int v = sizeof(A); };\nint g() { return D<E>::v; }\n'%B,
'defval':'template<class T, int I = %s> int w() { return I; }\nint g() { return w<E>(); }\n'%B,
'alias':'template<class T> using A = char[(%s)];\nint g() { return sizeof(A<E>); }\n'%B,
'ret':'template<int N> struct I { static const int v = N; };\ntemplate<class T> I<%s> w(T);\nint g() { return decltype(w(E{}))::v; }\n'%B,
'base':'template<int N> struct I { static const int v = N; };\ntemplate<class T> struct D : I<%s> { };\nint g() { return D<E>::v; }\n'%B,
'fdef':'template<class T> int w(T, int x = %s) { return x; }\nint g() { return w(E{}); }\n'%B,
'deftype_local':'template<class T, class A = char[(%s)]> struct D { static const int v = sizeof(A); };\nint g() { return D<E>::v; }\n'%L,
}
for n,t in U.items(): P[n]=(R,{'m.cpp':H+t+M,'STD':'c++20'})
