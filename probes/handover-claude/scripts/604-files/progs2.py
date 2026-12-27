P={}
DECL='#define DECL(A, B) struct A; struct B;\n'; DEF='#define DEF(A, B) struct A { int n = 1; }; struct B { int n = 1; };\n'
# smallest loss: R moves with ladders today, stays in ordinary mode
P['loss']=('stay llvm::M\n',{'a.cpp':DECL+'namespace llvm { DECL(M, N) }\nint main() { return 0; }\n',
 'b.cpp':DEF+'namespace llvm { DEF(N, R) }\nint b() { return llvm::R().n; }\n'})
# same, one unit sees both openings
P['loss1tu']=('stay llvm::M\n',{'a.cpp':DECL+DEF+'namespace llvm { DECL(M, N) }\nnamespace llvm { DEF(N, R) }\nint main() { return llvm::R().n - 1; }\n'})
# N's declaration is used in a.cpp: pointer passed across units
P['losslink']=('stay llvm::M\n',{'a.cpp':DECL+'namespace llvm { DECL(M, N) }\nint take(llvm::N *);\nint main() { return take(nullptr); }\n',
 'b.cpp':DEF+'namespace llvm { DEF(N, R) }\nint take(llvm::N *) { return 0; }\nint b() { return llvm::R().n; }\n'})
# a function split; smallest program that does not link
P['link']=('stay llvm::M\n',{'a.cpp':'#define DECL(A, B) int A(); int B();\nnamespace llvm { DECL(M, N) }\nint main() { return llvm::N(); }\n',
 'b.cpp':'namespace llvm { int N() { return 0; } }\n'})
# the same split with the planner's own refusal, no macro span
P['linkxy']=('stay llvm::x\n',{'a.cpp':'namespace llvm { extern int x, y; }\nint main() { return llvm::y; }\n',
 'b.cpp':'namespace llvm { int y; }\n'})
# uncovered stayer? nested namespace in the span of the macro
P['nestspan']=('stay llvm::M\n',{'a.cpp':'#define BOTH struct M; namespace in { struct N; }\nnamespace llvm { BOTH struct Free; }\nint main() { return 0; }\n',
 'b.cpp':'namespace llvm { namespace in { struct N { int n; }; } struct R { int n; }; }\nint b() { return llvm::in::N{0}.n + llvm::R{0}.n; }\n'})
P['template1']=('stay llvm::x\n',{'s.h':'namespace llvm {\ntemplate <class T> struct S { int v = 1; };\ntemplate <class T> struct S<const T> { int v = 2; };\n}\n',
 'm.cpp':'#include "s.h"\nint main() { return llvm::S<const int>().v - 2; }\n','other.cpp':'namespace llvm {\ntemplate <class T> struct S;\nint x, y;\n}\n'})
