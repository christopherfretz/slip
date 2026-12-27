# WP-602 shapes: ../dep/dep.h is read-only (only src is owned); needs OPT=--closed-world
H='#include "dep.h"\nnamespace llvm { inline int f() { return 7; } }\n'
M='int main() { return g(); }\n'
O='namespace llvm { int h() { return 3; } }\nint uh() { return llvm::h(); }\n'
one='int g() { using namespace llvm; return f(); }\n'
P={
'one':{'m.cpp':H+one+M},
'one_other':{'m.cpp':H+one+M,'o.cpp':O},
'one_same':{'m.cpp':H+'namespace llvm { inline int h() { return 3; } }\n'+one+'int uh() { return llvm::h(); }\n'+M},
'hdr':{'c.h':'#pragma once\n'+H+one.replace('int g','inline int g'),'m.cpp':'#include "c.h"\nnamespace llvm { int h() { return 3; } }\nint uh() { return llvm::h(); }\n'+M,'n.cpp':'#include "c.h"\nnamespace llvm { int k() { return 3; } }\nint uk() { return llvm::k(); }\n','o.cpp':O.replace('h()','z()')},
}
P={k:('',{**v,'../dep/dep.h':'namespace mason { struct Dep { int v; }; inline int d() { return 0; } }\n'}) for k,v in P.items()}
