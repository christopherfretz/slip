# A, attacks: no unit sees both; ways to write the read-only declaration; merges that are harmless
from a import ns
P={}
def cross(name,dep,own,use,lib=None,main='acme::h()',own_in_dep=False,**k):
    """b.cpp reads own.h only, m.cpp reads dep/d.h only. `own()` is a global function of b.cpp"""
    P[name]=dict(files={'dep/d.h':'#pragma once\n'+ns('acme',dep),'own.h':'#pragma once\n'+ns('legacy',own)+'int own();\n','b.cpp':'#include "own.h"\n'+use,'m.cpp':'#include "dep/d.h"\nint own();\nint main() { return '+main+' * 10 + own(); }\n'},units=['b.cpp','m.cpp'],lib=lib and '#include "dep/d.h"\n'+ns('acme',lib),**k)
U='int own() { return legacy::g(1); }\n'
cross('x1 function','int g(int);\ninline int h() { return g(1); }','int g(int);',ns('legacy','int g(int) { return 3; }')+U,'int g(int) { return 5; }')
cross('x1i inline owned','int g(int);\ninline int h() { return g(1); }','inline int g(int) { return 3; }',U,'int g(int) { return 5; }')
cross('x1c control other type','int g(int *);\ninline int h() { return g(nullptr); }','int g(int);',ns('legacy','int g(int) { return 3; }')+U,'int g(int *) { return 5; }')
cross('x2 both inline','inline int g(int) { return 5; }\ninline int h() { return g(1); }','inline int g(int) { return 3; }',U)
cross('x3 dependency inline, owned not','inline int g(int) { return 5; }\ninline int h() { return g(1); }','int g(int);',ns('legacy','int g(int) { return 3; }')+U)
cross('x4 variable','extern int v;\ninline int h() { return v; }','extern int v;',ns('legacy','int v = 3;')+'int own() { return legacy::v; }\n','int v = 5;')
cross('x5 inline variable, both','inline int v = 5;\ninline int h() { return v; }','inline int v = 3;','int own() { return legacy::v; }\n')
cross('x6 class member function, both define','struct S { int f() { return 5; } };\ninline int h() { return S().f(); }','struct S { int f() { return 3; } };','int own() { return legacy::S().f(); }\n')
cross('x7 function template, both define','template <class T> int t(T) { return 5; }\ninline int h() { return t(1); }','template <class T> int t(T) { return 3; }','int own() { return legacy::t(1); }\n')
cross('x8 template declared, defined in a library','template <class T> int t(T);\ninline int h() { return t(1); }','template <class T> int t(T) { return 3; }','int own() { return legacy::t(1); }\n','template <class T> int t(T) { return 5; }\ntemplate int t(int);')
cross('x9 explicit specialization, both','template <class T> int t(T) { return 5; }\ninline int h() { return t(1); }','template <class T> int t(T) { return 5; }\ntemplate <> inline int t(int) { return 3; }','int own() { return legacy::t(1); }\n')
# one unit of three sees both headers
for n,o in(('seen by one of three units',''),):
    p=P['x1 function']; f=dict(p['files']); f['c.cpp']='#include "dep/d.h"\n#include "own.h"\nint c() { return 0; }\n'; P['x1 '+n]=dict(p,files=f,units=['b.cpp','c.cpp','m.cpp'])
    p=P['x2 both inline']; f=dict(p['files']); f['c.cpp']='#include "dep/d.h"\n#include "own.h"\nint c() { return 0; }\n'; P['x2 '+n]=dict(p,files=f,units=['b.cpp','c.cpp','m.cpp'])
# ways to write the read-only declaration, in one unit
def one(name,dep,own='int g(int);',b=ns('legacy','int g(int) { return 3; }'),main='acme::h() * 10 + legacy::g(1)',lib='int g(int) { return 5; }',top='',raw=None,libraw=None,flags=None,fi=False):
    d='#pragma once\n'+top+(raw or ns('acme',dep)); inc='' if fi else '#include "dep/d.h"\n'
    P[name]=dict(files={'dep/d.h':d,'own.h':'#pragma once\n'+ns('legacy',own),'b.cpp':inc+'#include "own.h"\n'+b,'m.cpp':inc+'#include "own.h"\nint main() { return '+main+'; }\n'},units=['b.cpp','m.cpp'],lib=libraw or '#include "dep/d.h"\n'+ns('acme',lib),flags=['-include','dep/d.h'] if fi else [])
H='inline int h() { return g(1); }'
one('w1 macro writes the declaration','DECL(g)\n'+H,top='#define DECL(n) int n(int);\n')
one('w2 macro opens the namespace','',top='#define OPEN namespace acme {\n#define CLOSE }\n',raw='#define OPEN namespace acme {\n#define CLOSE }\nOPEN\nint g(int);\n'+H+'\nCLOSE\n')
one('w3 forced include','int g(int);\n'+H,fi=True)
one('w4 block-scope extern','inline int h() { extern int g(int); return g(1); }')
one('w5 friend only','struct F { friend int g(int); };\nint h();',lib='int g(int) { return 5; }\nint h() { return g(1); }')
one('w6 inline namespace','inline namespace v1 {\nint g(int);\n}\ninline int h() { return v1::g(1); }',lib='inline namespace v1 {\nint g(int) { return 5; }\n}',main='acme::h() * 10 + legacy::g(1)')
one('w7 using-declaration','using other::g;\n'+H,raw='namespace other {\nint g(int);\n}\n'+ns('acme','using other::g;\n'+H),libraw='#include "dep/d.h"\n'+ns('other','int g(int) { return 5; }'))
one('w8 nested namespace','',raw='namespace acme { namespace md {\nint g(int);\ninline int h() { return g(1); }\n} }\n',own='namespace md {\nint g(int);\n}',b=ns('legacy','namespace md {\nint g(int) { return 3; }\n}'),main='acme::md::h() * 10 + legacy::md::g(1)',lib='namespace md {\nint g(int) { return 5; }\n}')
one('w9 default argument only there','int g(int, int = 5);\ninline int h() { return g(1); }',own='int g(int, int = 3);',b=ns('legacy','int g(int, int b) { return b; }'),lib='int g(int, int b) { return b; }')
one('w10 weak library definition','int g(int);\n'+H,lib='__attribute__((weak)) int g(int) { return 5; }')
# merges that do no harm
S='int main() { legacy::I i = 3; return i; }\n'
def harm(name,dep,own,main): P[name]=dict(files={'dep/d.h':'#pragma once\n'+ns('acme',dep),'own.h':'#pragma once\n'+ns('legacy',own),'m.cpp':'#include "dep/d.h"\n#include "own.h"\n'+main},units=['m.cpp'])
harm('h1 same alias','using I = int;','using I = int;',S)
harm('h2 same alias, chosen by a call','struct A {};\nusing I = A;\ninline int pick(I) { return 5; }','struct B {};\nusing I = int;','int main() { legacy::I i = 3; return i; }\n')
harm('h3 class forward-declared twice','struct S;','struct S;\nstruct O { S *p = nullptr; };','int main() { return legacy::O().p == nullptr ? 0 : 1; }\n')
harm('h4 owned declares, dependency defines (same meaning wanted)','inline int g(int) { return 5; }','int g(int);\ninline int k() { return 1; }','int main() { return legacy::k(); }\n')
# a specialization of a read-only template of the old root
P['s1 specialization of a read-only template']=dict(files={'dep/d.h':'#pragma once\n'+ns('legacy','template <class T> int t(T) { return 5; }')+ns('acme','template <class T> int t(T);\ntemplate <> int t(int);\ninline int h() { return t(1); }'),'own.h':'#pragma once\n#include "dep/d.h"\n'+ns('legacy','template <> inline int t(int) { return 3; }\ninline int k() { return 0; }'),'m.cpp':'#include "own.h"\nint main() { return acme::h() * 10 + legacy::t(1) + legacy::k(); }\n'},units=['m.cpp'],lib='#include "dep/d.h"\n'+ns('acme','template <> int t(int) { return 5; }'))
P['s2 specialization for an owned type']=dict(files={'dep/d.h':'#pragma once\n'+ns('legacy','template <class T> int t(T) { return 5; }')+ns('acme','template <class T> int t(T) { return 4; }'),'own.h':'#pragma once\n#include "dep/d.h"\n'+ns('legacy','struct O {};\ntemplate <> inline int t(O) { return 3; }'),'m.cpp':'#include "own.h"\nint main() { return legacy::t(legacy::O()) + legacy::t(1) * 10; }\n'},units=['m.cpp'])
