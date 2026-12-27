# h1.py <out> <name=bin,..> <modes eng,lad,ord> <stds> [regex]: a read-only file opens the destination namespace (acme) of legacy => acme
# program = <body>/<what the opening holds>/<how it is reached>; line: values clang++-19/g++-13 before -> after | files published | stop | movers/refused units | causes | first reason
import sys,os,json,subprocess,shutil,re
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
MODE={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}; CC=['clang++-19','g++-13']
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
HOLD={'none':None,'comment':'// nothing\n','other':'namespace other { }\n','empty':'namespace acme { }\n','class':'namespace acme { struct Pre { int v; }; }\n','func':'namespace acme { int pre(int); }\n',
 'nested':'namespace acme { namespace in { } }\n','nestedcls':'namespace acme { namespace in { struct Pre { int v; }; } }\n','inline':'namespace acme { inline namespace v1 { } }\n','inlinecls':'namespace acme { inline namespace v1 { struct Pre { int v; }; } }\n'}
BODY={
 'simple':{'own.h':'#pragma once\nnamespace legacy { struct T { int v; }; inline int f(T t) { return t.v; } }\n','m.cpp':'#include "own.h"\nint main() { legacy::T t{7}; return legacy::f(t); }\n','b.cpp':'#include "own.h"\nint b() { return legacy::f({1}); }\n'},
 'nested':{'own.h':'#pragma once\nnamespace legacy { namespace in { struct T { int v; }; } inline int f(in::T t) { return t.v; } }\n','m.cpp':'#include "own.h"\nusing namespace legacy;\nint main() { in::T t{7}; return f(t); }\n','b.cpp':'#include "own.h"\nint b() { return legacy::f(legacy::in::T{1}); }\n'},
 'decl':{'own.h':'#pragma once\nnamespace legacy { class T; T *mk(); struct C { static int s; int m() const; T *t; friend int g(const C &); }; int g(const C &); enum E : int { A = 1, B = 6 }; }\n','m.cpp':'#include "own.h"\nusing namespace legacy;\nclass legacy::T { public: int v = 0; };\nlegacy::T *legacy::mk() { return new T; }\nint C::s = 1;\nint C::m() const { return s; }\nint legacy::g(const C &c) { return c.m() + B; }\nint main() { C c; c.t = mk(); return g(c); }\n','b.cpp':'#include "own.h"\nint b() { return legacy::A; }\n'},
 'macro':{'own.h':'#pragma once\n#define MK(E) inline E operator|(E a, E b) { return E(int(a) | int(b)); }\n#define USE legacy::X\nnamespace legacy { enum X { P = 1, Q = 6 }; MK(X) template <class T> struct Tr { static constexpr int v = 0; }; }\n#define OPT(T) namespace legacy { template <> struct Tr<T> { static constexpr int v = 7; }; }\nOPT(int)\n','m.cpp':'#include "own.h"\nint main() { USE x = legacy::P | legacy::Q; return x == 7 ? legacy::Tr<int>::v : 0; }\n','b.cpp':'#include "own.h"\nint b() { return legacy::P; }\n'},
}
BODY['usingmacro']={'own.h':'#pragma once\n#define ENABLE() using ::legacy::D::any; using ::legacy::D::operator|\nnamespace legacy { enum E { A = 1, B = 6 }; namespace D { constexpr bool any(E e) { return int(e) != 0; } constexpr E operator|(E a, E b) { return E(int(a) + int(b)); } } ENABLE(); }\n','m.cpp':'#include "own.h"\nint main() { legacy::E e = legacy::A | legacy::B; return any(e) ? int(e) : 0; }\n','b.cpp':'#include "own.h"\nint b() { return legacy::A; }\n'}
BODY['usingmacro2']={k:v.replace('using ::legacy::D::operator|\n','using ::legacy::D::operator|\n#define NS_B namespace legacy {\n') for k,v in BODY['usingmacro'].items()}
BODY['twohdr']={'bit.h':'#pragma once\n#define ENABLE() using ::legacy::D::any\nnamespace legacy { template <class E> struct M { static constexpr int v = 7; }; namespace D { template <class E> constexpr int any(E) { return legacy::M<E>::v; } } ENABLE(); }\n','own.h':'#pragma once\n#include "bit.h"\nnamespace legacy { namespace sub { enum E { A }; ENABLE(); } }\n','m.cpp':'#include "own.h"\nusing namespace legacy;\nint main() { return any(sub::A); }\n','b.cpp':'#include "own.h"\n#include "bit.h"\nnamespace legacy { int b() { return any(sub::A); } }\n','c.cpp':'#include "bit.h"\nint c() { return ::legacy::D::any(1); }\n'}
M='int main() { return legacy::f(); }\n'
def mb(body,use,extra='',m=None): return {'own.h':'#pragma once\n#define U() '+body+'\nnamespace legacy { namespace D { constexpr int g() { return 7; } struct S { int v; }; } '+use+' }\n','m.cpp':'#include "own.h"\n'+(m or M),'b.cpp':'#include "own.h"\nint b() { return legacy::f(); }\n'}
BODY['m-uroot']=mb('using ::legacy::D::g','U(); inline int f() { return g(); }')
BODY['m-uroot-bare']={'own.h':BODY['m-uroot']['own.h'].replace('#define U() using ::legacy::D::g\n','').replace('U();','using ::legacy::D::g;'),'m.cpp':BODY['m-uroot']['m.cpp'],'b.cpp':BODY['m-uroot']['b.cpp']}
BODY['m-uns']=mb('using legacy::D::g','U(); inline int f() { return g(); }')
BODY['m-dir']=mb('using namespace ::legacy::D','U(); inline int f() { return g(); }')
BODY['m-exprroot']=mb('::legacy::D::g()','inline int f() { return U(); }')
BODY['m-expr']=mb('legacy::D::g()','inline int f() { return U(); }')
BODY['m-typeroot']=mb('::legacy::D::S','inline int f() { return U(){7}.v; }')
BODY['m-direct']=mb('::legacy::h()','inline int h() { return 7; } inline int f() { return U(); }')
BODY['m-outside']={'own.h':'#pragma once\n#define U() ::legacy::f()\nnamespace legacy { inline int f() { return 7; } }\n','m.cpp':'#include "own.h"\nint main() { return U(); }\n','b.cpp':'#include "own.h"\nint b() { return U(); }\n'}
BODY['m-outofline']={'own.h':'#pragma once\nnamespace legacy { struct T { int v; int g(); }; int f(); namespace D { int h(); } }\n','m.cpp':'#include "own.h"\nint legacy::T::g() { return v; }\nint legacy::D::h() { return 7; }\nint legacy::f() { return D::h(); }\nint main() { return legacy::f(); }\n','b.cpp':'#include "own.h"\nint b() { return legacy::f(); }\n'}
BODY['m-one']={'own.h':'#pragma once\nnamespace legacy { inline int f() { return 7; } }\n','m.cpp':'#define U() ::legacy::f()\n#include "own.h"\nint main() { return U(); }\n'}
# e-*: the expansions of ONE body read DIFFERENT entities with the same written text; other::acme holds a rival (0/50) that would be read silently
def ent(defs,rival,uses,main): return {'own.h':'#pragma once\nnamespace legacy { int f(); struct T { int v; int g() const; }; }\nnamespace other { namespace legacy { int f(); struct T { int v; int g() const; }; }'+(' namespace acme { inline int f0() { return 0; } int f(); struct T { int v; int g() const; }; }' if rival else '')+' }\n'+defs+'\n'+uses+'\n','m.cpp':'#include "own.h"\n'+main,'b.cpp':'#include "own.h"\nint b() { legacy::T t{1}; return t.v; }\n'}
FD='int legacy::f() { return 7; }\nint other::legacy::f() { return 0; }\nint legacy::T::g() const { return v; }\nint other::legacy::T::g() const { return v; }\n'
for r,k in ((False,''),(True,'-rival')):
  R=' namespace other { int acme::f() { return 50; } int acme::T::g() const { return 50; } }\n' if r else ''
  BODY['e-call'+k]=ent('#define U() legacy::f()',r,'inline int p() { return U(); }\nnamespace other { inline int q() { return U(); } }',FD+R+'int main() { return p() + other::q(); }\n')
  BODY['e-using'+k]=ent('#define U() using legacy::f',r,'namespace a1 { U(); inline int p() { return f(); } }\nnamespace other { namespace a2 { U(); inline int q() { return f(); } } }',FD+R+'int main() { return a1::p() + other::a2::q(); }\n')
  BODY['e-dir'+k]=ent('#define U() using namespace legacy',r,'namespace a1 { U(); inline int p() { return f(); } }\nnamespace other { namespace a2 { U(); inline int q() { return f(); } } }',FD+R+'int main() { return a1::p() + other::a2::q(); }\n')
  BODY['e-type'+k]=ent('#define U() legacy::T',r,'inline int p() { U() t{7}; return t.v; }\nnamespace other { inline int q() { U() t{0}; return t.g(); } }',FD+R+'int main() { return p() + other::q(); }\n')
  BODY['e-decl'+k]=ent('#define DEF(r) int legacy::f() { return r; }\n#define DEG(r) int legacy::T::g() const { return r; }',r,'','DEF(7)\nDEG(1)\nnamespace other { DEF(0)\nDEG(0) }\nint main() { ::legacy::T t{0}; other::legacy::T u{0}; return legacy::f() + other::legacy::f() + t.g() + u.g() - 1; }\n')
  BODY['e-tmpl'+k]=ent('#define U(T) legacy::f() + T(0)',r,'template <class X> int p() { return U(X); }\nnamespace other { template <class X> int q() { return U(X); } }',FD+R+'int main() { return p<int>() + other::q<int>(); }\n')
# eo-*: the expansions that differ are in different READERS: m.cpp reads legacy::X, c.cpp reads other::legacy::X through the same owned header's body
def eobs(d,mu,cu,rival):
  o='#pragma once\nnamespace legacy { inline int f() { return 7; } struct T { int v; int g() const { return v; } }; }\n'+d+'\n'
  c='#include "own.h"\nnamespace other { namespace legacy { inline int f() { return 0; } struct T { int v; int g() const { return 0; } }; }'+(' namespace acme { inline int f() { return 50; } struct T { int v; int g() const { return 50; } }; }' if rival else '')+' '+cu+' }\nint c() { return other::q(); }\n'
  return {'own.h':o,'m.cpp':'#include "own.h"\nint c();\n'+mu+'int main() { return p() + c(); }\n','b.cpp':'#include "own.h"\nint b() { return legacy::f(); }\n','c.cpp':c}
for r in (False,True):
  k='-rival' if r else ''
  BODY['eo-call'+k]=eobs('#define U() legacy::f()','int p() { return U(); }\n','int q() { return U(); }',r)
  BODY['eo-type'+k]=eobs('#define U() legacy::T','int p() { U() t{7}; return t.g(); }\n','int q() { U() t{1}; return t.g(); }',r)
  BODY['eo-using'+k]=eobs('#define U() using legacy::f','U();\nint p() { return f(); }\n','namespace z { U(); int q() { return f(); } } using z::q;',r)
  BODY['eo-dir'+k]=eobs('#define U() using namespace legacy','U();\nint p() { return f(); }\n','namespace z { U(); int q() { return f(); } } using z::q;',r)
  BODY['eo-tmpl'+k]=eobs('#define U(T) legacy::f() + T(0)','template <class X> int p1() { return U(X); }\nint p() { return p1<int>(); }\n','template <class X> int q1() { return U(X); } int q() { return q1<int>(); }',r)

P={}
def build():
  for b,fs in BODY.items():
    for h,t in HOLD.items():
      for way in ['include','forced','some','forcedsome','owned','ownedforced','late','unlisted','unlistedforced','rebuilt','rebuiltforced']:
        if t is None and way!='include': continue
        F=dict(fs); own=way.startswith('owned'); name='pre.h' if own else 'gen/pre.h' if way.startswith('reb') else '../ext/pre.h' if way.startswith('unl') else 'dep/pre.h'; force=[]
        if t is not None:
          F[name]='#pragma once\n'+t
          if 'forced' in way: force=['m.cpp'] if way=='forcedsome' else [f for f in fs if f.endswith('.cpp')]
          else:
            for f in fs:
              if f.endswith('.cpp') and (way!='some' or f=='m.cpp'): F[f]=F[f]+f'#include "{name}"\n' if way=='late' else f'#include "{name}"\n'+F[f]
        P[f'{b}/{h}/{way}']=(F,name,force)
W={
 'sig':'namespace acme { namespace D { constexpr int g() { return 50; } } }\n',
 'sigtmpl':'namespace acme { namespace D { template <class T = int> constexpr int g(T = 0) { return 50; } } }\n',
 'better':'namespace acme { namespace D { constexpr int g(int) { return 50; } } }\n',
 'otherD':'namespace acme { namespace D { struct Q { }; } }\n',
 'typeD':'namespace acme { struct D { static constexpr int g() { return 50; } }; }\n',
 'inlineg':'namespace acme { inline namespace v1 { namespace D { constexpr int g(int) { return 50; } } } }\n',
 'inlineD':'namespace acme { inline namespace v1 { namespace D { constexpr int g() { return 50; } } } }\n',
 'fdirect':'namespace acme { constexpr int g(int) { return 50; } }\n',
 'udirD':'namespace aux { constexpr int g(int) { return 50; } } namespace acme { namespace D { using namespace aux; } }\n',
 'udir':'namespace aux { constexpr int g(int) { return 50; } namespace D { constexpr int g(int) { return 50; } } } namespace acme { using namespace aux; }\n',
 'udirsame':'namespace aux { constexpr int g() { return 50; } namespace D { constexpr int g() { return 50; } } } namespace acme { using namespace aux; }\n',
 'nsg':'namespace acme { namespace g { } }\n',
}
def twins():
  for h,t in W.items():
    for b,call in {'plain':('constexpr int g() { return 7; }','g()'),'long':('constexpr int g(long) { return 7; }','g(1)')}.items():
      for mac in (1,0):
        use='U()' if mac else 'using ::legacy::D::g'
        own='#pragma once\n'+('#define U() using ::legacy::D::g\n' if mac else '')+'namespace legacy { namespace D { '+b[1:0]+call[0]+' } '+use+'; inline int f() { return '+call[1]+'; } }\n'
        F={'dep/pre.h':'#pragma once\n'+t,'own.h':own,'m.cpp':'#include "dep/pre.h"\n#include "own.h"\nint main() { return legacy::f(); }\n','b.cpp':'#include "dep/pre.h"\n#include "own.h"\nint b() { return legacy::f(); }\n'}
        P[f"tw-{h}-{b}/{'macro' if mac else 'bare'}/include"]=(F,'dep/pre.h',[])
        G=dict(F); G['m.cpp']=G['m.cpp'].replace('#include "dep/pre.h"\n','')+'#include "dep/pre.h"\n'
        P[f"tw-{h}-{b}/{'macro' if mac else 'bare'}/late"]=(G,'dep/pre.h',[])
        H=dict(F); H['b.cpp']='#include "own.h"\nint b() { return legacy::f(); }\n'
        P[f"tw-{h}-{b}/{'macro' if mac else 'bare'}/some"]=(H,'dep/pre.h',[])
def twins2():
  T={
   'tmplcall':('constexpr int g(long) { return 7; }','template <class T> constexpr int k(T t) { return g(t); } inline int f() { return k(1); }'),
   'tmpldep':('template <class T> constexpr int g(T) { return 7; }','template <class T> constexpr int k(T t) { return g(t); } inline int f() { return k(1); }'),
   'dflt':('constexpr int g(long, int x = 7) { return x; }','inline int f(int v = g(1)) { return v; }'),
   'dtype':('constexpr char g(long) { return 7; }','inline int f() { return sizeof(decltype(g(1))) == 1 ? 7 : 50; }'),
   'addr':('constexpr int g(long) { return 7; }','constexpr int ap(int (*p)(long)) { return p(1); } constexpr int ap(int (*)(int)) { return 50; } inline int f() { return ap(g); }'),
   'noexc':('constexpr int g(long) noexcept { return 7; }','inline int f() { return noexcept(g(1)) ? 7 : 50; }'),
   'clsname':('struct g { char c[7]; };','inline int f() { return sizeof(g); }'),
   'hidden':('struct S { friend constexpr int h(S, long) { return 7; } }; constexpr int g(long) { return 7; }','inline int f() { return g(1); }'),
  }
  for h in ('better','sigtmpl','sig'):
    for b,(d,u) in T.items():
      own='#pragma once\n#define U() using ::legacy::D::g\nnamespace legacy { namespace D { '+d+' } U(); '+u+' }\n'
      pre='#pragma once\n'+W[h]
      F={'dep/pre.h':pre,'own.h':own}
      for w in ('include','late','some'):
        G=dict(F)
        inc='#include "dep/pre.h"\n'; o='#include "own.h"\n'
        G['m.cpp']=(inc+o if w!='late' else o)+'int main() { return legacy::f(); }\n'+(inc if w=='late' else '')
        G['b.cpp']=(o if w=='some' else inc+o)+'int b() { return legacy::f(); }\n'
        P[f"t2-{h}-{b}/macro/{w}"]=(G,'dep/pre.h',[])
def twins3():
  # name captured in moved code by what the dependency's acme already has
  A={'aux':'namespace aux { @ } namespace acme { using namespace aux; }\n','own':'namespace acme { @ }\n','inl':'namespace acme { inline namespace v1 { @ } }\n','auxin':'namespace acme { namespace in { @ } using namespace in; }\n','anon':'namespace acme { namespace { @ } }\n'}
  B={
   'call':('constexpr int h(int) { return 50; }','constexpr int h(long) { return 7; }\n','','h(1) + g() - 7'),
   'tmpl':('template <class T> constexpr int h(T) { return 50; }','constexpr int h(long) { return 7; }\n','','h(1) + g() - 7'),
   'dep':('constexpr int h(int) { return 50; }','constexpr int h(long) { return 7; }\n','template <class T> constexpr int k(T t) { return h(t); }','k(1) + g() - 7'),
   'szof':('struct h { char c[50]; };','constexpr int h(long) { return 7; }\nconstexpr int (*hp)(long) = h;\n','','h(1) + g() - 7'),
   'ns':('namespace q { constexpr int h(int) { return 50; } }','namespace q { constexpr int h(long) { return 7; } }\n','','q::h(1) + g() - 7'),
   'dflt':('constexpr int h(int) { return 50; }','constexpr int h(long) { return 7; }\n','constexpr int k(int v = h(1)) { return v; }','k() + g() - 7'),
   'noex':('constexpr int h(int) noexcept(false) { return 1; }','constexpr int h(long) noexcept { return 7; }\n','','(noexcept(h(1)) ? 7 : 50) + g() - 7'),
   'op':('struct L { int v; }; constexpr int operator+(L, int) { return 50; }','struct G { int v; }; constexpr int operator+(G, long) { return 7; }\n','','(G{1} + 1) + g() - 7'),
  }
  for a,t in A.items():
    for b,(dep,glob,mem,ex) in B.items():
      for mac in ('macro','bare','plain'):
        u={'macro':'U();','bare':'using ::legacy::D::g;','plain':'using D::g;'}[mac]
        own='#pragma once\n'+glob+('#define U() using ::legacy::D::g\n' if mac=='macro' else '')+'namespace legacy { namespace D { constexpr int g() { return 7; } } '+u+' '+mem+' inline int f() { return '+ex+'; } }\n'
        for w in ('include','late','some'):
          i='#include "dep/pre.h"\n'; o='#include "own.h"\n'
          m=(i+o if w!='late' else o)+'int main() { return legacy::f(); }\n'+(i if w=='late' else '')
          bb=(o if w=='some' else i+o)+'int b() { return legacy::f(); }\n'
          P[f"t3-{a}-{b}/{mac}/{w}"]=({'dep/pre.h':'#pragma once\n'+t.replace('@',dep),'own.h':own,'m.cpp':m,'b.cpp':bb},'dep/pre.h',[])
DEP={ # body: (prelude, namespace members, value expression; g() is 7)
 'call':('','template <class T> constexpr int to_u(T t) { return int(t); } template <class E> constexpr int under(E e) { return legacy::to_u(e); } inline int f() { return under(7); }'),
 'callroot':('','template <class T> constexpr int to_u(T t) { return int(t); } template <class E> constexpr int under(E e) { return ::legacy::to_u(e); } inline int f() { return under(7); }'),
 'callnest':('','namespace h { namespace d { template <class A> constexpr int impl(A a, A) { return int(a); } } } template <class A> constexpr int comb(A a, A b) { return ::legacy::h::d::impl(a, b); } inline int f() { return comb(7, 1); }'),
 'callfwd':('#include <utility>\n','template <class C, class F> constexpr int mapr(C&& c, F f) { return f(c); } template <class C> int m2(C&& c) { return legacy::mapr(std::forward<C>(c), [](auto e) -> int { return e; }); } inline int f() { return m2(7); }'),
 'varinit':('','template <class T> constexpr int to_u(T t) { return int(t); } struct En { static constexpr int L = 7; }; template <class E> constexpr int vv = legacy::to_u(E::L); inline int f() { return vv<En>; }'),
 'varinitu':('','template <class T> constexpr int to_u(T t) { return int(t); } struct En { static constexpr int L = 7; }; template <class E> constexpr int vv = to_u(E::L); inline int f() { return vv<En>; }'),
 'fn':('','constexpr int to_u(int t) { return t; } template <class E> constexpr int under(E e) { return legacy::to_u(e); } inline int f() { return under(7); }'),
 'nondep':('','template <class T> constexpr int to_u(T t) { return int(t); } constexpr int under(int e) { return legacy::to_u(e); } inline int f() { return under(7); }'),
 'nondeptmpl':('','template <class T> constexpr int to_u(T t) { return int(t); } template <class E> constexpr int under(E) { return legacy::to_u(7); } inline int f() { return under(1); }'),
 'unq':('','template <class T> constexpr int to_u(T t) { return int(t); } template <class E> constexpr int under(E e) { return to_u(e); } inline int f() { return under(7); }'),
}
def deps():
  H2={'none':None,'comment':'// c\n','empty':'namespace acme { }\n','class':'namespace acme { struct Pre { }; }\n'}
  for b,(pre,mem) in DEP.items():
    for h,t in H2.items():
      own='#pragma once\n'+pre+'namespace legacy { '+mem+' }\n'; i='#include "dep/pre.h"\n' if t else ''; o='#include "own.h"\n'
      F={'own.h':own,'m.cpp':i+o+'int main() { return legacy::f(); }\n','b.cpp':i+o+'int b() { return legacy::f(); }\n','dep/pre.h':'#pragma once\n'+(t or '')}
      P[f"d-{b}/{h}/include"]=(F,'dep/pre.h',[])
def stays():
  # the old root also has a part that stays
  H2={'none':None,'comment':'// c\n','empty':'namespace acme { }\n','class':'namespace acme { struct Pre { }; }\n'}
  R={'ro':('namespace legacy { struct Ro { int v; }; }\n','',''),            # opened in a read-only header, not used
     'rouse':('namespace legacy { struct Ro { int v; }; }\n','',' inline int ru(Ro r) { return r.v; }'),
     'rofn':('namespace legacy { inline int rf() { return 0; } }\n','',' inline int ru() { return rf(); }'),
     'rosame':('namespace legacy { template <class T> constexpr int to_u(T, T, T) { return 50; } inline int rq() { return to_u(1, 1, 1); } }\n','',''),
     'rofwd':('namespace legacy { struct Later; int uses(Later*); }\n','',' struct Later { int v; };')}
  for b,(pre,mem) in DEP.items():
    for r,(ro,_,add) in R.items():
     for h,t in H2.items():
      own='#pragma once\n#include "dep/ro.h"\n'+pre+'namespace legacy { '+mem+add+' }\n'; i='#include "dep/pre.h"\n' if t else ''; o='#include "own.h"\n'
      F={'own.h':own,'m.cpp':i+o+'int main() { return legacy::f(); }\n','b.cpp':i+o+'int b() { return legacy::f(); }\n','dep/pre.h':'#pragma once\n'+(t or ''),'dep/ro.h':'#pragma once\n'+ro}
      P[f"s-{b}-{r}/{h}/include"]=(F,'dep/pre.h',[])
def outs():
  # out-of-line definitions under a using-directive, while a read-only part of the old root stays
  H2={'none':None,'comment':'// c\n','empty':'namespace acme { }\n','class':'namespace acme { struct Pre { }; }\n'}
  OWN='namespace legacy { struct T { int v; int g() const; T &add(int); }; int h(T t); }\n'
  DEF='int T::g() const { return v; }\nT &T::add(int k) { v += k; return *this; }\n'
  for r,(ro,use) in {'nostay':('',''),'ro':('namespace legacy { struct Ro { int v; }; }\n',''),'rouse':('namespace legacy { struct Ro { int v; }; }\n','int ru(Ro r) { return r.v; }\n'),'rofn':('namespace legacy { inline int rf(int a) { return a; } }\n','int ru() { return rf(1); }\n')}.items():
    for dn,(d,df) in {'dir':('using namespace legacy;\n',DEF),'rdir':('using namespace ::legacy;\n',DEF),'qual':('','int legacy::T::g() const { return v; }\nlegacy::T &legacy::T::add(int k) { v += k; return *this; }\n'),'fn':('using namespace legacy;\n',DEF+'int legacy::h(T t) { return t.g(); }\n')}.items():
      if dn=='qual' and use: use2=use.replace('Ro r','legacy::Ro r').replace('rf(','legacy::rf(')
      else: use2=use
      for h,t in H2.items():
        i='#include "dep/pre.h"\n' if t else ''; o='#include "own.h"\n'
        m=i+o+d+df+use2+'int main() { legacy::T t{3}; return t.add(4).g(); }\n'
        P[f"o-{dn}-{r}/{h}/include"]=({'own.h':'#pragma once\n#include "dep/ro.h"\n'+OWN,'m.cpp':m,'b.cpp':i+o+'int b() { return legacy::T{1}.v; }\n','dep/pre.h':'#pragma once\n'+(t or ''),'dep/ro.h':'#pragma once\n'+ro},'dep/pre.h',[])
def refd():
  # out-of-line definitions under a using-directive; the header also has the macro-body using-declaration
  H2={'none':None,'comment':'// c\n','empty':'namespace acme { }\n','class':'namespace acme { struct Pre { }; }\n'}
  for r,(mac,use) in {'uroot':('using ::legacy::D::g','U();'),'dirsub':('using namespace ::legacy::D','namespace sub { U(); }')}.items():
    for two in ('one','two'):
      for h,t in H2.items():
        i='#include "dep/pre.h"\n' if t else ''
        bit='#pragma once\n#define U() '+mac+'\nnamespace legacy { namespace D { constexpr int g() { return 7; } } '+use+' }\n'
        own='#pragma once\nnamespace legacy { struct T { int v; int g() const; T &add(int); }; int h(T t); }\n'
        F={'own.h':(bit+own if two=='one' else own),'dep/pre.h':'#pragma once\n'+(t or '')}
        if two=='two': F['bit.h']=bit
        inc='#include "own.h"\n'+('#include "bit.h"\n' if two=='two' else '')
        F['m.cpp']=i+inc+'using namespace legacy;\nint T::g() const { return v; }\nT &T::add(int k) { v += k; return *this; }\nint legacy::h(T t) { return t.g(); }\nint main() { T t{3}; return h(t.add(4)); }\n'
        F['b.cpp']=i+inc+'int b() { return legacy::T{1}.v; }\n'
        P[f"r-{r}-{two}/{h}/include"]=(F,'dep/pre.h',[])
def ctl():
  # the entity in the macro body stays for a reason of its own, no opening needed: is the other one in the same opening held?
  H2={'none':None,'comment':'// c\n','empty':'namespace acme { }\n'}
  for w,use in {'same':'namespace legacy { namespace D { constexpr int g() { return 7; } } U(); }\n','split':'namespace legacy { namespace D { constexpr int g() { return 7; } } }\nnamespace legacy { U(); }\n','sameT':'namespace legacy { namespace D { constexpr int g() { return 7; } } struct T { int v; int g() const; T &add(int); }; int h(T t); U(); }\n'}.items():
    for dd in ('dir','nodir'):
      for h,t in H2.items():
        i='#include "dep/pre.h"\n' if t else ''
        own='#pragma once\n#define U() using ::legacy::D::g\n'+use+('' if w=='sameT' else 'namespace legacy { struct T { int v; int g() const; T &add(int); }; int h(T t); }\n')
        q='' if dd=='dir' else 'legacy::'
        m=i+'#include "own.h"\n'+('using namespace legacy;\n' if dd=='dir' else '')+f'int {q}T::g() const {{ return v; }}\n{q}T &{q}T::add(int k) {{ v += k; return *this; }}\nint legacy::h(T t) {{ return t.g(); }}\nint main() {{ {q}T t{{3}}; return legacy::h(t.add(4)); }}\n'
        P[f"c-{w}-{dd}/{h}/include"]=({'own.h':own,'m.cpp':m,'b.cpp':i+'#include "own.h"\nint b() { return legacy::T{1}.v; }\n','dep/pre.h':'#pragma once\n'+(t or '')},'dep/pre.h',[])
def whole():
  # n-: the unit sees no stayer of the old root, another unit does; the directive must be renamed whole, declarators follow it
  H2={'none':None,'comment':'// c\n','empty':'namespace acme { }\n','class':'namespace acme { struct Pre { }; }\n'}
  OWN='#pragma once\nnamespace legacy { struct T { int v; int g() const; T add(int) const; static T mk(int); static int s; }; int h(T t); T k(T t); }\n'
  D={'ret':'T T::add(int k) const { return T{v + k}; }\nint T::g() const { return v; }\nT T::mk(int k) { return T{k}; }\nint T::s = 0;\nT legacy::k(T t) { return t; }\nint legacy::h(T t) { return t.g() + T::s; }\n'}
  D['ns']=D['ret']
  for r,ro in {'ro':'namespace legacy { struct Ro { int v; }; }\n','fn':'namespace legacy { inline int rf() { return 0; } }\n','nostay':'// none\n'}.items():
    for q,dd in {'dir':'using namespace legacy;\n','rdir':'using namespace ::legacy;\n'}.items():
      for h,t in H2.items():
        i='#include "dep/pre.h"\n' if t else ''
        m=i+'#include "own.h"\n'+dd+D['ret']+'int main() { return h(k(T::mk(3).add(4))); }\n'
        P[f"n-{q}-{r}/{h}/include"]=({'own.h':OWN,'m.cpp':m,'b.cpp':i+'#include "dep/ro.h"\n#include "own.h"\nint b() { return legacy::T{1}.v; }\n','dep/ro.h':'#pragma once\n'+ro,'dep/pre.h':'#pragma once\n'+(t or '')},'dep/pre.h',[])
def rows2():
  # q-: BitmaskEnum.h: templates and operators, the macro used in the namespace itself and in namespaces below and beside it
  H2={'none':None,'comment':'// c\n','empty':'namespace acme { }\n','class':'namespace acme { struct Pre { }; }\n'}
  T='template <class E> constexpr E operator|(E a, E b) { return E(int(a) | int(b)); } template <class E> constexpr bool any(E e) { return int(e) != 0; }'
  for u,(mac,at) in {'own':('','U();'),'sub':('','U(); } namespace legacy { namespace sys { U(); enum Q { A = 1, B = 6 }; }'),'out':('','U(); } namespace other { U(); enum Q { A = 1, B = 6 }; } namespace legacy {'),'outonly':('','} namespace other { U(); enum Q { A = 1, B = 6 }; } namespace legacy {')}.items():
    for dd in ('dir','nodir'):
      for h,t in H2.items():
        i='#include "dep/pre.h"\n' if t else ''
        own='#pragma once\n#define U() using ::legacy::D::operator|; using ::legacy::D::any\nnamespace legacy { enum Z { ZA = 1, ZB = 6 }; namespace D { '+T+' } '+at+' }\nnamespace legacy { inline int f() { Z z = ZA'+('' if u=='outonly' else ' | ZB')+'; return 7; } }\n'
        e={'own':'0','sub':'int(legacy::sys::A | legacy::sys::B) - 7','out':'int(other::A | other::B) - 7','outonly':'int(other::A | other::B) - 7'}[u]
        m=i+'#include "own.h"\n'+('using namespace legacy;\nint main() { return f() + ' if dd=='dir' else 'int main() { return legacy::f() + ')+e+'; }\n'
        P[f"q-{u}-{dd}/{h}/include"]=({'own.h':own,'m.cpp':m,'b.cpp':i+'#include "own.h"\nint b() { return legacy::f(); }\n','dep/pre.h':'#pragma once\n'+(t or '')},'dep/pre.h',[])
def macst():
  # the text of the namespace uses a macro whose state changes later in the unit (#undef): Kiln's model of the moved text refuses (MacroStateDiffers)
  for n in [x for x in P if x[:2] in('q-','n-','r-')]:
    F,name,force=P[n]; G=dict(F); k=n.index('-')
    for g in ('own.h','bit.h'):
      if g in G:
        o=G[g]
        if 'namespace D {' in o: o=o.replace('#pragma once\n','#pragma once\n#define NOTE(x) x\n',1).replace('namespace D { ','namespace D { constexpr int NOTE(zz) = 1; ',1)+'#undef NOTE\n'
        elif 'struct T { ' in o: o=o.replace('#pragma once\n','#pragma once\n#define NOTE2(x) x\n',1).replace('struct T { ','struct T { static constexpr int NOTE2(zz) = 1; ',1)+'#undef NOTE2\n'
        G[g]=o
    P[n[:k]+'m'+n[k:]]=(G,name,force)
def lates():
  # l-: a read-only header opens the old namespace AFTER the directive and the definitions: the directive cannot be renamed whole
  for n in [x for x in P if x[:2]=='n-' and '-ro/' in x]:
    F,name,force=P[n]; G=dict(F); G['m.cpp']=G['m.cpp'].replace('int main()','#include "dep/ro.h"\nint main()'); P['l'+n[1:]]=(G,name,force)
    G=dict(F); G['m.cpp']=G['m.cpp']+'#include "dep/ro.h"\n'; P['le'+n[1:]]=(G,name,force)
def deptw():
  # dt-<rival>-<form>-<inst|uninst>/<macro|bare>/<first|after>: a call that depends on a template parameter; the read-only acme has a rival that may win at INSTANTIATION.
  # uninst: nothing instantiates it in the program the tool reads; VAL=-DINST instantiates it in the check
  RV={'win':'namespace acme { @ constexpr int to_u(int) { return 50; } # }\n','one':'namespace acme { @ constexpr int to_u(char) { return 50; } # }\n','ptr':'namespace acme { @ template <class T> constexpr int to_u(T *) { return 50; } # }\n','cptr':'namespace acme { @ template <class T> constexpr int to_u(const T *) { return 50; } # }\n','spec':'namespace acme { @ template <class T> struct Id { using type = T; }; template <class T> constexpr int to_u(T, typename Id<T>::type * = nullptr) { return 50; } # }\n','udir':'namespace aux { @ constexpr int to_u(int) { return 50; } # } namespace acme { using namespace aux; }\n','udirD':'namespace aux { constexpr int to_u(int) { return 50; } } namespace acme { namespace D { using namespace aux; } }\n','cref':'namespace acme { @ template <class T> constexpr int to_u(T &) { return 50; } # }\n','cvoid':'namespace acme { @ constexpr int to_u(const void *) { return 50; } # }\n','none':'namespace acme { }\n'}
  # form: macro body, text of the use (V = the argument)
  FM={'qual':('::legacy::to_u(V)',''),'quns':('legacy::to_u(V)',''),'adl':('to_u(V)','' ),'using':('using ::legacy::to_u','U'),'usingD':('using ::legacy::D::to_u','U'),'dir':('using namespace ::legacy','U')}
  for r,t in RV.items():
   for f,(b,u) in FM.items():
    for arg,val in (('int','7'),('E *','(E *)nullptr')):
     if f=='adl' and arg=='int': continue
     inD=f=='usingD'; ro='#pragma once\n'+t.replace('@','namespace D {' if inD else '').replace('#','}' if inD else '') if 'udir' not in r else '#pragma once\n'+t.replace('@','').replace('#','')
     fn='template <class T> constexpr int to_u(T) { return 7; }'
     if r=='cref': fn='template <class T> constexpr int to_u(const T &) { return 7; }'
     if r=='cvoid': fn='constexpr int to_u(...) { return 7; }'
     for mac in ('macro','bare'):
      body='return to_u(v);' if f=='adl' else None
      if u: use=('U(); ' if mac=='macro' else b+'; ')+'return to_u(v);'; d='#define U() '+b+'\n' if mac=='macro' else ''
      else: use='return '+('CALL(v)' if mac=='macro' else b.replace('V','v'))+';'; d='#define CALL(V) '+b+'\n' if mac=='macro' else ''
      own='#pragma once\n'+d+'namespace legacy { enum E { A }; '+('namespace D { '+fn+' }' if inD else fn)+' }\ntemplate <class T> int use(T v) { '+use+' }\n'
      for inst in ('inst','uninst'):
       main='using legacy::E;\nusing Arg = '+arg+';\n'+('int main() { return use(Arg{}); }\n' if inst=='inst' else '#ifdef INST\nint main() { return use(Arg{}); }\n#else\nint main() { return 7; }\n#endif\n')
       for w in ('first','after'):
        i='#include "dep/pre.h"\n'; o='#include "own.h"\n'
        P[f"dt-{r}-{f}-{'ptr' if '*' in arg else 'int'}-{inst}/{mac}/{w}"]=({'dep/pre.h':ro,'own.h':own,'m.cpp':(i+o if w=='first' else o+i)+main,'b.cpp':'#include "own.h"\nint b() { return legacy::A; }\n'},'dep/pre.h',[])
def val(cc,std,root,exe,src,name,force):
  o=[]
  for f in src:
    r=subprocess.run([cc,'-std='+std,'-I'+root,'-w']+os.environ.get('VAL','').split()+(['-include',root+'/'+name] if f in force else [])+['-c',f,'-o',exe+f+'.o'],cwd=root,capture_output=True,text=True)
    if r.returncode: return 'CE'
    o.append(exe+f+'.o')
  r=subprocess.run([cc]+o+['-o',exe],capture_output=True)
  return 'LE' if r.returncode else str(subprocess.run([exe]).returncode)
def one(t):
  n,std,mode,(w,exe)=t; d=f'{OUT}/{n.replace("/","_")}-{std}-{mode}-{w}'; shutil.rmtree(d,ignore_errors=True); s=d+'/src'
  F,name,force=P[n]
  for p,x in F.items(): os.makedirs(os.path.dirname(f'{s}/{p}'),exist_ok=True); open(f'{s}/{p}','w').write(x)
  os.makedirs(s+'/dep',exist_ok=True); os.makedirs(s+'/gen',exist_ok=True); src=[p for p in F if p.endswith('.cpp')]
  json.dump([{'directory':s,'file':f'{s}/{p}','arguments':['clang++-19','-I'+s,'-std='+std]+(['-include',s+'/'+name] if p in force else [])+['-c',f'{s}/{p}']} for p in src],open(d+'/cdb.json','w'))
  x=subprocess.run(['nice',exe,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','1','--db',d+'/cdb.json','--owned',s,'--readonly',s+'/dep','--rebuilt',s+'/gen','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p']+MODE[mode]+os.environ.get('XOPT','').split(),capture_output=True,text=True,env=env)
  open(d+'/err','w').write(x.stderr); open(d+'/out','w').write(x.stdout); p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
  a=[val(c,std,s,d+'/x',src,name,force) for c in CC]; post=['-']*2
  if p:
    shutil.copytree(s,d+'/g'); q=subprocess.run(['patch','-p0','-s'],cwd=d+'/g',input=p,text=True,capture_output=True); post=['PATCH']*2 if q.returncode else [val(c,std,d+'/g',d+'/x',src,name,force) for c in CC]
  try: q=json.load(open(d+'/q')); st=q['stop_reason']
  except Exception: st='EXIT '+x.stderr.strip()[-250:].replace('\n',' ')
  files=','.join(sorted(set(re.findall(r'^\+\+\+ (\S+)',p,re.M))))
  if not os.environ.get('KEEP'): shutil.rmtree(d,ignore_errors=True)
  return f"{n} {std} {mode} {w} {'/'.join(a)} -> {'/'.join(post)} | {files or '-'} | {st} | {x.returncode}"
if __name__=='__main__':
  build(); twins(); twins2(); twins3(); deps(); stays(); outs(); refd(); ctl(); whole(); rows2(); lates(); macst(); deptw(); OUT='$BUILD/755-scratch/w/'+sys.argv[1]; bins=[b.split('=') for b in sys.argv[2].split(',')]; rx=sys.argv[5] if len(sys.argv)>5 else ''
  T=[(n,s,m,b) for n in P if re.search(rx,n) for s in sys.argv[4].split(',') for m in sys.argv[3].split(',') for b in bins]
  with ThreadPoolExecutor(int(os.environ.get('N','4'))) as ex:
    for l in ex.map(one,T): print(l,flush=True)
