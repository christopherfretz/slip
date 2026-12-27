from progs import m,H,SPEC
P={}
O='int other() { return 0; }\n'
def T(n,pol,mid,s='namespace mason { struct Q { int n = 0; }; }\n'): P[n]=(pol,{'s.h':H(SPEC)+s,'m.cpp':m('s.h','llvm::S<const int>().v - 2'),'other.cpp':'#define PAIR(A, B) struct A; struct B;\n#include "s.h"\nnamespace llvm {\n'+mid+'}\n'+O})
Q='struct Q { int n = 0; };\n'
T('plainstay','stay llvm::M\n','struct M; struct N;\n'+Q)
T('plainstay_lines','stay llvm::M\n','struct M;\nstruct N;\n'+Q)
T('bothstay','stay llvm::M\nstay llvm::N\n','PAIR(M, N)\n'+Q)
T('stayN_plain','stay llvm::M\n','struct M;\n'+Q)
T('nocollide','stay llvm::M\n','PAIR(M, N)\n'+Q,'')
T('collide','stay llvm::M\n','PAIR(M, N)\n'+Q)
