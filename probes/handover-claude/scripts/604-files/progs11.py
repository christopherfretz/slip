# collide taken apart. S = the header of progs4:collide.
from progs4 import P as P4
pol,f=P4['collide'][:2]; f=dict(f); base=f['other.cpp']
def v(o,p=pol,**k): d=dict(f); d['other.cpp']=o; d.update(k); return (p,d)
P={
 # Q in an opening of its own; the unhonoured stay is still there. Does the engine lose it WITHOUT part 1?
 'own_open': v('#define PAIR(A, B) struct A; struct B;\n#include "s.h"\nnamespace llvm {\nPAIR(M, N)\n}\nnamespace llvm {\nstruct Q { int n = 0; };\n}\nint other() { return 0; }\n'),
 # the same, no macro at all and no stay
 'no_macro': v('#include "s.h"\nnamespace llvm {\nstruct Q { int n = 0; };\n}\nint other() { return 0; }\n',''),
 # stay written plainly in Q's opening: the plan can honour it, so no refusal hides Q
 'plain_stay': v('#include "s.h"\nnamespace llvm {\nstruct M;\nstruct Q { int n = 0; };\n}\nint other() { return 0; }\n'),
 # user names Q as a stayer: then part 1 must keep all others
 'q_stay': v(base,pol+'stay llvm::Q\n'),
 # Q gone: only the stay is left
 'no_q': v(base.replace('struct Q { int n = 0; };\n','')),
}
