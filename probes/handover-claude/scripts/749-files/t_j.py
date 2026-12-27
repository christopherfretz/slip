from t_b import *
import sys
# the shape of lib/IR without a policy: a dependency declares Ctx, so Ctx stays; the table's classes befriend it and stay with it
DN={'dep.h':'#pragma once\nnamespace legacy { class Ctx; inline int take(Ctx &) { return 0; } template <class T> struct Box { T *p; }; }\n'}
C3='''class Impl;
class Node { friend class Impl; public: int n = 1; };
class Leaf { friend class Impl; public: int n = 2; };
class Text { friend class Impl; public: int n = 4; };
class Ctx { friend class Impl; int s = 0; public: int f(Node &n) { return n.n; } };
class Impl { public: int g(Ctx &c) { return c.s; } };
'''
def F(h,body,main,extra=''):
    return {'table.def':TAB,'h.h':'#pragma once\n#include "dep.h"\nnamespace legacy {\n'+h+'}\n','m.cpp':'#include "h.h"\nnamespace legacy { '+body+' int apart() { return 8; } }\nint main() { legacy::Node n; legacy::Leaf l; legacy::Text t; legacy::Ctx c; return '+main+' + legacy::take(c) + legacy::Impl().g(c) + legacy::apart(); }\n'}
FWD='#define LEAF(C) class C;\n#include "table.def"\n'
P={
 # an alias whose name is pasted, a function that uses it
 'alias':F(FWD+'#define LEAF(C) using Temp##C = Box<C>;\n#include "table.def"\n'+C3+'inline int count(TempNode a, TempLeaf b, TempText c) { return a.p->n + b.p->n + c.p->n; }\n','int more(TempNode a) { return a.p->n; }','legacy::count({&n}, {&l}, {&t}) + legacy::more({&n})'),
 # an enumeration and a switch over it
 'enum':F(FWD+C3+'enum Kind {\n#define LEAF(C) K##C,\n#include "table.def"\n};\ninline int name(Kind k) {\n  switch (k) {\n#define LEAF(C) case K##C: return sizeof(C) + K##C;\n#include "table.def"\n  }\n  return 0;\n}\n','int more(Kind k) { return name(k); }','legacy::more(legacy::KLeaf) + legacy::name(legacy::KText)'),
 # explicit specializations
 'spec':F(FWD+C3+'template <class T> struct Info { static constexpr int v = 0; };\n#define LEAF(C) template <> struct Info<C> { static constexpr int v = sizeof(C) + 1; };\n#include "table.def"\n','int more() { return Info<Node>::v; }','legacy::more() + legacy::Info<legacy::Leaf>::v'),
 # a function per class
 'func':F(FWD+C3+'#define LEAF(C) inline int visit##C(C &c) { return c.n; }\n#include "table.def"\n','int more(Node &n) { return visitNode(n); }','legacy::more(n) + legacy::visitLeaf(l)'),
}
if __name__=='__main__':
    for k in (sys.argv[1].split(',') if len(sys.argv)>1 else P): run('J'+k,P[k],DN,show=())
