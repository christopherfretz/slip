I='#pragma once\n'
D=I+'namespace legacy { inline int d() { return 4; } }\n'
DK=I+'namespace legacy { inline int k() { return 4; } }\n'
S=I+'namespace legacy { inline int k() { return 3; } }\n'
U='using namespace legacy;\n'
MAIN='int o();\nint main() { return k() + o(); }\n'
OWN='namespace legacy { int n_own() { return 0; } }\n'
N2='#include "s.h"\nnamespace app2 { namespace legacy { inline int k() { return 4; } }\n#include "u.inc"\ninline int f() { return k(); } }\nint o() { return app2::f(); }\n'
M2='#include "s.h"\nnamespace app {\n#include "u.inc"\ninline int f() { return k(); } }\nint o();\nint main() { return app::f() + o(); }\n'
def b(inc,use='k()',n=N2): return {'own/s.h':S,'own/u.inc':inc,'own/m.cpp':M2.replace('return k()','return '+use),'own/n.cpp':n.replace('return k()','return '+use)}
C={
'a0 form a':({'dep/d.h':D,'own/u.h':U,'own/m.cpp':S[13:]+'#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return d(); }\n'},7),
'a1 form a, k in a header':({'dep/d.h':D,'own/s.h':S,'own/u.h':U,'own/m.cpp':'#include "s.h"\n#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return d(); }\n'},7),
'a2 form a, n has a mover':({'dep/d.h':D,'own/u.h':U,'own/m.cpp':S[13:]+'#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "u.h"\n'+OWN+'int o() { return d(); }\n'},7),
'a3 form a, n has a mover before':({'dep/d.h':D,'own/u.h':U,'own/m.cpp':S[13:]+'#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n'+OWN+'#include "u.h"\nint o() { return d(); }\n'},7),
'b0 form b':(b(U),7),
'b2 form b, n has a mover':(b(U,n=OWN+N2),7),
'b3 form b, n has a mover after':(b(U,n=N2+OWN),7),
'r1 read-only header, form a':({'dep/d.h':D,'dep/u.h':U,'own/m.cpp':S[13:]+'#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return d(); }\n'},7),
'r2 read-only header, form a, k in a header':({'dep/d.h':D,'own/s.h':S,'dep/u.h':U,'own/m.cpp':'#include "s.h"\n#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return d(); }\n'},7),
'r3 read-only header, form b':({('dep/u.inc' if k=='own/u.inc' else k):v for k,v in b(U).items()},7),
'n1 alias, form a':({'dep/d.h':D,'own/u.h':'namespace N = legacy;\n','own/m.cpp':S[13:]+'#include "u.h"\nint o();\nint main() { return N::k() + o(); }\n','own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return N::d(); }\n'},7),
'n2 alias, form a, k in a header':({'dep/d.h':D,'own/s.h':S,'own/u.h':'namespace N = legacy;\n','own/m.cpp':'#include "s.h"\n#include "u.h"\nint o();\nint main() { return N::k() + o(); }\n','own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return N::d(); }\n'},7),
'n3 alias, form b':(b('namespace N = legacy;\n','N::k()'),7),
'u1 using-declaration, form a':({'dep/d.h':DK,'own/u.h':'using legacy::k;\n','own/m.cpp':S[13:].replace('k()','k(int = 0)')+'#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return k(); }\n'},7),
'u2 using-declaration, form a, k in a header':({'dep/d.h':DK,'own/s.h':S.replace('k()','k(int = 0)'),'own/u.h':'using legacy::k;\n','own/m.cpp':'#include "s.h"\n#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return k(); }\n'},7),
'u3 using-declaration, form b':(b('using legacy::k;\n'),7),
}
