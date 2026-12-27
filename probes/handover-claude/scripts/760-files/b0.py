# The two programs of the brief for B: the acme part read-only, the legacy part owned
P={}
V='namespace acme {\nstruct V { int v; operator int() const { return v; } };\ntemplate <class E> V operator|(E, E) { return V{2}; }\n}\n'
E='namespace legacy {\nenum E { a = 1, b = 1 };\ninline int f() { return a | b; }\n}\n'
R='namespace acme {\ninline int x[1] = {2};\ntemplate <class T> const int *begin(const T &) { return x; }\ntemplate <class T> const int *end(const T &) { return x + 1; }\n}\n'
L='namespace legacy {\nstruct B {};\nstruct R : B {};\ninline int y[1] = {1};\ninline const int *begin(const B &) { return y; }\ninline const int *end(const B &) { return y + 1; }\n}\n'
def add(n,d,o,m):
    for t,i in(('','#include "dep/d.h"\n#include "own.h"\n'),(', read after','#include "own.h"\n#include "dep/d.h"\n')):
        P[n+t]=dict(files={'dep/d.h':'#pragma once\n'+d,'own.h':'#pragma once\n'+o,'m.cpp':i+m})
add('B1 built-in |',V,E,'int main() { return legacy::f(); }\n')
add('B2 range-for',R,L,'int main() { legacy::R r; int s = 0; for (int i : r) s += i; return s; }\n')
# The same choice with no conversion that differs: a const object, legacy takes `T &`, acme the more specialized `const T &`
for n,ty in(('B3 range-for, no conversion differs','template <class T> const int *%s(T &) { return y%s; }'),):
    L2='namespace legacy {\nstruct R {};\ninline int y[1] = {1};\n'+ty%('begin','')+'\n'+ty%('end',' + 1')+'\n}\n'
    add(n,R,L2,'int main() { const legacy::R r; int s = 0; for (int i : r) s += i; return s; }\n')
    add(n+', in a template',R,L2,'template <class T> int sum(const T &r) { int s = 0; for (int i : r) s += i; return s; }\nint main() { return sum(legacy::R()); }\n')
    add(n+', in a moved template',R,L2+'namespace legacy {\ntemplate <class T> int sum(const T &r) { int s = 0; for (int i : r) s += i; return s; }\n}\n','int main() { return legacy::sum(legacy::R()); }\n')
    # only `end` changes: y+1 against x+1 is no comparison; so `end` alone gives another length
R4='namespace acme {\ntemplate <class T> const int *end(const T &r) { return r.p + 2; }\n}\n'
L4='namespace legacy {\nstruct R { const int *p; };\ntemplate <class T> const int *begin(T &r) { return r.p; }\ntemplate <class T> const int *end(T &r) { return r.p + 1; }\n}\n'
add('B4 range-for, only end',R4,L4,'int main() { int a[] = {1, 1}; const legacy::R r{a}; int s = 0; for (int i : r) s += i; return s; }\n')
Bi='namespace acme {\ntemplate <class T> int operator%s(const T &, const T &) { return 2; }\n}\n'
