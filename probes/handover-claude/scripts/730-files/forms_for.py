import runpy
B = runpy.run_path('$BUILD/changed-scratch/att/programs.py'); MAIN = B['MAIN']; run = B['run']
IT = '''namespace other { struct It { const int *p; }; struct Any { It i; Any(It x) : i(x) {} };
%s
struct R { int a[3] = {1, 2, 4}; %s };
%s }
'''
MEM = 'It begin() const { return {a}; } It end() const { return {a + 3}; }'
NE = 'inline bool operator!=(It a, It b) { return a.p != b.p; }\n'; INC = 'inline It &operator++(It &a) { ++a.p; return a; }\n'; DE = 'inline int operator*(It a) { return *a.p; }\n'
SUM = 'template <class T> struct Sum { static int of(const T &r) { int s = 0; for (int v : r) s += v; return s; } };\n'
GEN = 'template <class T> struct Sum { static int of(const T &r) { return [](const auto &q) { int s = 0; for (int v : q) s += v; return s; }(r); } };\n'
PLG = 'inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };\n'
F = {
 'ne': (MEM, INC + DE + 'inline bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }\n', 'inline bool operator!=(other::It a, other::It b) { return a.p != b.p; }\n'),
 'inc': (MEM, NE + DE + 'struct Ref { It &i; Ref(It &x) : i(x) {} }; inline void operator++(Ref a) { a.i.p = a.i.p + 1 + (*a.i.p == 1); }\n', 'inline other::It &operator++(other::It &a) { ++a.p; return a; }\n'),
 'deref': (MEM, NE + INC + 'inline int operator*(Any a) { return *a.i.p + 1; }\n', 'inline int operator*(other::It a) { return *a.p; }\n'),
 'eq20': (MEM, INC + DE + 'inline bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }\n', 'inline bool operator==(other::It a, other::It b) { return a.p == b.p; }\n'),
}
CALL = 'Sum<other::R>::of(other::R())'
P = {}
def add(n, body, call, r, o, lost):
    ops = IT % ('', r, o)
    P['own_' + n] = {'dep/op.h': '#pragma once\n' + ops + 'namespace legacy {\n' + lost + '}\n', 'own.h': '#pragma once\n#include "dep/op.h"\nnamespace legacy {\n' + body + '}\n', 'a.cpp': run('return %s;' % call), 'after': []}
    P['ro_' + n] = {'dep/other.h': '#pragma once\n' + ops, 'dep/sum.h': '#pragma once\nnamespace legacy {\n' + body + '}\n',
      'own.h': '#pragma once\n#include "dep/other.h"\nnamespace legacy {\n' + lost + '}\n#include "dep/sum.h"\n', 'a.cpp': run('return %s;' % call), 'after': ['Sum', 'sum']}
for k, (r, o, l) in F.items():
    add('for_' + k, SUM, CALL, r, o, l)
    add('forlam_' + k, GEN, CALL, r, o, l)
    add('forplain_' + k, PLG, 'sum(other::R())', r, o, l)
# begin found by the argument's template argument
P['own_for_begin'] = {
 'dep/op.h': '#pragma once\nnamespace other { template <class T> struct Rg { int a[3] = {1, 2, 4}; };\ntemplate <class X> const int *begin(const X &r) { return r.a + 1; }\ntemplate <class T> const int *end(const Rg<T> &r) { return r.a + 3; } }\nnamespace legacy {\ntemplate <class T> const int *begin(const other::Rg<T> &r) { return r.a; }\n}\n'.replace(', class L>', '>').replace(', L...)', ', ...)'),
 'own.h': '#pragma once\n#include "dep/op.h"\nnamespace legacy {\nstruct Tag {};\n' + SUM + '}\n', 'a.cpp': run('return Sum<other::Rg<Tag>>::of(other::Rg<Tag>());'), 'after': []}
P['own_for_right'] = {'dep/op.h': '#pragma once\n' + IT % ('', MEM, NE + INC + DE) + 'namespace legacy { struct Z {}; inline bool operator!=(Z, Z) { return false; } inline Z operator*(Z) { return Z(); } }\n',
 'own.h': '#pragma once\n#include "dep/op.h"\nnamespace legacy {\n' + SUM + '}\n', 'a.cpp': run('return %s;' % CALL), 'after': []}
P['own_forlam_right'] = {**P['own_for_right'], 'own.h': P['own_for_right']['own.h'].replace(SUM, GEN)}
P['own_forplain_right'] = {**P['own_for_right'], 'own.h': P['own_for_right']['own.h'].replace(SUM, PLG), 'a.cpp': run('return sum(other::R());')}
for v in P.values(): v['opts'] = ['--closed-world']; v['cc'] = ['clang++-19', 'g++-13']
