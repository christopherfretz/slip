"""How far a declarator named by a macro argument at file scope reaches with ladders."""
P={}
B='#define B(N) namespace legacy { } '
K='#pragma once\nnamespace legacy { inline int k() { return 4; } struct T { int v = 0; }; }\n'
F=B+'int N::f() { return 3; }\n'
M='int main() { return legacy::f() + legacy::k() - 7; }\n'
# f's declaration shares an opening with z in the second unit, or has its own
P['decl-shared']={'k.h':K,'a.cpp':F+'namespace legacy { int f(); }\nB(legacy)\n','m.cpp':'#include "k.h"\nnamespace legacy { int f(); int z() { return 0; } }\n'+M}
P['decl-own']={'k.h':K,'a.cpp':F+'namespace legacy { int f(); }\nB(legacy)\n','m.cpp':'#include "k.h"\nnamespace legacy { int f(); }\nnamespace legacy { int z() { return 0; } }\n'+M}
H='#pragma once\nnamespace legacy { int f(); struct Q { int q; }; }\n'
HO='#pragma once\nnamespace legacy { int f(); }\nnamespace legacy { struct Q { int q; }; }\n'
rest='namespace legacy { int w() { return 0; } }\n'
for n,h in (('hdr-shared',H),('hdr-own',HO)):
    P[n]={'h.h':h,'k.h':K,'a.cpp':'#include "h.h"\n'+F+'B(legacy)\n'+rest,'m.cpp':'#include "h.h"\n#include "k.h"\nnamespace legacy { int z() { return 0; } }\n'+M}
# k.h is read by the file with the macro too
P['both-read-k']={'h.h':H,'k.h':K,'a.cpp':'#include "h.h"\n#include "k.h"\n'+F+'B(legacy)\n'+rest,'m.cpp':'#include "h.h"\n#include "k.h"\nnamespace legacy { int z() { return 0; } }\n'+M}
P['both-use-k']={'h.h':H,'k.h':K,'a.cpp':'#include "h.h"\n#include "k.h"\n'+F+'B(legacy)\nnamespace legacy { int w() { return k() - 4; } }\n','m.cpp':'#include "h.h"\n#include "k.h"\nnamespace legacy { int z() { return 0; } }\n'+M}
# the macro, and then its invocation too, in a header that two units read
P['macro-in-header']={'h.h':H+F,'k.h':K,'a.cpp':'#include "h.h"\nB(legacy)\n'+rest,'m.cpp':'#include "h.h"\n#include "k.h"\nnamespace legacy { int z() { return 0; } }\n'+M}
P['call-in-header']={'h.h':H+B+'inline int N::f() { return 3; }\nB(legacy)\n','k.h':K,'a.cpp':'#include "h.h"\n'+rest,'m.cpp':'#include "h.h"\n#include "k.h"\nnamespace legacy { int z() { return 0; } }\n'+M}
# the class or the namespace of the declarator, used and opened again by a second unit
C='#pragma once\nnamespace legacy { struct S { int v; int m(); }; struct Q { int q; }; }\n'
P['class']={'s.h':C,'k.h':K,'a.cpp':'#include "s.h"\n'+B+'int N::S::m() { return v; }\nB(legacy)\n'+rest,'m.cpp':'#include "s.h"\n#include "k.h"\nnamespace legacy { int z(S s) { return s.m(); } }\nint main() { return legacy::z(legacy::S{3}) + legacy::k() - 7; }\n'}
A='#pragma once\nnamespace legacy { namespace a { int g(); struct Q { int q; }; } }\n'
P['nested']={'s.h':A,'k.h':K,'a.cpp':'#include "s.h"\n'+B+'int N::a::g() { return 3; }\nB(legacy)\n'+rest,'m.cpp':'#include "s.h"\n#include "k.h"\nnamespace legacy { namespace a { int z() { return g(); } } }\nint main() { return legacy::a::z() + legacy::k() - 7; }\n'}
# an explicit instantiation
T='#pragma once\nnamespace legacy { template <class T> int t(T) { return 3; } struct Q { int q; }; }\n'
P['instantiation']={'s.h':T,'k.h':K,'a.cpp':'#include "s.h"\n'+B+'template int N::t<int>(int);\nB(legacy)\n'+rest,'m.cpp':'#include "s.h"\n#include "k.h"\nnamespace legacy { int z() { return t(1L); } }\nint main() { return legacy::z() + legacy::k() - 7; }\n'}
# a third unit: it shares k.h with the second one, or nothing with either
PH='#pragma once\nnamespace legacy { inline int p() { return 4; } }\n'
for n,inc in (('chain','#include "k.h"\n'),('apart','')):
    for q in('class','instantiation'):
        P[f'{q}-{n}']=dict(P[q],**{'p.h':PH,'n.cpp':inc+'#include "p.h"\nnamespace legacy { int y() { return p() - 4; } }\n'})
P['class-alone']={k:v.replace('namespace legacy { } ','') for k,v in P['class'].items()}
P['class-unused']=dict(P['class'],**{'m.cpp':'#include "s.h"\n#include "k.h"\nnamespace legacy { int z() { return 0; } }\nint main() { return legacy::k() + legacy::z() - 4; }\n'})
P['class-chain-use']=dict(P['class'],**{'p.h':PH,'n.cpp':'#include "k.h"\n#include "p.h"\nnamespace legacy { int y() { return p() + k() - 8; } }\n'})
# who is withdrawn: the second unit names what stays from outside the namespace, qualified inside it, or in a function template
c=P['class']; Mc='int main() { return legacy::z(legacy::S{3}) + legacy::k() - 7; }\n'
I='#include "s.h"\n#include "k.h"\n'
P['use-outside']=dict(c,**{'m.cpp':I+'namespace legacy { int z() { return 3; } }\nint main() { return legacy::S{3}.m() + legacy::k() + legacy::z() - 10; }\n'})
P['use-outside-fn']=dict(c,**{'m.cpp':I+'int o(legacy::S s) { return s.m(); }\nint main() { return o({3}) + legacy::k() - 7; }\n'})
P['use-body']=dict(c,**{'m.cpp':I+'namespace legacy { int z() { S s{3}; return s.m(); } }\nint main() { return legacy::z() + legacy::k() - 7; }\n'})
P['use-qualified']=dict(c,**{'m.cpp':I+'namespace legacy { int z() { legacy::S s{3}; return s.m(); } }\nint main() { return legacy::z() + legacy::k() - 7; }\n'})
P['use-fn']={k:v for k,v in P['hdr-shared'].items()}; P['use-fn']['m.cpp']='#include "h.h"\n#include "k.h"\nnamespace legacy { int z() { return f(); } }\nint main() { return legacy::z() + legacy::k() - 7; }\n'
