import progs
from progs import *
A=progs.C['a1 form a, k in a header'][0]; Z=A['own/n.cpp']
MF='int o();\nint f();\nint main() { return f() + o(); }\n'
C.clear()
def body(inc,m,n): return {'dep/d.h':D,'own/s.h':S,'own/u.inc':inc,'own/m.cpp':m,'own/n.cpp':n}
FB2='#include "s.h"\nnamespace app2 { namespace legacy { inline int k() { return 4; } }\nint f() {\n#include "u.inc"\nreturn k(); } }\nint o() { return app2::f(); }\n'
FB1='#include "s.h"\nnamespace app { int f() {\n#include "u.inc"\nreturn k(); } }\nint o();\nint main() { return app::f() + o(); }\n'
MANY=I+'namespace legacy { inline int k() { return 3; }\n'+''.join(f'inline int a{i}() {{ return {i}; }}\n' for i in range(12))+'}\n'
def w(x,**k): x=dict(x); x.update({a.replace('__','/').replace('_c','.c').replace('_h','.h'):b for a,b in k.items()}); return x
B=b(U)
TW='#include "s.h"\nnamespace app {\n#include "u.inc"\ninline int f() { return k(); } }\nnamespace app2 { namespace legacy { inline int k() { return 4; } }\n#include "u.inc"\ninline int f() { return k(); } }\nint main() { return app::f() + app2::f(); }\n'
OV={'dep/d.h':I+'namespace legacy { inline int k(char) { return 4; } }\n','own/s.h':I+'#include "d.h"\nnamespace legacy { inline int k(int) { return 3; } }\n','own/u.h':'using legacy::k;\n','own/m.cpp':'#include "s.h"\n#include "u.h"\nint o();\nint main() { return k(1) + o(); }\n','own/n.cpp':"#include \"d.h\"\n#include \"u.h\"\nint o() { return k('a'); }\n"}
C.update({
't1 form a, three readers, one differs':(w(A,own__m2_cpp='#include "s.h"\n#include "u.h"\nint two() { return k(); }\n'),7),
't2 form a, three readers, two differ':(w(A,own__n2_cpp='#include "d.h"\n#include "u.h"\nint two() { return d(); }\n'),7),
't3 form b, three readers, one differs':(w(B,own__m2_cpp='#include "s.h"\nnamespace app3 {\n#include "u.inc"\ninline int f() { return k(); } }\nint two() { return app3::f(); }\n'),7),
'f1 body, form a':(body(U,FB1,'#include "d.h"\nint o() {\n#include "u.inc"\nreturn d(); }\n'),7),
'f2 body, form b':(w(B,**{'own__m_cpp':FB1,'own__n_cpp':FB2}),7),
'd1 in a namespace, form a':(w(A,own__u_h='namespace app { using namespace legacy; }\n',own__m_cpp='#include "s.h"\n#include "u.h"\nint o();\nnamespace app { int f() { return k(); } }\nint main() { return app::f() + o(); }\n',own__n_cpp='#include "d.h"\n#include "u.h"\nnamespace app { int g() { return d(); } }\nint o() { return app::g(); }\n'),7),
'd2 in an inline namespace, form a':(w(A,own__u_h='inline namespace v1 { using namespace legacy; }\n'),7),
'x1 directive and using-declaration, form b':(b(U+'using legacy::k;\n'),7),
'x2 directive and using-declaration, form a':(w(A,dep__d_h=DK,own__s_h=S.replace('k()','k(int = 0)'),own__u_h=U+'using legacy::k;\n',own__n_cpp='#include "d.h"\n#include "u.h"\nint o() { return k(); }\n'),7),
'p1 one reader, twice':({'own/s.h':S,'own/u.inc':U,'own/m.cpp':TW},7),
'p2 one reader twice, one skips':({'own/s.h':S,'own/u.inc':'#ifndef NO_U\n'+U+'#endif\n','own/m.cpp':TW,'own/n.cpp':'#define NO_U\n#include "s.h"\n#include "u.inc"\nint n() { return legacy::k(); }\n'},7),
'p3 form a, a third skips':(w(A,own__u_h='#ifndef NO_U\n'+U+'#endif\n',own__a_cpp='#define NO_U\n#include "s.h"\n#include "u.h"\nint third() { return legacy::k(); }\n'),7),
'g1 form b, static k':(w(B,own__s_h=S.replace('inline','static inline')),7),
'm1 form b, 13 members':(w(B,own__s_h=MANY),7),
'm2 form b, 13 members, directive unused':(w(B,own__s_h=MANY,own__m_cpp=M2.replace('return k()','return 3')),7),
'm3 form b, directive unused':(w(B,own__m_cpp=M2.replace('return k()','return 3')),7),
'o1 overload of the dependency':(OV,7),
'o2 overload, wrong twin':(w(OV,own__m_cpp="#include \"s.h\"\n#include \"u.h\"\nint o();\nint main() { return k('x') + o(); }\n"),8),
'o3 overload, wrong twin, directive':(w(OV,own__u_h=U,own__m_cpp="#include \"s.h\"\n#include \"u.h\"\nint o();\nint main() { return k('x') + o(); }\n"),8),
'w1 form a, an outer d is there':(w(A,dep__d_h=I+'namespace legacy { inline int d(int) { return 4; } }\n',own__n_cpp='#include "d.h"\ninline int d(long) { return 9; }\n#include "u.h"\nint o() { return d(1); }\n'),7),
'w2 form a, acme has a d':(w(A,dep__d_h=D+'namespace acme { inline int d() { return 9; } }\n'),7),
'w3 form b, acme has a k':(w(B,own__n_cpp='namespace acme { inline int k() { return 9; } }\n'.replace('k()','k(int = 0)')+N2),7),
})
SZ=I+'#define SIZE() int(sizeof(legacy::B))\n'
OB='namespace legacy { struct B { char c[4]; }; }\n'
SS=I+'namespace legacy { inline int k() { return 3; } }\n'
FN='namespace app2 { int f() {\n#include "u.inc"\nreturn k(); } }\nint o() { return app2::f() + SIZE() - 3; }\n'
FB2X='#include "s.h"\nnamespace legacy { inline int j() { return 0; } }\n'
C.update({
'e1 a row on another line of the header':({'dep/d.h':SZ,'own/s.h':SS,'own/u.h':U+'static inline int h() { return SIZE(); }\n','own/m.cpp':'#include "d.h"\n#include "s.h"\n'+OB+'#include "u.h"\nint o();\nint main() { return k() + o(); }\n','own/n.cpp':'#include "d.h"\n#include "s.h"\n'+OB+'#include "u.h"\nint o() { return h(); }\n'},7),
'e2 a reader rejected for another reason':({'dep/d.h':SZ,'own/s.h':SS,'own/u.inc':U,'own/m.cpp':FB1,'own/n.cpp':'#include "d.h"\n#include "s.h"\n'+OB+FN},7),
'e4 a reader rejected for another reason, later':({'dep/d.h':SZ,'own/s.h':SS,'own/u.inc':U,'own/m.cpp':FB1,'own/n.cpp':'#include "d.h"\n#include "s.h"\nnamespace app2 { int f() {\n#include "u.inc"\nreturn k(); } }\n'+OB+'int o() { return app2::f() + SIZE() - 3; }\n'},7),
'e3 two edited directives':({'own/s.h':I+'namespace legacy { inline int k() { return 3; } }\n','own/t.h':I+'namespace legacy { namespace sub { inline int j() { return 0; } } }\n','own/u.inc':U,'own/v.inc':'using namespace legacy::sub;\n','own/m.cpp':FB1.replace('#include "s.h"\n','#include "s.h"\n#include "t.h"\n').replace('return k(); } }','return k(); }\nint g() {\n#include "v.inc"\nreturn j(); } }').replace('app::f() +','app::f() + app::g() +'),
 'own/n.cpp':'#include "s.h"\n#include "t.h"\nnamespace app2 { namespace legacy { inline int k() { return 4; } }\nint f() {\n#include "u.inc"\nreturn k(); } }\nint g() {\n#include "v.inc"\nreturn j(); }\nint o() { return app2::f() + g(); }\n'},7),
'e5 file scope, a reader rejected for another reason':({'dep/d.h':SZ,'own/s.h':SS,'own/u.h':U,'own/m.cpp':'#include "s.h"\n#include "u.h"\n'+MAIN,'own/n.cpp':'#include "d.h"\n#include "s.h"\n'+OB+'#include "u.h"\nint o() { return k() + SIZE() - 3; }\n'},7),
})
