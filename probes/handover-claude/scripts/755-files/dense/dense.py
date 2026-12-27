# A dense destination: it already has unconstrained hooks and operators. `exact`: the owned code has its own for exactly that type
# (the image is right, everything should move); `base`: its own takes a base (the destination's template wins after the move);
# `none`: it has none and uses a built-in or std's.
P={}
def add(n,d,o,m='int main() { return legacy::f(); }\n',pre=''):
    for t,i in(('','#include "dep/d.h"\n#include "own.h"\n'),(', read after','#include "own.h"\n#include "dep/d.h"\n')):
        P[n+t]=dict(files={'dep/d.h':'#pragma once\nnamespace acme {\n'+d+'\n}\n','own.h':'#pragma once\n'+o,'m.cpp':pre+i+m})
L=lambda s:'namespace legacy {\n'+s+'\n}\n'
T='struct B { int v = 0; };\nstruct R : B {};\n'
H={'==':('template <class T> bool operator==(const T &, const T &) { return false; }','inline bool operator==(const X &, const X &) { return true; }','return r == r ? 1 : 7;'),
   '<<':('template <class O, class T> O &operator<<(O &o, const T &) { o.n = 7; return o; }','struct Out { int n = 0; };\ninline Out &operator<<(Out &o, const X &) { o.n = 1; return o; }','legacy::Out o; o << r; return o.n;'),
   'begin/end':('inline int x[1] = {7};\ntemplate <class T> const int *begin(const T &) { return x; }\ntemplate <class T> const int *end(const T &) { return x + 1; }','inline int y[1] = {1};\ninline const int *begin(const X &) { return y; }\ninline const int *end(const X &) { return y + 1; }','int s = 0; for (int i : r) s += i; return s;'),
   'swap':('template <class T> void swap(T &a, T &) { a.v = 7; }','inline void swap(X &a, X &) { a.v = 1; }','swap(r, r); return r.v;'),
   'to_string':('template <class T> int to_string(const T &) { return 7; }','inline int to_string(const X &) { return 1; }','return to_string(r);')}
for h,(d,l,u) in H.items():
    for k,x in(('exact','R'),('base','B')):
        o=T+l.replace('X',x)+'\n'
        add(f'{h} {k}',d,L(o+'inline int f() { R r; '+u.replace('legacy::','')+' }'))
        add(f'{h} {k}, in a template',d,L(o)+'template <class T> int use(T r) { '+u+' }\n'+L('inline int f() { return use(R()); }'))
add('== none, enumeration',H['=='][0],L('enum E { a = 1, b = 1 };\ninline int f() { return a == b ? 1 : 7; }'))
add('== none, conversion',H['=='][0],L('struct R { operator int() const { return 1; } };\ninline int f() { return R() == R() ? 1 : 7; }'))
add('swap none, using std::swap',H['swap'][0],L('struct R { int v = 1; };\ninline int f() { R a, b; using std::swap; swap(a, b); return a.v; }'),pre='#include <utility>\n')
add('swap none, inside std::reverse',H['swap'][0],L('struct R { int v = 1; };\ninline int f() { R a[2]; std::reverse(a, a + 2); return a[0].v; }'),pre='#include <algorithm>\n')
add('begin none, member begin',H['begin/end'][0],L('struct R { int d[1] = {1}; const int *begin() const { return d; } const int *end() const { return d + 1; } };\ninline int f() { R r; int s = 0; for (int i : r) s += i; return s; }'))
add('begin none, using std::begin',H['begin/end'][0],L('struct R { int d[1] = {1}; const int *begin() const { return d; } };\ninline int f() { const R r; using std::begin; return *begin(r); }'),pre='#include <iterator>\n')
add('begin none, array',H['begin/end'][0],L('struct R { int v = 1; };\ninline int f() { R a[1]; int s = 0; for (R &r : a) s += r.v; return s; }'))
for w,k in(('constexpr template','constexpr '),('ordinary template','')):
    add(f'swap none, {w} calls swap',H['swap'][0].replace('void swap','constexpr void swap'),L('struct R { int v = 1; };')+f'template <class T> {k}int use(T a) {{ T b = a; using std::swap; swap(a, b); return a.v; }}\n'+L('inline int f() { return use(R()); }'),pre='#include <utility>\n')
    add(f'to_string base, {w}',H['to_string'][0],L(T+'constexpr int to_string(const B &) { return 1; }')+f'template <class T> {k}int use(T a) {{ return to_string(a); }}\n'+L('inline int f() { return use(R()); }'))
