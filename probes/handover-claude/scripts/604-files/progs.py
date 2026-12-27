# name -> (policy, {file: text})
PICK='''namespace llvm {
template <class T> int pick(T) { return 0; }
int pick(int) { return 0; }
}
template <class T> int call(T t) { return llvm::pick(t); }
'''
def m(inc, expr): return f'#include "{inc}"\n{PICK}int other();\nint main() {{ return call(1) + ({expr}) + other(); }}\n'
def H(body): return '#pragma once\nnamespace llvm {\n'+body+'\n}\n'
PAIR='#define PAIR(A, B) struct A { int n = 1; }; struct B { int n = 1; };\n'
SPEC='template <class T> struct S { int v = 1; };\ntemplate <class T> struct S<const T> { int v = 2; };'
O='int other() { return llvm::M().n - llvm::N().n; }\n'
P={}
P['ab2']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':PAIR+'namespace llvm {\ntemplate <class T> struct S;\nPAIR(M, N)\n}\n'+O})
P['plain']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':'namespace llvm {\ntemplate <class T> struct S;\nstruct M { int n = 1; };\nstruct N { int n = 1; };\n}\n'+O})
P['var']=('stay llvm::M\n',{'s.h':H('template <class T> inline int V = 1;\ntemplate <class T> inline int V<const T> = 2;'),'m.cpp':m('s.h','llvm::V<const int> - 2'),
 'other.cpp':PAIR+'namespace llvm {\ntemplate <class T> extern int V;\nPAIR(M, N)\n}\n'+O})
P['expl']=('stay llvm::M\n',{'s.h':H('template <class T> struct S { int v = 1; };\ntemplate <> struct S<int> { int v = 2; };'),'m.cpp':m('s.h','llvm::S<int>().v - 2'),
 'other.cpp':PAIR+'namespace llvm {\ntemplate <class T> struct S;\nPAIR(M, N)\n}\n'+O})
P['member']=('stay llvm::M\n',{'s.h':H('struct S { int f(); };'),'m.cpp':m('s.h','llvm::S().f() - 2'),
 's.cpp':'#include "s.h"\nnamespace llvm { int S::f() { return 2; } }\n',
 'other.cpp':PAIR+'namespace llvm {\nstruct S;\nPAIR(M, N)\n}\n'+O})
P['enum']=('stay llvm::M\n',{'s.h':H('enum class E : int { A = 2 };'),'m.cpp':m('s.h','int(llvm::E::A) - 2'),
 'other.cpp':PAIR+'namespace llvm {\nenum class E : int;\nPAIR(M, N)\n}\n'+O})
P['func']=('stay llvm::M\n',{'s.h':H('int f();'),'m.cpp':m('s.h','llvm::f() - 2'),
 's.cpp':'#include "s.h"\nnamespace llvm { int f() { return 2; } }\n',
 'other.cpp':PAIR+'namespace llvm {\nint f();\nPAIR(M, N)\n}\nint other() { return llvm::M().n - llvm::N().n + llvm::f() - 2; }\n'})
P['two']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':PAIR+'namespace llvm {\ntemplate <class T> struct S;\nPAIR(M, N)\n}\n'+O,
 'third.cpp':'#define DECL(A, B) struct A; struct B;\nnamespace llvm {\nDECL(N, Q)\nstruct Free { int k; };\n}\nint third() { return llvm::Free{0}.k; }\n',
 'q.cpp':'namespace llvm { struct Q { int q = 0; }; struct Q2 { int q = 0; }; }\nint q() { return llvm::Q().q + llvm::Q2().q; }\n'})
P['three']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':PAIR+'namespace llvm {\ntemplate <class T> struct S;\nPAIR(M, N)\n}\n'+O,
 'third.cpp':'#define DECL(A, B) struct A; struct B;\nnamespace llvm {\nDECL(N, Q)\nstruct Free { int k; };\n}\nint third() { return llvm::Free{0}.k; }\n',
 'fourth.cpp':'#define DECL(A, B) struct A; struct B;\nnamespace llvm {\nDECL(Q, R)\nstruct Free4 { int k; };\n}\nint fourth() { return llvm::Free4{0}.k; }\n',
 'q.cpp':'namespace llvm { struct Q { int q = 0; }; struct R { int q = 0; }; }\nint q() { return llvm::Q().q + llvm::R().q; }\n'})
P['cycle']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':'#define DECL(A, B) struct A; struct B;\nnamespace llvm {\ntemplate <class T> struct S;\nstruct M { int n = 1; };\nstruct N { int n = 1; };\nstruct Q { int n = 1; };\nstruct Free { int n = 0; };\n}\nnamespace llvm {\nDECL(M, N)\n}\nnamespace llvm {\nDECL(N, Q)\n}\nnamespace llvm {\nDECL(Q, M)\ntemplate <class T> struct S;\n}\n'+O})
# the planner's own refusal: the wrap cannot be written because `namespace` is a macro name
P['nsmacro']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':'#define namespace namespace\nnamespace llvm {\ntemplate <class T> struct S;\nstruct M { int n = 1; };\nstruct N { int n = 1; };\n}\n'+O})
# one declaration names both
P['shared']=('stay llvm::x\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':'namespace llvm {\ntemplate <class T> struct S;\nint x, y;\n}\nint other() { return llvm::x + llvm::y; }\n'})
# held mover N is only declared; does ladder today keep fewer
P['chainloss']=('stay llvm::M\n',{'a.cpp':'#define DECL(A, B) struct A; struct B;\nnamespace llvm {\nDECL(M, N)\n}\nint main() { return 0; }\n',
 'b.cpp':'#define DEF(A, B) struct A { int n = 1; }; struct B { int n = 1; };\nnamespace llvm {\nDEF(N, R)\nstruct Free { int n = 1; };\n}\nint b() { return llvm::N().n + llvm::R().n + llvm::Free().n; }\n'})
# include envelope
P['incl']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'body.inc':'struct M { int n = 1; };\nstruct N { int n = 1; };\n',
 'other.cpp':'namespace llvm {\ntemplate <class T> struct S;\n#include "body.inc"\n}\n'+O})
# conditional envelope
P['cond']=('stay llvm::M\n',{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
 'other.cpp':'namespace llvm {\ntemplate <class T> struct S;\n#if 1\nstruct M { int n = 1; };\n#endif\nstruct N { int n = 1; };\n}\n'+O})
# opening delivered by macro
