# Table A: the destination root has a declaration in a read-only header; owned code defines the same in the old root.
P={}
def ns(n,x): return f'namespace {n} {{\n{x}\n}}\n'
def prog(name,dep,own,main,lib=None,b=None,after=False,**k):
    """own.h is owned, dep/d.h read-only; b.cpp has the owned definitions that are not inline"""
    inc=['#include "dep/d.h"\n','#include "own.h"\n']; inc=inc[::-1] if after else inc
    f={'dep/d.h':'#pragma once\n'+dep,'own.h':'#pragma once\n'+own,'m.cpp':''.join(inc)+main}; u=['m.cpp']
    if b is not None: f['b.cpp']=b; u=['b.cpp','m.cpp']
    P[name]=dict(files=f,units=u,lib=('#include "dep/d.h"\n'+lib) if lib else None,**k)
def both(name,*a,**k): prog(name,*a,**k); prog(name+', read after',*a,after=True,**k)
B='#include "dep/d.h"\n#include "own.h"\n'
# the smallest program
P['a0 smallest, h not called']=dict(files={'dep/d.h':'#pragma once\nnamespace acme { int g(int); inline int h() { return g(1); } }\n','m.cpp':'#include "dep/d.h"\nnamespace legacy { int g(int) { return 3; } }\nint main() { return 0; }\n'})
G='int g(int);\ninline int h() { return g(1); }'
def fam(tag,dep,own,b,main,lib): both(tag,ns('acme',dep),own,main,lib=lib,b=b)
fam('a1 function',G,ns('legacy','int g(int);'),B+ns('legacy','int g(int) { return 3; }'),'int main() { return acme::h() * 10 + legacy::g(1); }\n',ns('acme','int g(int) { return 5; }'))
fam('a1c control other type','int g(int *);\ninline int h() { return g(nullptr); }',ns('legacy','int g(int);'),B+ns('legacy','int g(int) { return 3; }'),'int main() { return acme::h() * 10 + legacy::g(1); }\n',ns('acme','int g(int *) { return 5; }'))
fam('a1d control other name','int g2(int);\ninline int h() { return g2(1); }',ns('legacy','int g(int);'),B+ns('legacy','int g(int) { return 3; }'),'int main() { return acme::h() * 10 + legacy::g(1); }\n',ns('acme','int g2(int) { return 5; }'))
fam('a1n function, no library definition',G,ns('legacy','int g(int);'),B+ns('legacy','int g(int) { return 3; }'),'int main() { return legacy::g(1); }\n',None)
both('a1i inline definition',ns('acme',G),ns('legacy','inline int g(int) { return 3; }'),'int main() { return acme::h() * 10 + legacy::g(1); }\n',lib=ns('acme','int g(int) { return 5; }'))
both('a1o conversion overload',ns('acme','int g(long);\ninline int h() { return g(1); }'),ns('legacy','inline int g(int) { return 3; }'),'int main() { return acme::h() * 10 + legacy::g(1); }\n',lib=ns('acme','int g(long) { return 5; }'))
# (b) class: a pointer converts to the dependency's incomplete class only when both are one
CL='struct S;\ninline int pick(const S *) { return 5; }\ninline int pick(const void *) { return 1; }'
both('b1 class, overload',ns('acme',CL),ns('legacy','struct S { int v = 3; };'),'int main() { legacy::S s; return acme::pick(&s) * 10 + s.v; }\n')
both('b1c control other name',ns('acme',CL),ns('legacy','struct S2 { int v = 3; };'),'int main() { legacy::S2 s; return acme::pick(&s) * 10 + s.v; }\n')
both('b2 class, the library has its own',ns('acme','struct S;\nint lib();'),ns('legacy','struct S { int v; S() : v(3) {} };'),'int main() { legacy::S s; return acme::lib() * 10 + s.v; }\n',lib=ns('acme','struct S { int v; S() : v(5) {} };\nint lib() { S s; return s.v; }'))
both('b3 class, no use',ns('acme','struct S;\nint take(S *);'),ns('legacy','struct S { int v = 3; };'),'int main() { legacy::S s; return s.v; }\n')
# (c) variable
fam('c1 variable','extern int v;\ninline int rd() { return v; }',ns('legacy','extern int v;'),B+ns('legacy','int v = 3;'),'int main() { return acme::rd() * 10 + legacy::v; }\n',ns('acme','int v = 5;'))
fam('c1c control other name','extern int w;\ninline int rd() { return w; }',ns('legacy','extern int v;'),B+ns('legacy','int v = 3;'),'int main() { return acme::rd() * 10 + legacy::v; }\n',ns('acme','int w = 5;'))
fam('c1t other type','extern long v;\ninline int rd() { return v; }',ns('legacy','extern int v;'),B+ns('legacy','int v = 3;'),'int main() { return acme::rd() * 10 + legacy::v; }\n',ns('acme','long v = 5;'))
# (d) templates
both('d1 function template',ns('acme','template <class T> int t(T);\ninline int h() { return t(1); }'),ns('legacy','template <class T> int t(T) { return 3; }'),'int main() { return acme::h() * 10 + legacy::t(1); }\n',lib=ns('acme','template <class T> int t(T) { return 5; }\ntemplate int t(int);'))
both('d1c control other parameter',ns('acme','template <class T> int t(T *);\ninline int h() { int i = 0; return t(&i); }'),ns('legacy','template <class T> int t(T) { return 3; }'),'int main() { return acme::h() * 10 + legacy::t(1); }\n',lib=ns('acme','template <class T> int t(T *) { return 5; }\ntemplate int t(int *);'))
both('d2 class template',ns('acme','template <class T> struct S;\ntemplate <class T> int pick(const S<T> *) { return 5; }\ninline int pick(const void *) { return 1; }'),ns('legacy','template <class T> struct S { int v = 3; };'),'int main() { legacy::S<int> s; return acme::pick(&s) * 10 + s.v; }\n')
both('d2c control other name',ns('acme','template <class T> struct S;\ntemplate <class T> int pick(const S<T> *) { return 5; }\ninline int pick(const void *) { return 1; }'),ns('legacy','template <class T> struct S2 { int v = 3; };'),'int main() { legacy::S2<int> s; return acme::pick(&s) * 10 + s.v; }\n')
both('d3 explicit specialization',ns('acme','template <class T> int t(T);\ntemplate <> int t(int);\ninline int h() { return t(1); }'),ns('legacy','template <class T> int t(T);\ntemplate <> inline int t(int) { return 3; }'),'int main() { return acme::h() * 10 + legacy::t(1); }\n',lib=ns('acme','template <> int t(int) { return 5; }'))
# (e) opaque enumeration
EN='enum E : int;\ninline int pick(E) { return 5; }\ninline int pick(int) { return 1; }'
both('e1 opaque enumeration',ns('acme',EN),ns('legacy','enum E : int { A = 3 };'),'int main() { return acme::pick(legacy::A) * 10 + legacy::A; }\n')
both('e1c control other name',ns('acme',EN),ns('legacy','enum E2 : int { A = 3 };'),'int main() { return acme::pick(legacy::A) * 10 + legacy::A; }\n')
# (f) the reverse: owned code declares and calls, another owned unit defines, the dependency defines inline
for t,name in(('f1 reverse','g'),('f1c control other name','g2')):
    both(t,ns('acme',f'inline int {name}(int) {{ return 5; }}\ninline int h() {{ return {name}(1); }}'),ns('legacy','int g(int);'),'int main() { return acme::h() * 10 + legacy::g(1); }\n',b='#include "own.h"\n'+ns('legacy','int g(int) { return 3; }'))
# (g) both define, in one unit; `other` must still move
G2=ns('legacy','inline int g(int) { return 3; }\nstruct Other { int v = 1; };\ninline int other() { return 1; }')
both('g1 both define',ns('acme','inline int g(int) { return 5; }\ninline int h() { return g(1); }'),G2,'int main() { return acme::h() * 10 + legacy::g(1) + legacy::other() - legacy::Other().v; }\n')
both('g1c control other name',ns('acme','inline int g2(int) { return 5; }\ninline int h() { return g2(1); }'),G2,'int main() { return acme::h() * 10 + legacy::g(1) + legacy::other() - legacy::Other().v; }\n')
both('g2 both define a class',ns('acme','struct S { int v = 5; };'),ns('legacy','struct S { int v = 3; };\ninline int other() { return 1; }'),'int main() { return acme::S().v * 10 + legacy::S().v + legacy::other() - 1; }\n')
