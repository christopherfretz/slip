import o620
from o611 import R,M
P={}
U={
'scalar_t':'template<class T> int h(T* p) { using I = T; p->I::~I(); return @; }\nint g() { int x = 0; return h(&x); }\n',
'class_t':'struct X { int a; ~X() { } };\ntemplate<class T> int h(T* p) { p->X::~X(); return @; }\nint g() { union U { X x; U() { } ~U() { } }; static U u; return h(&u.x); }\n',
'glambda_plain':'int g() { int x = 0; return [](auto* p) { using I = int; p->I::~I(); return @; }(&x); }\n',
'glambda_in_t':'template<class T> int h(T x) { return [](auto* p) { using I = T; p->I::~I(); return @; }(&x); }\nint g() { return h(1); }\n',
'glambda_in_t_nd':'template<class T> int h(T x) { return [](auto* p) { using I = int; p->I::~I(); return @; }(&x); }\nint g() { return h(1); }\n',
'member_t_of_class_t':'template<class T> struct K { template<class U> static int m(U* p) { using I = T; p->I::~I(); return @; } };\nint g() { int x = 0; return K<int>::m(&x); }\n',
'glambda_in_t_class':'struct X { int a; ~X() { } };\ntemplate<class T> int h(T* q) { return [](auto* p) { p->X::~X(); return @; }(q); }\nint g() { union U { X x; U() { } ~U() { } }; static U u; return h(&u.x); }\n',
'local_class_in_t':'template<class T> int h(T x) { struct L { static int m(T* p) { using I = T; p->I::~I(); return @; } }; return L::m(&x); }\nint g() { return h(1); }\n',
}
for n,u in U.items():
    P[n]=(R,{'a.cpp':o620.H+u.replace('@',o620.S)+M}); P[n+'.r']=(R,{'a.cpp':o620.H+u.replace('@','7')+M})
