from progs import m,H,SPEC
P={}
def T(n,pol,files): P[n]=(pol,files)
O='int other() { return 0; }\n'
# collision: with the blocked opening gone, a mover meets the same name already in mason
T('collide','stay llvm::M\n',{'s.h':H(SPEC)+'namespace mason { struct Q { int n = 0; }; }\n','m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':'#define PAIR(A, B) struct A; struct B;\n#include "s.h"\nnamespace llvm {\nPAIR(M, N)\nstruct Q { int n = 0; };\n}\n'+O})
T('collide_nostay','',{'s.h':H(SPEC)+'namespace mason { struct Q { int n = 0; }; }\n','m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':'#include "s.h"\nnamespace llvm {\nstruct Q { int n = 0; };\n}\n'+O})
# friend tie, base tie, member-class tie, alias tie: hold in one header, partner in another
for k,d,u in [('friend','struct N { friend int peek(N &); int n = 0; }; inline int peek(N &x) { return x.n; }','0'),
              ('nested','struct N { struct I; int n = 0; }; struct N::I { int v = 0; };','llvm::N::I().v'),
              ('guide','template <class T> struct N { N(T) {} int n = 0; }; template <class T> N(T) -> N<T>;','llvm::N(1).n'),
              ('vartmpl','template <class T> struct N { int n = 0; }; template <class T> struct N<T *> { int n = 0; }; template <> struct N<int> { int n = 0; };','llvm::N<int>().n')]:
    f='template <class T> struct B;' if k in('guide','vartmpl') else 'struct B;'
    T('tie_'+k,'stay llvm::M\n',{'s.h':H(d),'m.cpp':m('s.h',u),'other.cpp':'#define PAIR(A, B) struct A; '+f+'\nnamespace llvm {\nPAIR(M, N)\n}\n'+O})
