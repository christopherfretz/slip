import o620
from o611 import R,M
P={}
X='struct X { int a; ~X() { } };\n'; UU='int g() { union U { X x; U() { } ~U() { } }; static U u; return h(&u.x); }\n'
U={
'outer_scalar':'template<class T> int h(T x) { auto l = [](auto* p) { using I = T; p->I::~I(); }; l(&x); return %; }\nint g() { return h(1); }\n',
'outer_scalar_nd':'template<class T> int h(T x) { auto l = [](auto* p) { using I = int; p->I::~I(); }; l(&x); return %; }\nint g() { return h(1); }\n',
'outer_class':X+'template<class T> int h(T* q) { auto l = [](auto* p) { p->X::~X(); }; l(q); return %; }\n'+UU,
'ctl_unqualified':'template<class T> int h(T x) { auto l = [](auto* p) { using I = T; p->~I(); }; l(&x); return %; }\nint g() { return h(1); }\n',
'ctl_no_lambda':'template<class T> int h(T x) { using I = T; T* p = &x; p->I::~I(); return %; }\nint g() { return h(1); }\n',
}
for n,u in U.items():
    P[n]=(R,{'a.cpp':o620.H+u.replace('%',o620.D)+M}); P[n+'.r']=(R,{'a.cpp':o620.H+u.replace('%','7')+M})
