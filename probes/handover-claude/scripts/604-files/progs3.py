from progs import PICK,m,H,SPEC,PAIR,O
P={}
def T(name,pol,other,extra={},main='llvm::S<const int>().v - 2',oth='int other() { return 0; }\n'):
    P[name]=(pol,{'s.h':H(SPEC),'m.cpp':m('s.h',main),'other.cpp':other+oth,**extra})
# planner: wrap refused (one declaration), wrap refused (namespace is a macro name)
T('p_shared','stay llvm::x\n','namespace llvm {\ntemplate <class T> struct S;\nint x, y;\n}\n')
T('p_nsmacro','stay llvm::M\n','#define namespace namespace\nnamespace llvm {\ntemplate <class T> struct S;\nstruct M { int n = 1; };\n}\n')
# fold: macro_body, the name comes from a macro; no stay at all
T('f_macroname','','#define NS llvm\nnamespace NS {\ntemplate <class T> struct S;\nstruct N { int n = 0; };\n}\n')
T('f_macropaste','','#define CAT(a, b) a##b\nnamespace CAT(ll, vm) {\ntemplate <class T> struct S;\nstruct N { int n = 0; };\n}\n')
T('f_macropaste_stay','stay llvm::M\n','#define CAT(a, b) a##b\nnamespace CAT(ll, vm) {\ntemplate <class T> struct S;\nstruct N { int n = 0; };\nstruct M { int n = 0; };\n}\n')
# planner: include_split, the braces are in different files
T('p_split','','#include "open.inc"\ntemplate <class T> struct S;\nstruct N { int n = 0; };\n#include "close.inc"\n',{'open.inc':'namespace llvm {\n','close.inc':'}\n'})
# fold: one text nested in two ways
T('f_twoways','','namespace llvm {\n#include "body.inc"\n}\nnamespace zz {\n#include "body.inc"\n}\n',{'body.inc':'template <class T> struct S;\nstruct N { int n = 0; };\n'})
# inline_mismatch: the destination is an inline namespace in one unit
T('p_inline','','namespace top { }\ninline namespace mason { }\nnamespace llvm {\ntemplate <class T> struct S;\nstruct N { int n = 0; };\n}\n')
# unnamed/unkeyed
T('f_unkeyed','','namespace llvm {\ntemplate <class T> struct S;\nstatic union { int a; int b; };\nstruct N { int n = 0; };\n}\n')
# tag_declares: f stays and its S is declared again beside it
T('u_tag','stay llvm::f\n','#define namespace namespace\nnamespace llvm {\ntemplate <class T> struct S;\nstruct R { int n = 0; };\n}\nnamespace llvm { struct R; int f() { return sizeof(R) - 4; } }\n')
T('u_tag2','stay llvm::f\n','namespace llvm { struct R; struct R *f() { return nullptr; } template <class T> struct S; }\n')
P['u_elab']=('stay llvm::f\n',{'s.h':H('struct S; struct S *f();\nstruct S { int v = 2; };'),'m.cpp':m('s.h','llvm::S().v - 2'),'other.cpp':'#include "s.h"\nnamespace llvm { struct S *f() { return nullptr; } }\nint other() { return llvm::f() ? 1 : 0; }\n'})
# a stay whose hold splits a template from its other declaration in another header, the template used unqualified by a mover
IMPL='template <class T> struct Impl { int v = 1; };\ntemplate <class T> struct Vec : Impl<T> { Impl<T> &self() { return *this; } };'
for n,d,pol in [('macro','#define DECL(A) template <class T> struct A; struct M;\nnamespace llvm {\nDECL(Impl)\n}\n','stay llvm::M\n'),
                ('plain','namespace llvm {\ntemplate <class T> struct Impl;\nstruct M;\n}\n','stay llvm::M\n'),
                ('shared','namespace llvm {\ntemplate <class T> struct Impl;\nextern int x, y;\n}\n','stay llvm::x\n')]:
    P['impl_'+n]=(pol,{'fwd.h':'#pragma once\n'+d,'vec.h':'#pragma once\n#include "fwd.h"\n'+H(IMPL).split('\n',1)[1],
      'm.cpp':m('vec.h','llvm::Vec<int>().self().v - 1'),'other.cpp':'#include "vec.h"\nint other() { return llvm::Vec<char>().v - 1; }\n'})
    P['implsep_'+n]=(pol,{'vec.h':H(IMPL),'m.cpp':m('vec.h','llvm::Vec<int>().self().v - 1'),'other.cpp':d+'int other() { return 0; }\n'})
