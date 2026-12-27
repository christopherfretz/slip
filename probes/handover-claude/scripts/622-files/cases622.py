# WP-622 stage 1 programs. Every main() returns a value; o() is the C-linkage user.
import os,sys,importlib.util
H=os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0,H+'/../625-files')
s=importlib.util.spec_from_file_location('c625',H+'/../625-files/cases.py'); m=importlib.util.module_from_spec(s); s.loader.exec_module(m)
C={}
for k,v in m.CASES.items():
    if k.split('-')[0] in ('ch','cu','ck','ac','ad','cs','cb') : C[k]=v
def add(n,files,**kw): C[n]=dict(files=files,**kw)
PICK='template<class T, int V = legacy::look(T{3})> int pick(int) { return 1; }\ntemplate<class T> int pick(...) { return 2; }\n'
MAIN='#include "own.h"\nint main() { return legacy::o() + 10 * legacy::p(); }\n'
OWN='#pragma once\n#include "dep/dep.h"\nnamespace legacy { int o(); inline int p() { return 4; } }\n'
def two(n,dep,b,own=OWN,main=MAIN,more=None,**kw):
    f={'dep/dep.h':'#pragma once\n'+dep,'own.h':own,'m.cpp':main,'b.cpp':'#include "own.h"\n'+b}
    f.update(more or {}); add(n,f,**kw)
LOOK='namespace legacy { template<class T> constexpr int look(T t) { return hv(t); } }\n'
O='namespace legacy { int o() { return pick<int>(0); } }\n'
# the three programs of the public refs, verbatim
add('ref-25-35',{'dep/dep.h':'#pragma once\nnamespace legacy { struct N { int n; }; extern "C" constexpr int hv(N); }\n#define HV() hv\n#define LHV() legacy::hv\n',
 'own.h':'#pragma once\n#include "dep/dep.h"\nnamespace legacy { int o(); template<class T> constexpr int look(T t) { return hv(t); } inline int p() { return 5; } }\n',
 'def.h':'#pragma once\n#include "dep/dep.h"\nnamespace legacy { extern "C" constexpr int hv(N a) { return a.n; } }\n',
 'm.cpp':'#include "def.h"\n#include "own.h"\ntemplate<class T, int V = legacy::look(T{3})> int pick(int) { return 1; }\ntemplate<class T> int pick(...) { return 2; }\nint main() { return pick<legacy::N>(0) * 10 + 0 + legacy::o() + legacy::p(); }\n',
 'b.cpp':'#include "def.h"\n#include "own.h"\nnamespace legacy { int o() { return hv(N{10}); } int (*keep())(N) { return &hv; } }\n'})
OW='#pragma once\n#include "dep/dep.h"\nnamespace legacy { int o(); }\n'
def ref2(n,spec,dep,m_,o_,ns='legacy'):
    add(n,{'dep/dep.h':'#pragma once\n'+dep.replace('@',spec),'own.h':OW,'m.cpp':'#include "own.h"\n'+m_,
      'b.cpp':'#include "own.h"\nnamespace %s { extern "C" %s int hv(int a) { return a; } }\n'%(ns,spec)+o_})
D1='namespace legacy { extern "C" @ int hv(int); }\n'+LOOK+'#define HV() hv\n'
ref2('ref-41-42','constexpr',D1,'namespace legacy { int h() { return int(sizeof(HV()(1))); } }\nint main() { return legacy::h() * 10 + legacy::o(); }\n',PICK+O)
ref2('ref-41-control','',D1,'namespace legacy { int h() { return HV()(1); } }\nint main() { return legacy::h() * 10 + legacy::o(); }\n','namespace legacy { int o() { return look(4); } }\n')
D2='namespace legacy::in { extern "C" @ int hv(int); }\nnamespace legacy { using in::hv; }\n'+LOOK
M2='#define LV() legacy::hv\nnamespace legacy { inline int hv(const char*) { return 3; } }\nint main() { return (LV()("a") + int(sizeof(LV()(1)))) * 10 + legacy::o(); }\n'
ref2('ref-71-72','constexpr',D2,M2,PICK+O,'legacy::in')
ref2('ref-71-control','',D2.replace('return hv(t)','return in::hv(t)'),M2,'namespace legacy { int o() { return look(4); } }\n','legacy::in')
# WP-571's program: both halves owned, one written by a macro argument
def mac(n,kind,tail,pre=''):
    add(n,{'m.cpp':'#define OPEN namespace legacy\nnamespace legacy { struct N { int n; }; template<class T> constexpr int hv(T) { return 9; } template<class T> constexpr int look(T t) { return hv(t); } }\n#define BOTH(M) OPEN { extern "C" @ int hv(N); } namespace M { extern "C" @ int hv(N a) { return a.n; } }\nBOTH(legacy)\n'.replace('@',kind)+tail})
PK=PICK+'int main() { return pick<legacy::N>(0); }\n'
mac('zz571','constexpr',PK)
mac('mac-array','constexpr','int a[legacy::look(legacy::N{3})];\nint main() { return int(sizeof a / sizeof(int)); }\n')
mac('mac-inline','inline','int main() { return legacy::look(legacy::N{3}); }\n')
mac('mac-plain','','int main() { return legacy::look(legacy::N{3}); }\n')
# both halves owned: other reasons to part them
K='namespace legacy { struct B { static constexpr int k() { return 3; } }; }\n#define DEPK() B::k()\n#define TXT(x) #x\n'
DEC='namespace legacy { extern "C" constexpr int hv(int); }\n'; DEF='namespace legacy { extern "C" constexpr int hv(int a) { return a; } }\n'
def owned(n,dec,d,main=MAIN,b=PICK+O,dep=K,**kw):
    two(n,dep,'#include "def.h"\n'+b,main=main,more={'decl.h':'#pragma once\n#include "own.h"\n'+dec+LOOK,'def.h':'#pragma once\n#include "decl.h"\n'+d},**kw)
owned('own-whole',DEC,DEF)
owned('own-held-decl','namespace legacy { extern "C" constexpr int hv(int, int = DEPK()); }\n','namespace legacy { extern "C" constexpr int hv(int a, int) { return a; } }\n')
owned('own-held-def',DEC,'namespace legacy { extern "C" constexpr int hv(int a) { return a + DEPK() - 3; } }\n')
owned('own-policy',DEC,DEF,policy='# version 1\nstay legacy::hv\n')
owned('own-look-policy',DEC,DEF,policy='# version 1\nstay legacy::look\n')
owned('own-decl-macro','#define OPN(N) namespace N\nOPN(legacy) { extern "C" constexpr int hv(int); }\n',DEF)
owned('own-text','namespace legacy { inline const char* tx() { return TXT(legacy::hv); } }\n'+DEC,DEF)
# read-only declaration, owned definition: the forms
def ro(n,spec,use=None,block=0,dep_more='',defn=None,dec=None,hdr=0,b='',**kw):
    q=lambda x:('extern "C" { %s }' if block else 'extern "C" %s')%x
    dec=dec or q(f'{spec} int hv(int);'.strip()); defn=defn or q(f'{spec} int hv(int a) {{ return a; }}'.strip())
    ty='constexpr' if 'const' in spec else 'inline'
    dep=f'namespace legacy {{ {dec} }}\n'+LOOK.replace('constexpr int look',ty+' int look')+dep_more
    d=f'namespace legacy {{ {defn} }}\n'
    use=use or PICK+O
    if hdr: two(n,dep,'#include "def.h"\n'+b+use,main='#include "def.h"\n'+MAIN,more={'def.h':'#pragma once\n#include "own.h"\n'+d},**kw)
    else: two(n,dep,b+d+use,**kw)
CALL='namespace legacy { int o() { return look(3); } }\n'
ARR='int arr[legacy::look(3)];\nnamespace legacy { int o() { return int(sizeof arr / sizeof(int)); } }\n'
ro('ro-constexpr','constexpr'); ro('ro-constexpr-block','constexpr',block=1); ro('ro-constexpr-hdr','constexpr',hdr=1)
ro('ro-constexpr-array','constexpr',ARR); ro('ro-constexpr-call','constexpr',CALL)
ro('ro-inline','inline',CALL); ro('ro-inline-block','inline',CALL,block=1); ro('ro-inline-hdr','inline',CALL,hdr=1)
ro('ro-plain','',CALL); ro('ro-plain-block','',CALL,block=1)
ro('ro-noexcept','',CALL.replace('look(3)','look(3) + noexcept(hv(1))'),dec='extern "C" int hv(int) noexcept;',defn='extern "C" int hv(int a) noexcept { return a; }')
ro('ro-consteval','consteval',PICK.replace('legacy::look(T{3})','legacy::lk<3>()')+O,dep_more='namespace legacy { template<int N> constexpr int lk() { return hv(N); } }\n',stds=['20','23'])
C['ro-consteval']['files']['dep/dep.h']=C['ro-consteval']['files']['dep/dep.h'].replace(LOOK,'')
ro('ro-builtin','constexpr','namespace legacy { int o() { constexpr int c = __builtin_constant_p(look(3)) ? 1 : 2; return c; } }\n')
ro('ro-decltype','constexpr','template<class T> auto d(int) -> decltype(new int[sizeof(int[legacy::look(T{3})])], 1) { return 1; }\ntemplate<class T> int d(...) { return 2; }\nnamespace legacy { int o() { return d<int>(0); } }\n')
ro('ro-requires','constexpr','template<int N> struct I { };\ntemplate<class T> constexpr bool ok = requires { typename I<legacy::look(T{3})>; };\nnamespace legacy { int o() { return ok<int> ? 1 : 2; } }\n',stds=['20','23'])
ro('ro-ifconstexpr','constexpr','namespace legacy { int o() { constexpr bool c = noexcept(look(3)); int a = look(3); return a + c; } }\n')
ro('ro-using','constexpr',dep_more='namespace legacy { namespace u { using legacy::hv; } }\n')
ro('ro-friend','constexpr',dep_more='namespace legacy { struct Fr { friend constexpr int hv(int); }; }\n')
ro('ro-only-decl','',CALL,defn='extern "C" int hv(int);',b='extern "C" int hv(int a) { return a; }\n')
ro('ro-global-def','constexpr',defn='inline int unused() { return 0; }',b='extern "C" constexpr int hv(int a) { return a; }\n')
# read-only definition, owned redeclaration
def rev(n,spec,use=PICK.replace('legacy::look','legacy::lk')+O,lk=1):
    two(n,f'namespace legacy {{ extern "C" {spec} int hv(int a) {{ return a; }} }}\n',f'namespace legacy {{ extern "C" {spec} int hv(int); }}\nnamespace legacy {{ template<class T> constexpr int lk(T t) {{ return hv(t); }} }}\n'+use)
rev('rev-constexpr','constexpr'); rev('rev-inline','inline','namespace legacy { int o() { return hv(3); } }\n')
# variables
def var(n,dec,d,use): two(n,f'namespace legacy {{ {dec} inline int rd() {{ return cv; }} }}\n',f'namespace legacy {{ {d} }}\n{use}')
RD='namespace legacy { int o() { return rd() + cv; } }\n'
var('var-plain','extern "C" int cv;','extern "C" { int cv = 2; }',RD)
var('var-const','extern "C" const int cv;','extern "C" const int cv = 2;',RD+'int keep[legacy::cv];\n')
var('var-constexpr','extern "C" const int cv;','extern "C" constexpr int cv = 2;',RD+'int keep[legacy::cv];\n')
var('var-inline','extern "C" { extern int cv; }','extern "C" { int cv = 2; }',RD)
two('var-const-pick','namespace legacy { extern "C" const int cv; }\n','namespace legacy { extern "C" const int cv = 3; }\nnamespace legacy { template<class T> struct W { T t[cv]; }; }\n'+'template<class T, int V = sizeof(legacy::W<T>)> int pick(int) { return 1; }\ntemplate<class T> int pick(...) { return 2; }\n'+O)
two('var-const-look','namespace legacy { extern "C" const int cv; template<class T> constexpr int look(T) { return cv; } }\n','namespace legacy { extern "C" const int cv = 3; }\n'+PICK+O)
# one function, two namespaces, different default arguments, all owned
DA='namespace legacy { extern "C" int cf(int, int = 3); }\nnamespace other { extern "C" int cf(int, int = 4); }\n'
two('def-two','','#include "own.h"\nextern "C" int cf(int a, int b) { return a + b; }\nnamespace legacy { int o() { return cf(1); } }\n',own=OWN+DA,main='#include "own.h"\nint main() { return legacy::o() + 10 * other::cf(1); }\n')
two('def-two-body','','#include "own.h"\nnamespace legacy { int cf(int a, int b) { return a + b; } int o() { return cf(1); } }\n',own=OWN+DA,main='#include "own.h"\nint main() { return legacy::o() + 10 * other::cf(1); }\n')
two('def-ro-other','namespace other { extern "C" int cf(int, int = 4); }\n','namespace legacy { extern "C" int cf(int a, int b) { return a + b; } int o() { return cf(1); } }\n',own=OWN+'namespace legacy { extern "C" int cf(int, int = 3); }\n',main='#include "own.h"\nint main() { return legacy::o() + 10 * other::cf(1); }\n')
two('def-ro-acme','namespace acme { extern "C" int cf(int, int = 4); }\n','namespace legacy { extern "C" int cf(int a, int b) { return a + b; } int o() { return cf(1); } }\n',own=OWN+'namespace legacy { extern "C" int cf(int, int = 3); }\n',main='#include "own.h"\nint main() { return legacy::o() + 10 * acme::cf(1); }\n')
# the reverse: the two halves are apart before the move and together after it
def rd(n,spec,use,owned=0):
    A='namespace acme { extern "C" %s int hv(int); template<class T> constexpr int look(T t) { return hv(t); } }\n'%spec
    d='namespace legacy { extern "C" %s int hv(int a) { return a; } }\n'%spec
    two(n,'' if owned else A,d+use.replace('legacy::look','acme::look'),own='#pragma once\n#include "dep/dep.h"\n'+(A if owned else '')+'namespace legacy { int o(); inline int p() { return 4; } }\n')
for w in (0,1):
    t='jo-' if w else 'rd-'
    rd(t+'constexpr','constexpr',PICK+O,w); rd(t+'plain','','namespace legacy { int o() { return acme::look(3); } }\n',w); rd(t+'plain-both','','namespace legacy { int o() { return acme::look(3) + hv(1); } }\n',w)
    rd(t+'inline','inline','namespace legacy { int o() { return acme::look(3); } }\n',w)
    rd(t+'plain-addr','','namespace legacy { int o() { return &acme::hv == &legacy::hv ? 1 : 2; } }\n',w)
# one C-linkage function, two namespaces, different default arguments, each called through its own namespace
def df(n,dep,own,defn,use,main='#include "own.h"\nint main() { return legacy::o(); }\n'):
    two(n,dep,defn+use,own='#pragma once\n#include "dep/dep.h"\n'+own+'namespace legacy { int o(); }\n',main=main)
def dc(ns,v,kind=''): return 'namespace %s { extern "C" %sint c(int = %s); }\n'%(ns,kind,v)
DD='extern "C" int c(int a) { return a; }\n'
def dn(ns,kind=''): return 'namespace %s { extern "C" %sint c(int a) { return a; } }\n'%(ns,kind)
TW='namespace legacy { int o() { return %s::c() * 10 + %s::c(); } }\n'
# (i) both owned and moving together (two inner namespaces of the moving root)
df('df-in-both','',dc('legacy::a',5)+dc('legacy::b',7),DD,TW%('a','b'))
df('df-in-both-defa','',dc('legacy::a',5)+dc('legacy::b',7),dn('legacy::a'),TW%('a','b'))
df('df-in-outer','',dc('legacy',5)+dc('legacy::b',7),dn('legacy'),TW%('legacy','b'))
df('df-in-unqual','',dc('legacy::a',5)+dc('legacy::b',7),dn('legacy::a')+'namespace legacy::a { int f() { return c(); } }\nnamespace legacy::b { int g() { return c(); } }\n','namespace legacy { int o() { return a::f() * 10 + b::g(); } }\n')
df('df-in-pick','',dc('legacy::a',5,'constexpr ')+dc('legacy::b',7,'constexpr '),dn('legacy::a','constexpr ')+dn('legacy::b','constexpr ').replace('int a) { return a; }','int);'),'namespace legacy { template <int N> int t() { return N; } int o() { return t<a::c()>() * 10 + b::c(); } }\n')
# (ii) one owned and moving, one in another owned namespace that stays / in a read-only file
df('df-stay-owned','',dc('legacy',5)+dc('other',7),dn('legacy'),TW%('legacy','other'))
df('df-stay-owned-defo','',dc('legacy',5)+dc('other',7),dn('other'),TW%('legacy','other'))
df('df-ro-other',dc('other',7),dc('legacy',5),dn('legacy'),TW%('legacy','other'))
df('df-ro-other-defglobal',dc('other',7),dc('legacy',5),DD,TW%('legacy','other'))
df('df-ro-dest',dc('acme',7),dc('legacy',5),dn('legacy'),TW%('legacy','acme'))
df('df-ro-dest-inner',dc('acme::x',7),dc('legacy',5),dn('legacy'),TW%('legacy','acme::x'))
df('df-ro-dest-nodef','namespace acme { extern "C" int c(int); }\n',dc('legacy',5),dn('legacy'),'namespace legacy { int o() { return legacy::c() * 10 + acme::c(3); } }\n')
df('df-ro-dest-mover-nodef',dc('acme',7),'namespace legacy { extern "C" int c(int); }\n',dn('legacy'),'namespace legacy { int o() { return legacy::c(5) * 10 + acme::c(); } }\n')
df('df-ro-dest-same',dc('acme',5),dc('legacy',5),dn('legacy'),TW%('legacy','acme'))
df('df-ro-root','namespace legacy { extern "C" int c(int); }\n'+dc('other',7),dc('legacy',5),dn('legacy'),TW%('legacy','other'))
df('df-ro-root-two',dc('legacy::r',7),dc('legacy',5),dn('legacy'),TW%('legacy','r'))
# a tie holds a directive in a linkage block, beside a macro use that defines the function
def tie(n,kind,user):
    add(n,{'dep/dep.h':'#pragma once\nnamespace legacy {\nnamespace detail { inline constexpr int inner = 4; }\n}\n',
      'm.cpp':'#include "dep/dep.h"\nnamespace legacy { int f() { return 0; } using namespace detail; }\nint g();\nint main() { return g(); }\n',
      'b.cpp':'#include "dep/dep.h"\nnamespace legacy { struct N { int n; }; template<class T> %s int hv(T) { return 9; } template<class T> %s int look(T t) { return hv(t); } }\n// apart\n// apart\nnamespace legacy { extern "C" %s int hv(N); }\n// apart\n// apart\n#define BODY extern "C" %s int hv(N a) { return a.n; }\nnamespace legacy { extern "C++" { using namespace detail; BODY } }\n%s'%(kind,kind,kind,kind,user)},policy='# version 1\nstay legacy::f\n')
tie('tie-constexpr','constexpr','template<class T, int V = legacy::look(T{4})> int pick(int) { return 4; }\ntemplate<class T> int pick(...) { return 2; }\nint g() { return pick<legacy::N>(0); }\n')
tie('tie-inline','inline','int g() { return legacy::look(legacy::N{4}); }\n')
# which default a call takes: @D = defaults (used before, met after a move)
def dfu(n,dep,m): add('dfu-'+n,{'dep/dep.h':'#pragma once\n'+dep,'m.cpp':'#include "dep/dep.h"\n'+m})
DEFC='extern "C" int c(int v) { return v; }\n'
for tag,b in (('',5),('-eq',7)):
    ro='extern "C" int c(int = 7);\nnamespace acme { extern "C" int c(int = %d); }\n'%b
    dfu('global'+tag,ro,DEFC+'namespace legacy { int g() { return c(); } }\nint main() { return legacy::g(); }\n')
    dfu('inner'+tag,'extern "C" int c(int = 7);\nnamespace acme { namespace d { extern "C" int c(int = %d); } }\n'%b,DEFC+'namespace legacy { namespace d { inline int g() { return c(); } } }\nint main() { return legacy::d::g(); }\n')
    dfu('tmpl'+tag,ro,DEFC+'namespace legacy { template <class T> int g(T) { return c(); } }\nint main() { return legacy::g(1); }\n')
    dfu('ownhdr'+tag,'extern "C" int c(int = 7);\n',DEFC+'namespace acme { extern "C" int c(int = %d); }\nnamespace legacy { int g() { return c(); } }\nint main() { return legacy::g(); }\n'%b)
    dfu('pick'+tag,ro.replace('int c','constexpr int c'),'extern "C" constexpr int c(int v) { return v; }\nnamespace legacy { template <int N> int t() { return N; } int g() { return t<c()>(); } }\nint main() { return legacy::g(); }\n')
    dfu('order'+tag,'\n'.join(reversed(ro.strip().split('\n')))+'\n',DEFC+'namespace legacy { int g() { return c(); } }\nint main() { return legacy::g(); }\n')
    dfu('qualified'+tag,ro,DEFC+'namespace legacy { int g() { return ::c() * 10 + acme::c(); } }\nint main() { return legacy::g(); }\n')
    dfu('readmover'+tag,'extern "C" int c(int = 7);\nnamespace acme { extern "C" int c(int = %d); }\n'%b,DEFC+'namespace legacy { struct E {}; int g() { return c(); } int h() { using acme::c; return c(); } }\nint main() { return legacy::g() * 10 + legacy::h(); }\n')
# the second default names what moves
OWK='namespace legacy { inline constexpr int k = 5; }\n'
dfu('names','extern "C" int c(int = 7);\n',DEFC+OWK+'namespace other { extern "C" int c(int = legacy::k); }\nnamespace legacy { int g() { return other::c(); } }\nint main() { return legacy::g(); }\n')
dfu('names-hides','extern "C" int c(int = 7);\nnamespace acme { inline constexpr int q = 3; }\ninline constexpr int q = 6;\n',DEFC+'namespace legacy { inline constexpr int k = q; }\nnamespace other { extern "C" int c(int = legacy::k); }\nnamespace legacy { int g() { return other::c(); } }\nint main() { return legacy::g(); }\n')
dfu('names-moved','extern "C" int c(int = 7);\n#define K k\ninline constexpr int k = 6;\n',DEFC+OWK+'namespace legacy { namespace in { extern "C" int c(int = K); int g() { return c(); } } }\nint main() { return legacy::in::g(); }\n')
# source-location defaults
for tag,b in (('','5'),('-eq','__builtin_LINE()')):
    dfu('line'+tag,'extern "C" int c(int = __builtin_LINE());\nnamespace acme { extern "C" int c(int = %s); }\n'%b,DEFC+'namespace legacy { int g() { return c(); } }\nint main() { return legacy::g(); }\n')
dfu('func-eq','extern "C" int c(const char * = __builtin_FUNCTION());\nnamespace acme { extern "C" int c(const char * = __builtin_FUNCTION()); }\n','extern "C" int c(const char *v) { return v[0]; }\nnamespace legacy { int g() { return c(); } }\nint main() { return legacy::g(); }\n')
# no C linkage: a block-scope redeclaration
dfu('block','','namespace legacy { int c(int v = 5) { return v; } int g() { int c(int = 7); return c(); } int h() { return c(); } }\nint main() { return legacy::g() * 10 + legacy::h(); }\n')
dfu('block-enum','','namespace legacy { int c(int v = 5) { return v; } int g() { enum E { a = 7 }; static int s = 2; int c(int = a + sizeof(s)); return c(); } }\nint main() { return legacy::g(); }\n')
dfu('lambda','extern "C" int c(int = 7);\nnamespace other { extern "C" int c(int = [] { return 5; }()); }\n',DEFC+'namespace legacy { int g() { return other::c(); } }\nint main() { return legacy::g(); }\n')
dfu('nested','extern "C" int c(int = 7);\nnamespace other { extern "C" int c(int = ::c() + 1); }\n',DEFC+'namespace legacy { int g() { return other::c(); } }\nint main() { return legacy::g(); }\n')
# a moved use finds another declaration of the same C-linkage entity (no default, no split)
def fd(n,dep,m): add('fd-'+n,{'dep/dep.h':'#pragma once\n'+dep,'m.cpp':'#include "dep/dep.h"\n'+m})
CX='extern "C" constexpr int c(int);\nnamespace acme { extern "C" constexpr int c(int); }\n'
fd('constant',CX,'extern "C" constexpr int c(int v) { return v; }\nnamespace legacy { template <int N> int t() { return N; } int g() { return t<c(7)>(); } }\nint main() { return legacy::g(); }\n')
fd('fallback',CX,'extern "C" constexpr int c(int v) { return v; }\nnamespace legacy { template <class T, int V = c(T{7})> int p(int) { return 1; } template <class T> int p(...) { return 2; } int g() { return p<int>(0); } }\nint main() { return legacy::g(); }\n')
fd('inline',CX.replace('constexpr','inline'),'extern "C" inline int c(int v) { return v; }\nnamespace legacy { int g() { return c(7); } }\nint main() { return legacy::g(); }\n')
fd('plain',CX.replace('constexpr ',''),'extern "C" int c(int v) { return v; }\nnamespace legacy { int g() { return c(7); } }\nint main() { return legacy::g(); }\n')
fd('address',CX.replace('constexpr ',''),'extern "C" int c(int v) { return v; }\nnamespace legacy { template <int (*F)(int)> struct A { static constexpr int v = 1; }; template <> struct A<&::c> { static constexpr int v = 2; }; int g() { return A<&c>::v; } }\nint main() { return legacy::g(); }\n')
fd('variable','extern "C" const int k;\nnamespace acme { extern "C" const int k; }\n','extern "C" const int k = 7;\nnamespace legacy { template <int N> int t() { return N; } int g() { return t<k>(); } }\nint main() { return legacy::g(); }\n')
fd('noexcept','extern "C" int c(int);\nnamespace acme { extern "C" [[deprecated]] int c(int); }\n','extern "C" int c(int v) { return v; }\nnamespace legacy { int g() { return c(7); } }\nint main() { return legacy::g(); }\n')
CASES=C
if __name__=='__main__':
    for k in sys.argv[1:] or C:
        if len(sys.argv)<2: print(k); continue
        print('#####',k)
        for f,t in C[k]['files'].items(): print('==',f); print(t,end='')

# A block-scope declaration of a C-linkage function or variable in a function that stays (WP-622, found late).
_same='namespace legacy { extern "C" int w(int a) { return a; } inline bool same(int (*f)(int)) { return f == &w; } }\n'
CASES['bx-address']={'files':{'m.cpp':_same+'namespace legacy { int m() { extern "C++" int z(); return 0; } }\n' if False else _same+'// apart\nnamespace legacy { extern "C" int m() { int w(int); return same(&w) ? 1 : 2; } }\n// apart\nint main() { return legacy::m(); }\n'},'policy':'stay legacy::m\n'}
CASES['bx-address-policyless']={'files':dict(CASES['bx-address']['files'])}
CASES['bx-call']={'files':{'m.cpp':_same+'// apart\nnamespace legacy { extern "C" int m() { int w(int); return w(3); } }\n// apart\nint main() { return legacy::m(); }\n'},'policy':'stay legacy::m\n'}
CASES['bx-ro']={'files':{'dep/d.h':'#pragma once\nnamespace legacy { extern "C" { inline int m() { int w(int); return w(3); } inline auto p() { int w(int); return &w; } } }\n','m.cpp':'#include "dep/d.h"\n'+_same+'int main() { return legacy::same(legacy::p()) ? legacy::m() : 9; }\n'}}
CASES['bx-ro-var']={'files':{'dep/d.h':'#pragma once\nnamespace legacy { extern "C" { inline const int *p() { extern int v; return &v; } } }\n','m.cpp':'#include "dep/d.h"\nnamespace legacy { extern "C" int v; int v = 3; inline bool same(const int *q) { return q == &v; } }\nint main() { return legacy::same(legacy::p()) ? *legacy::p() : 9; }\n'}}
CASES['bx-ro-look']={'files':{'dep/d.h':'#pragma once\nnamespace legacy { extern "C" { template_free } }\n'.replace('template_free','inline int m() { int w(int); return w(3); }'),'m.cpp':'#include "dep/d.h"\n'+_same+'int main() { return legacy::m() + legacy::w(1); }\n'}}
_d='#pragma once\nnamespace legacy { extern "C" { inline int m() { int w(int); return w(3); } inline auto p() { int w(int); return &w; } } }\n'
CASES['bx-ro-after']={'files':{'dep/d.h':_d,'m.cpp':_same+'#include "dep/d.h"\nint main() { return legacy::same(legacy::p()) ? legacy::m() : 9; }\n'}}
CASES['bx-ro-other-tu']={'files':{'dep/d.h':_d,'own.h':'#pragma once\nnamespace legacy { extern "C" int w(int); inline bool same(int (*f)(int)) { return f == &w; } int go(int (*)(int)); }\n','b.cpp':'#include "own.h"\nnamespace legacy { extern "C" int w(int a) { return a; } int go(int (*f)(int)) { return same(f) ? 3 : 9; } }\n','m.cpp':'#include "dep/d.h"\nnamespace legacy { int go(int (*)(int)); }\nint main() { return legacy::go(legacy::p()); }\n'}}
CASES['bx-ro-var-after']={'files':{'dep/d.h':'#pragma once\nnamespace legacy { extern "C" { inline const int *p() { extern int v; return &v; } } }\n','m.cpp':'namespace legacy { extern "C" int v; int v = 3; inline bool same(const int *q) { return q == &v; } }\n#include "dep/d.h"\nint main() { return legacy::same(legacy::p()) ? *legacy::p() : 9; }\n'}}
CASES['bx-ro-member']={'files':{'dep/d.h':'#pragma once\nnamespace legacy { extern "C" { struct S { static auto p() { int w(int); return &w; } }; } }\n','m.cpp':_same+'#include "dep/d.h"\nint main() { return legacy::same(legacy::S::p()) ? 3 : 9; }\n'}}
CASES['rq-c1b']={'files':{'dep/c.h':'#pragma once\nnamespace legacy { extern "C" int cf(int); }\n','m.cpp':'#include "dep/c.h"\nnamespace legacy { extern "C" { inline int cf(int) { return 3; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n'}}
CASES['wp406-c-var']={'files':{'dep/d.h':'#pragma once\nnamespace legacy { extern "C" { extern int c_var; } }\n','m.cpp':'#include "dep/d.h"\nnamespace legacy { struct M { unsigned long long v; }; extern "C" { extern int c_var; }\nnamespace literals { constexpr M operator""_m(unsigned long long v) { return {v}; } } }\nusing namespace legacy::literals;\nstatic_assert((5_m).v == 5);\ninline int k() { return legacy::c_var; }\nextern "C" { int c_var = 1; }\nint main() { return k(); }\n'}}
CASES['rq-c1b-alone']={'files':{f:t.replace('int cf(long) { return 2; }\n','') for f,t in CASES['rq-c1b']['files'].items()}}
CASES['bx-ro-look-split']={'files':{f:t.replace('} inline bool','} }\nnamespace legacy { inline bool') for f,t in CASES['bx-ro-look']['files'].items()}}
CASES['n38-owned']={'files':{'dep/dep.h':'#pragma once\nnamespace legacy { struct Dep {}; }\n','acme.h':'#pragma once\nnamespace acme { extern "C" int c_fn(int); }\n','m.cpp':'#include "dep/dep.h"\n#include "acme.h"\nnamespace legacy { struct Mine { int n; }; extern "C" int c_fn(int); int q() { return Mine{1}.n; } }\nint main() { return legacy::c_fn(1) + legacy::q(); }\n','b.cpp':'extern "C" int c_fn(int a) { return a + 40; }\n'}}
CASES['n38-owned-def']={'files':{**CASES['n38-owned']['files'],'m.cpp':CASES['n38-owned']['files']['m.cpp'].replace('int c_fn(int);','int c_fn(int a) { return a + 40; }'),'b.cpp':'int unused_b;\n'}}
_D={'dep/dep.h':'namespace legacy { extern "C" int cf(int); }\n'}
_A='#include "dep/dep.h"\nnamespace legacy { extern "C" { inline int cf(int) { return 0; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); }%s }\nint main() { return %s; }\n'
CASES['rqt-found']={'files':{**_D,'a.cpp':_A%(' int m() { return 1; }','legacy::g() + legacy::m()')}}
CASES['rqt-held']={'files':{**_D,'a.cpp':_A%('','legacy::g()')}}
for _k in ('rqt-found','rqt-held'):
    # the same with values that tell the two functions apart from nothing at all, and a constexpr use
    CASES[_k+'-v']={'files':{f:t.replace('return 0;','return 40;').replace('return 2;','return 20;') for f,t in CASES[_k]['files'].items()}}
    CASES[_k+'-c']={'files':{'dep/dep.h':'namespace legacy { extern "C" constexpr int cf(int); }\n','a.cpp':CASES[_k+'-v']['files']['a.cpp'].replace('inline int cf','constexpr int cf').replace('int cf(long)','constexpr int cf(long)').replace('return cf(1);','constexpr int k = cf(1); return k;')}}
# two namespaces, a closure each as default argument; and the use that finds another declaration (WP-675)
add('df-closures',{'m.cpp':'namespace legacy { extern "C" int hv(int a = [] { return 5; }()); int g() { return hv(); } }\nnamespace other { extern "C" int hv(int a = [] { return 7; }()); int h() { return hv(); } }\nnamespace legacy { extern "C" int hv(int a) { return a; } }\nint main() { return legacy::g()*10+other::h(); }\n'})
add('fd-found',{'dep/d.h':'extern "C" constexpr int c(int);\nnamespace acme { extern "C" constexpr int c(int); }\n','m.cpp':'#include "dep/d.h"\nextern "C" constexpr int c(int v) { return v; }\nnamespace legacy {\ntemplate <class T, int V = c(T{7})> int p(int) { return 1; }\ntemplate <class T> int p(...) { return 2; }\nint g() { return p<int>(0); }\n}\nint main() { return legacy::g(); }\n'})
