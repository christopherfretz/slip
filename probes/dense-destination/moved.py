# The destination's hook takes a type of the moved side: its own stream (already in owned code), a base in the destination,
# a template argument from the destination, or a type the moved one only converts to.
P={}
def add(n,d,o,pre='struct S { int n = 0; }; struct V { int v; };\n'):
    for t in ('',', read after'):
        fwd='#pragma once\nnamespace acme {\n'+pre+'}\n'; hook='#pragma once\n#include "t.h"\nnamespace acme {\n'+d+'\n}\n'
        inc=['#include "dep/d.h"\n','#include "own.h"\n']
        P[n+t]=dict(files={'dep/t.h':fwd,'dep/d.h':hook,'own.h':'#pragma once\n#include "dep/t.h"\n'+o,'m.cpp':''.join(inc if not t else inc[::-1])+'int main() { return legacy::f(); }\n'})
L=lambda s:'namespace legacy {\n'+s+'\n}\n'
G='template <class T> S &operator<<(S &s, const T &) { s.n = 7; return s; }'
B='struct B {};\nstruct R : B {};\n'
OB='inline acme::S &operator<<(acme::S &s, const B &) { s.n = 1; return s; }\n'
U='acme::S s; s << legacy::R(); return s.n;'
for w,(o) in (('in a function',L(B+OB+'inline int f() { '+U+' }')),('in a template',L(B+OB)+'template <class T> int use() { acme::S s; s << T(); return s.n; }\n'+L('inline int f() { return use<R>(); }'))):
    add('m stream of the destination, '+w,G,o)
W=L(B+'inline int to_string(const B &) { return 1; }')
add('m base in the destination','inline int to_string(const V &) { return 7; }\ntemplate <class T> int size(const T &) { return 7; }',L('struct R : acme::V { };\ninline int size(const acme::V &) { return 1; }\ninline int f() { return size(R()); }'))
add('m template argument of the destination','template <class T> int size(const T &) { return 7; }',L('template <class T> struct X { };\ntemplate <class T> struct R : X<T> { };\ntemplate <class T> int size(const X<T> &) { return 1; }\ninline int f() { return size(R<acme::V>()); }'))
for w,own in (('ellipsis','inline int size(...) { return 1; }'),):
    add('m converts to a type of the destination, own '+w,'inline int size(V) { return 7; }',L('struct R { operator acme::V() const { return acme::V{0}; } };\n'+own+'\ninline int f() { return size(R()); }'))
    add('m converts, in a template, own '+w,'inline int size(V) { return 7; }',L('struct R { operator acme::V() const { return acme::V{0}; } };\n'+own)+'template <class T> int use() { return size(T()); }\n'+L('inline int f() { return use<R>(); }'))
add('m == over a converted type','inline bool operator==(V, V) { return false; }',L('struct R { operator acme::V() const { return acme::V{0}; } operator bool() const { return true; } };\ninline int f() { return R() == R() ? 1 : 7; }'))
