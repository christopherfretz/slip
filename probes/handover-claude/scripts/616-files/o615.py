"""closures without a number that are CALLED at run time: the user is indeterminate."""
from o611 import R,M
from o614 import H
P={}
B='[](int) { return sizeof(f(T{}, 0)) == 1 ? 7 : 50; }'
BL='[] { struct L { M0 m; L() = default; }; L l; return sizeof(f(T{}, 0)) == 1 ? l.m.v : 50; }'
U={
'c_deftype':'template<class T, class F = decltype(%s)> struct D { static int v() { return F{}(0); } };\nint g() { return D<E>::v(); }\n'%B,
'c_defval':'template<class T, auto F = %s> struct D { static int v() { return F(0); } };\nint g() { return D<E>::v(); }\n'%B,
'c_alias':'template<class T> using A = decltype(%s);\nint g() { return A<E>{}(0); }\n'%B,
'c_ret':'template<class T> auto r() -> decltype(%s) { return {}; }\nint g() { return r<E>()(0); }\n'%B,
'c_base':'template<class T> struct D : decltype(%s) { };\nint g() { return D<E>{}(0); }\n'%B,
'c_fdef':'template<class T, class F = decltype(%s)> int w() { return F{}(0); }\nint g() { return w<E>(); }\n'%B,
'c_deftype_local':'template<class T, class F = decltype(%s)> struct D { static int v() { return F{}(); } };\nint g() { return D<E>::v(); }\n'%BL,
}
for n,t in U.items(): P[n]=(R,{'m.cpp':H+t+M,'STD':'c++20'})
