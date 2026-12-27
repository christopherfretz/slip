from progs import m,H,SPEC
P={}
O='int other() { return 0; }\n'
def T(n,pre,mid,post='',pol='stay llvm::M\n',extra={}):
    P[n]=(pol,{'s.h':H(SPEC),'m.cpp':m('s.h','llvm::S<const int>().v - 2'),
     'f.h':'#pragma once\n'+pre+'namespace llvm {\n'+mid+'}\n'+post,'other.cpp':'#include "f.h"\n'+O,**extra})
F='template <class T> struct S;\nstruct M { int n = 1; };\nstruct R { int n = 0; };\n'
T('arm_none','',F)
T('arm_ns_before','#ifdef X1\nnamespace llvm {\n#endif\n#ifdef X1\n}\n#endif\n',F)
T('arm_ns_inside','',F+'#ifdef X1\nnamespace llvm { }\n#endif\n')
T('arm_brace_inside','',F+'#ifdef X1\nstruct Z {\n#else\nstruct Y {\n#endif\n int z; };\n')
T('arm_ns_split','','template <class T> struct S;\n#ifdef X1\n} namespace llvm {\n#endif\nstruct M { int n = 1; };\nstruct R { int n = 0; };\n')
T('arm_entry','','template <class T> struct S;\n#ifdef X1\nint q;\n#else\nstruct M { int n = 1; };\n#endif\nstruct R { int n = 0; };\n')
T('arm_extern','#ifdef __cplusplus\nextern "C" {\n#endif\nint c0();\n#ifdef __cplusplus\n}\n#endif\n',F)
