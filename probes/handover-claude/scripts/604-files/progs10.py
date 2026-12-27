P={}
M='int main() { return llvm::spare().n; }\n'
def T(n,fr,extra=''):
    P[n]=('stay llvm::F\n',{'f.h':'#pragma once\nnamespace llvm {\nclass F {\n  '+fr+'\n  int v = 0;\n};\n}\n'+extra,'fwd.h':'#pragma once\nnamespace llvm {\nclass F;\nstruct spare { int n = 0; };\nstruct more { int n = 0; };\n}\n','m.cpp':'#include "fwd.h"\n#include "f.h"\n'+M,'b.cpp':'#include "fwd.h"\nint b() { return llvm::more().n; }\n'})
T('fo_class','friend class G;')
T('fo_tmpl','template <class T> friend class G;')
T('fo_none','int w = 0;')
T('fo_defd','friend class G;','namespace llvm { class G {}; }\n')
T('fo_struct_key','friend struct GK;')
