# Only the enumerators' file can fail: `spell` moves alone, from a header and a source of its own.
SH='#pragma once\n#include "kinds.h"\nnamespace legacy {\nint spell(Kind k);\n}\n'
HE='#pragma once\n#include "dep.h"\nnamespace legacy {\nenum Kind : unsigned short {\n#define TOK(X) X,\n#include "kinds.def"\n  NUM\n};\n}\n'
SC='#include "spell.h"\nnamespace legacy {\nint spell(Kind k) {\n  switch (k) {\n#define PUNCTUATOR(X, Y) case X: return Y[0];\n#include "kinds.def"\n  default: return 0;\n  }\n}\n}\n'
MC='#include "spell.h"\nint main() { return legacy::spell(legacy::l_square) - legacy::spell(legacy::unknown); }\n'
FWD='#pragma once\nnamespace legacy { int unrelated(); enum Kind : unsigned short; }\n'
K={'split': {'dep/dep.h':FWD,'own/kinds.h':HE,'own/spell.h':SH,'own/a.cpp':SC,'own/m.cpp':MC,'own/kinds.def':DEF},
'splitfree': {'dep/dep.h':DEP,'own/kinds.h':HE,'own/spell.h':SH,'own/a.cpp':SC,'own/m.cpp':MC,'own/kinds.def':DEF}}
# the enum in an inner namespace, as in the evidence; the function in the outer one
I=lambda t:t.replace('namespace legacy {\nenum Kind','namespace legacy { namespace tok {\nenum Kind').replace('  NUM\n};\n}','  NUM\n};\n} }')
CI=SC.replace('spell(Kind','spell(tok::Kind').replace('namespace legacy {\nint','namespace legacy {\nusing namespace tok;\nint')
CQ=SC.replace('spell(Kind','spell(tok::Kind').replace('case X:','case tok::X:')
CN=SC.replace('spell(Kind','spell(tok::Kind').replace('namespace legacy {\nint','namespace legacy { namespace tok {\nint').replace('  }\n}\n}','  }\n}\n} }')
FI='#pragma once\nnamespace legacy { int unrelated(); namespace tok { enum Kind : unsigned short; } }\n'
SHT=SH.replace('(Kind','(tok::Kind'); MT=MC.replace('legacy::l_','legacy::tok::l_').replace('legacy::u','legacy::tok::u')
b=lambda c,sh=SHT,m=MT:{'dep/dep.h':FI,'own/kinds.h':I(HE),'own/spell.h':sh,'own/a.cpp':c,'own/m.cpp':m,'own/kinds.def':DEF}
K['inner-udir']=b(CI); K['inner-qual']=b(CQ)
K['inner-same']=b(CN,SH.replace('namespace legacy {\nint','namespace legacy { namespace tok {\nint').replace(';\n}',';\n} }'),MT.replace('legacy::spell','legacy::tok::spell'))
# as in LLVM: function and enum in one inner namespace, the other kinds, the names stringized, and a file that moves whatever happens
LD=DEF.replace('TOK(unknown)','TOK(unknown)\nTOK(eof)')
LC='#include "spell.h"\nnamespace legacy { namespace tok {\nstatic const char *const names[] = {\n#define TOK(X) #X,\n#include "kinds.def"\n nullptr };\nint spell(Kind k) {\n  switch (k) {\n#define PUNCTUATOR(X, Y) case X: return Y[0];\n#include "kinds.def"\n  default: return names[k][0];\n  }\n}\n} }\n'
LM='#include "spell.h"\n#include "other.h"\nint main() { return legacy::tok::spell(legacy::tok::l_square) - legacy::tok::spell(legacy::tok::unknown) + legacy::other(3) + 60; }\n'
K['llvm']={**K['inner-same'],'own/kinds.def':LD,'own/a.cpp':LC,'own/m.cpp':LM,'own/other.h':'#pragma once\nnamespace legacy { inline int other(int x) { return x; } }\n'}
# the enum stays since its name is taken in the destination
COL='#pragma once\nnamespace legacy { int unrelated(); }\nnamespace acme { namespace tok { enum Kind { taken }; } }\n'
K['collide']={**K['llvm'],'dep/dep.h':COL}
# Wrong side: the text as written compiles in the destination and names something else (another value).
OT='constexpr int l_square = 7; constexpr int r_square = 8; constexpr int eof = 9; constexpr int unknown = 10;'
def other(k,ns): 
    d=dict(K[k]); d['dep/dep.h']=d['dep/dep.h']+ns%OT+'\n'; return d
G='%s'; A='namespace acme { %s }'; AT='namespace acme { namespace tok { %s } }'; AL='namespace acme { namespace legacy { namespace tok { %s } } }'
for k in ('split','inner-same','inner-udir','llvm'):
    K['wrong-global-'+k]=other(k,G); K['wrong-acme-'+k]=other(k,A)
K['wrong-tok-same']=other('inner-same',AT); K['wrong-tok-qual']=other('inner-qual',AT)
K['wrong-legacy-qual']={**other('inner-qual',AL),'own/a.cpp':CQ.replace('case tok::X','case legacy::tok::X')}
# Two users of the .def file: one can keep its names (a using-directive), the other cannot and stays. Its stay plans again.
SH2=SHT.replace('int spell(','int spell(tok::Kind k);\nnamespace tok { int look(Kind k); }\nint other(int x);\nint spare(').replace('int spare(tok::Kind k);\n','')
CL=CN.replace('int spell(tok::Kind','int look(Kind')
MT2='#include "spell.h"\nint main() { return legacy::spell(legacy::tok::l_square) - legacy::tok::look(legacy::tok::unknown); }\n'
for n,ns in (('two',''),('wrong-two-acme',A%OT),('wrong-two-global',G%OT)):
    K[n]={**b(CI,SH2,MT2),'own/b.cpp':CL}; K[n]['dep/dep.h']+=ns+'\n'
LK='#pragma once\n#include "kinds.h"\nnamespace legacy { namespace tok {\nint look(Kind k);\n} }\n'
for n,ns in (('two',''),('wrong-two-acme',A%OT),('wrong-two-global',G%OT)):
    K[n]={**b(CI,SHT,MT2.replace('#include "spell.h"','#include "spell.h"\n#include "look.h"')),'own/b.cpp':CL.replace('spell.h','look.h'),'own/look.h':LK}; K[n]['dep/dep.h']+=ns+'\n'
# The broken enum breaks a declaration, and that refutes a right edit of its call: a consequence, not a wrong text.
SP=SHT.replace(';\n}',';\ninline int pick(char (&)[tok::r_square + 4]) { return 0; }\n}')
K['cascade']={**K['two'],'own/spell.h':SP,'own/m.cpp':K['two']['own/m.cpp'].replace('return ','char a[6]; return legacy::pick(a) + ')}
K['cascade-alone']={**K['cascade'],'own/m.cpp':MC.replace('return ','return look_() + ').replace('#include','#include').replace('int main','int look_();\nint main').replace('legacy::l_','legacy::tok::l_').replace('legacy::u','legacy::tok::u'),'own/c.cpp':'#include "spell.h"\n#include "look.h"\nint look_() { char a[6]; return legacy::pick(a) + legacy::tok::look(legacy::tok::unknown); }\n'}
# A right edit refuted as a consequence of another site's first spelling, whose next spelling is right.
LH='#pragma once\n#include "dep.h"\nnamespace legacy { constexpr int raw = 5; }\nnamespace app { namespace acme { struct tag; } constexpr int five = legacy::raw; }\nnamespace legacy { inline int pick(char (&)[app::five]) { return 7; } }\n'
K['follow']={'dep/dep.h':DEP,'own/l.h':LH,'own/m.cpp':'#include "l.h"\nint main() { char a[5]; return ::legacy::pick(a); }\n'}
K['follow-type']={'dep/dep.h':DEP,'own/l.h':LH.replace('inline int pick(char (&)[app::five]) { return 7; }','struct S { char c[app::five]; }; template <int N> struct Box { static int v() { return N; } }; template <> struct Box<app::five> { static int w() { return 7; } };'),'own/m.cpp':'#include "l.h"\nint main() { return ::legacy::Box<5>::w(); }\n'}
LB='#pragma once\n#include "dep.h"\nnamespace legacy { struct Base { static int type() { return 7; } typedef int num; }; }\nnamespace app { namespace acme { struct tag; } struct B : legacy::Base {}; }\nnamespace legacy { inline namespace v { struct S : app::B {}; } }\n'
K['follow-base']={'dep/dep.h':DEP,'own/l.h':LB,'own/m.cpp':'#include "l.h"\nint main() { return ::legacy::S::type(); }\n'}
K['follow-udecl']={'dep/dep.h':DEP,'own/l.h':LB.replace('struct B : legacy::Base {};','using legacy::Base;').replace('app::B','app::Base'),'own/m.cpp':'#include "l.h"\nint main() { ::legacy::S::num x = 0; return ::legacy::S::type() + x; }\n'}
LU='#pragma once\n#include "dep.h"\nnamespace legacy { inline int one() { return 7; } }\nnamespace app { namespace acme { struct tag; } using legacy::one; }\nnamespace legacy { using app::one; namespace two { using app::one; } }\n'
K['follow-using']={'dep/dep.h':DEP,'own/l.h':LU,'own/m.cpp':'#include "l.h"\nint main() { return ::legacy::two::one(); }\n'}
LX=LB.replace('struct B : legacy::Base {};','using legacy::Base;').replace('namespace legacy { inline namespace v { struct S : app::B {}; } }','namespace legacy { namespace two { using app::Base; } }')
K['follow-lost']={'dep/dep.h':DEP,'own/l.h':LX,'own/m.cpp':'#include "l.h"\nint main() { return ::legacy::two::Base::type(); }\n'}
LY='#pragma once\n#include "dep.h"\nnamespace legacy { struct Base { static int type() { return 7; } }; template <class T> struct Id : T {}; }\nnamespace app { namespace acme { struct tag; } using Base = legacy::Id<legacy::Base>; }\nnamespace legacy { namespace two { using app::Base; } }\n'
K['follow-lost2']={'dep/dep.h':DEP,'own/l.h':LY,'own/m.cpp':'#include "l.h"\nint main() { return ::legacy::two::Base::type(); }\n'}
# The using-declaration of a read-only header fails as a consequence of app's first spelling; the right edit in m.cpp has no other.
AP='#pragma once\nnamespace legacy { struct Base { static int type() { return 7; } }; }\nnamespace app { namespace acme { struct tag; } using legacy::Base; }\n'
K['follow-lost3']={'own/app.h':AP,'dep/tok.h':'#pragma once\n#include "../own/app.h"\nnamespace legacy { namespace tok { using app::Base; } }\n','own/m.cpp':'#include "../dep/tok.h"\nnamespace legacy { int use() { return tok::Base::type(); } }\nint main() { return legacy::use(); }\n'}
def lx(m): return {'dep/dep.h':DEP,'own/l.h':LX,'own/m.cpp':'#include "l.h"\n'+m+'\n'}
K['fl-macro']=lx('#define ID(X) X\nint main() { return ID(::legacy::two::Base)::type(); }')
K['fl-macro2']=lx('#define TWICE(X) X::type() + 0 * X::type()\nint main() { return TWICE(::legacy::two::Base); }')
K['fl-body']=lx('#define CALL() ::legacy::two::Base::type()\nint main() { return CALL(); }')
K['fl-str']=lx('#define S(X) (sizeof(#X) > 1 ? X::type() : 0)\nint main() { return S(::legacy::two::Base); }')
K['fl-using']=lx('using ::legacy::two::Base;\nint main() { return Base::type(); }')
K['fl-tmpl']=lx('template <class T> int go() { return ::legacy::two::Base::type(); }\nint main() { return go<int>(); }')
K['fl-dir']={'dep/dep.h':DEP,'own/l.h':LX.replace('namespace two { using app::Base; }','namespace two { using app::Base; inline int z() { return 7; } }'),'own/m.cpp':'#include "l.h"\nnamespace q = legacy::two;\nint main() { return q::Base::type(); }\n'}

for n,ot in (('cq-value','constexpr int other(int x) { return x + tok::r_square - tok::l_square - 1; }'),('cq-type','inline int other(int x) { char (&(*p)(int))[tok::r_square + 4] = nullptr; return p ? 0 : x; }'),('cq-sig','inline int pick(char (&)[tok::r_square + 4]) { return 0; } inline int other(int x) { char a[tok::r_square + 4]; return x + pick(a); }')):
    K[n]={**K['llvm'],'own/other.h':'#pragma once\n#include "kinds.h"\nnamespace legacy { '+ot+' }\n'}

LQ='#pragma once\n#include "dep.h"\n#define ID(X) X\nnamespace legacy { struct Base { static int type() { return 7; } }; }\nnamespace app { namespace acme { struct tag; } using ID(legacy::Base); }\nnamespace legacy { namespace two { using app::Base; } inline int more() { return 0; } }\n'
K['cm-macro']={'dep/dep.h':DEP,'own/l.h':LQ,'own/m.cpp':'#include "l.h"\nint main() { return ID(::legacy::two::Base)::type() + ::legacy::more(); }\n'}
K['cm-plain']={'dep/dep.h':DEP,'own/l.h':LQ,'own/m.cpp':'#include "l.h"\nint main() { return ::legacy::two::Base::type() + ::legacy::more(); }\n'}
K['cm-decl']={'dep/dep.h':DEP,'own/l.h':LQ,'own/m.cpp':'#include "l.h"\ntypedef ID(::legacy::two::Base) T;\nint main() { return T::type() + ::legacy::more(); }\n'}

OX='#pragma once\n#include "kinds.h"\n#define ID(X) X\nnamespace app { using legacy::tok::r_square; }\nnamespace legacy { namespace two { using app::r_square; } inline int other(int x) { return x; } }\n'
for n,u in (('cn-macro','ID(::legacy::two::r_square)'),('cn-plain','::legacy::two::r_square')):
    K[n]={**K['llvm'],'own/other.h':OX,'own/m.cpp':LM.replace('+ 60','+ 57 + '+u)}
K['cn-tu']={**K['llvm'],'own/other.h':OX,'own/m.cpp':LM.replace('int main','int more();\nint main').replace('+ 60','+ more()'),'own/n.cpp':'#include "other.h"\nint more() { return 57 + ID(::legacy::two::r_square); }\n'}

OQ='#pragma once\n#include "kinds.h"\n#define ID(X) X\nnamespace app { template <int N> struct H; template <> struct H<2> { static int type() { return 0; } }; %s }\nnamespace legacy { namespace two { %s } inline int other(int x) { return x; } }\n'
for n,a,b in (('cp-alias','using Q = H<legacy::tok::r_square - 1>;','using app::Q;'),('cp-struct','struct W { using Q = H<legacy::tok::r_square - 1>; };','using Q = app::W::Q;'),('cp-fn','template <int N> int g(char (&)[N]); using legacy::tok::r_square;','using app::r_square; struct Q { static constexpr int type() { return 0; } };')):
    K[n]={**K['llvm'],'own/other.h':OQ%(a,b),'own/m.cpp':LM.replace('int main','int more();\nint main').replace('+ 60','+ more()'),'own/n.cpp':'#include "other.h"\nint more() { return 60 + ID(::legacy::two::Q)::type(); }\n'}

K['dir-stay']={'dep/dep.h':'#pragma once\nnamespace acme { struct Q { int n = 0; }; }\nnamespace legacy { extern int checks; }\n'.replace('namespace legacy { extern int checks; }\n',''),
 'own/h.h':'#pragma once\n#include "dep.h"\nnamespace legacy { struct Q { int n = 4; }; struct Bits { int v = 3; }; }\n',
 'own/t.h':'#pragma once\n#include "h.h"\nnamespace {\nusing namespace legacy;\ninline int each(Bits b, Q q) { return b.v + q.n; }\n}\n',
 'own/m.cpp':'#include "t.h"\nint main() { return each(legacy::Bits{}, legacy::Q{}); }\n'}

K['dir-stay2']={'dep/dep.h':'#pragma once\nnamespace acme { inline int q() { return 0; } }\n','dep/late.h':'#pragma once\nnamespace legacy { extern int checks; }\n',
 'own/h.h':'#pragma once\n#include "dep.h"\nnamespace legacy { inline int q() { return 4; } struct Bits { int v = 3; }; }\n',
 'own/t.h':'#pragma once\n#include "h.h"\nnamespace {\nusing namespace legacy;\ninline int each(Bits b) { return b.v; }\n}\n',
 'own/m.cpp':'#include "t.h"\n#include "late.h"\nint legacy::checks = 1;\nint main() { return each(legacy::Bits{}) + legacy::q() + legacy::checks; }\n'}
K['dir-stay3']={**K['dir-stay2'],'own/m.cpp':'#include "t.h"\n#include "late.h"\nusing namespace legacy;\nint legacy::checks = 1;\nint main() { return each(Bits{}) + q() + checks; }\n'}

K['dir-stay4']={'dep/dep.h':'#pragma once\nnamespace acme { namespace sub { inline int q() { return 0; } } }\n','dep/late.h':'#pragma once\nnamespace legacy { namespace sub { extern int checks; } }\n',
 'own/h.h':'#pragma once\n#include "dep.h"\nnamespace legacy { namespace sub { inline int q() { return 4; } struct Bits { int v = 3; }; } }\n',
 'own/t.h':'#pragma once\n#include "h.h"\nnamespace legacy {\nusing namespace sub;\ninline int each(Bits b) { return b.v; }\n}\n',
 'own/m.cpp':'#include "t.h"\n#include "late.h"\nint legacy::sub::checks = 1;\nint main() { return legacy::each(legacy::sub::Bits{}) + legacy::sub::q() + legacy::sub::checks; }\n'}

K['dir-pol']={**K['dir-stay4'],'dep/late.h':'#pragma once\n','own/late.h':'#pragma once\nnamespace legacy { namespace sub { extern int checks; } }\n','own/policy':'stay legacy::sub::checks\n'}
