# t_n.py: checks of the chain. Nb: the error is in the body of a dependency's macro; Nm: the table through a middle file, entered twice from h.h; Nn: the middle file opens the namespace itself and is entered twice
from run import *
DEP={'dep.h':'#pragma once\nnamespace legacy { struct Only { int v = 1; }; template<class A, class B> struct Two { A a; B b; }; }\n#define PAIR(C) Two<C, Only>\n#define LOST() Only\n'}
T='X(Node)\nX(Leaf)\nX(Text)\n#undef X\n'
C='struct Node { int n = 1; }; struct Leaf { int n = 2; }; struct Text { int n = 3; };\n'
M='#include "h.h"\nnamespace legacy { int count(TempNode a, TempLeaf b) { return a.a.n + b.a.n; } int more(Node n) { return n.n; } }\nint main() { return legacy::count({}, {}) + legacy::more({}) + legacy::apart() + legacy::useKind(legacy::KLeaf); }\n'
E='namespace legacy { inline int useKind(Kind k) { return k; } inline int apart() { return 5; } }\n'
def go(n,src): run(n,src,DEP,modes=('engine','ladders'),show=('c++20',))
if __name__=='__main__':
    go('Nb',{'table.def':T,'h.h':'#pragma once\n#include "dep.h"\nnamespace legacy {\n'+C+'enum Kind {\n#define X(C) K##C,\n#include "table.def"\n};\n#define X(C) using Temp##C = PAIR(C);\n#include "table.def"\n}\n'+E,'m.cpp':M})
    # both entries of mid.inc hold declarations; only the first has the error
    mid='#include "table.def"\n'
    go('Nm',{'table.def':T,'mid.inc':mid,'h.h':'#pragma once\n#include "dep.h"\nnamespace legacy {\n'+C+'enum Kind { KNode, KLeaf };\n#define X(C) using Temp##C = PAIR(C);\n#include "mid.inc"\n#define X(C) using Same##C = C;\n#include "mid.inc"\n}\n'+E,'m.cpp':M.replace('int more(Node n)','int more(SameNode n)')})
    go('Nn',{'table.def':T,'mid.inc':'namespace legacy {\n#include "table.def"\n}\n','h.h':'#pragma once\n#include "dep.h"\nnamespace legacy {\n'+C+'enum Kind { KNode, KLeaf };\n}\n#define X(C) using Temp##C = PAIR(C);\n#include "mid.inc"\n#define X(C) using Same##C = C;\n#include "mid.inc"\n'+E,'m.cpp':M.replace('int more(Node n)','int more(SameNode n)')})
