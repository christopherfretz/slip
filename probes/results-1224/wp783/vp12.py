# each image twice: the using-declaration from a read-only macro (m-) and written out (t-)
V.clear()
BITS='namespace lib { struct X {}; inline int q(X, int) { return 1; } }\n'
def pair(n,body_pre,body_post,dep='',mac='using ::lib::q;',lib=BITS,extra=None):
 for k in 'mt':
  use='USE()' if k=='m' else mac
  h='#pragma once\n'+lib+'#define USE() '+mac+'\n'+dep
  if k=='t': h=h.replace('USE()\n','USE_()\n')
  f=lambda b:'#include "dep/r.h"\n'+b.replace('@',use)
  h=h.replace('@',mac)
  V[k+'-'+n]=({'dep/r.h':h,'m.cpp':f(body_pre)},{'m.cpp':f(body_post)})
M='int main() { return %s::go(); }\n'
OK='namespace %s { @ inline int go() { return q(lib::X(), 1); } }\n'
pair('right',OK%'legacy'+M%'legacy',OK%'acme'+M%'acme')
pair('right-full',OK%'legacy'+M%'legacy',OK%'acme'+M%'acme',dep='namespace acme { @ }\n')
N='namespace %s { namespace N { @ inline int go() { return q(lib::X(), 1); } } }\nint main() { return %s::N::go(); }\n'
pair('right-nested',N%(('legacy',)*2),N%(('acme',)*2))
pair('right-nested-full',N%(('legacy',)*2),N%(('acme',)*2),dep='namespace acme { namespace N { @ } }\n')
pair('right-class','namespace legacy { struct A { int m(int) { return 1; } }; struct C : A { using A::m; int m(long) { return 2; } }; inline int go() { return C().m(1); } }\n'+M%'legacy','namespace acme { struct A { int m(int) { return 1; } }; struct C : A { using A::m; int m(long) { return 2; } }; inline int go() { return C().m(1); } }\n'+M%'acme')
# wrong ones
pair('dest-overload',OK%'legacy'.replace('1)','1L)')+M%'legacy',OK%'acme'+M%'acme',dep='namespace acme { inline int q(lib::X, long) { return 9; } template <class T> int q(T, int) = delete; inline int q(const lib::X &, char) { return 3; } }\n')
O='namespace %s { @ inline int go() { return q(lib::X(), 1L); } }\n'
pair('dest-overload2',O%'legacy'+M%'legacy',O%'acme'+M%'acme',dep='namespace acme { inline int q(lib::X, long) { return 9; } }\n')
R='namespace %s { %s inline int go() { return q(lib::X(), 1L); } %s }\n'
pair('order',(R%('legacy','inline int q(...) { return 5; }','@')).replace('lib::X(), ','')+M%'legacy',(R%('acme','@ inline int q(...) { return 5; }','')).replace('lib::X(), ','')+M%'acme',lib='namespace lib { inline int q(long) { return 1; } }\n')
pair('order-tmpl','namespace legacy { inline int q(int, ...) { return 5; } template <class T> int go(T t) { return q(1, t); } @ }\nint main() { return legacy::go(1L); }\n','namespace acme { inline int q(int, ...) { return 5; } @ template <class T> int go(T t) { return q(1, t); } }\nint main() { return acme::go(1L); }\n',lib='namespace lib { inline int q(int, long) { return 1; } }\n')
pair('lost',OK%'legacy'+M%'legacy',(OK%'acme').replace('@','')+M%'acme')
pair('lost-unused','namespace legacy { @ inline int go() { return 1; } }\n'+M%'legacy','namespace acme { inline int go() { return 1; } }\n'+M%'acme')
pair('left','namespace legacy { @ inline int go() { return 1; } }\n'+M%'legacy','namespace legacy { @ }\nnamespace acme { inline int go() { return 1; } }\n'+M%'acme')
pair('lost-full',OK%'legacy'+M%'legacy',(OK%'acme').replace('@','')+M%'acme',dep='namespace acme { @ }\n')
pair('twice','namespace legacy { @ inline int go() { return 1; } }\n'+M%'legacy','namespace acme { @ @ inline int go() { return 1; } }\n'+M%'acme')
pair('elsewhere','namespace legacy { namespace A {} namespace B { @ } inline int go() { return 1; } }\n'+M%'legacy','namespace acme { namespace A { @ } namespace B { } inline int go() { return 1; } }\n'+M%'acme')
# a body that names something relative to where it stands
LR='namespace lib { struct X {}; }\n'
pair('rel-same','namespace legacy { namespace bits { inline int q(int) { return 1; } } @ inline int go() { return q(1); } }\n'+M%'legacy','namespace acme { namespace bits { inline int q(int) { return 1; } } @ inline int go() { return q(1); } }\n'+M%'acme',mac='using bits::q;')
pair('rel-other','namespace bits { inline int q(int) { return 1; } }\nnamespace legacy { @ inline int go() { return q(1); } }\n'+M%'legacy','namespace bits { inline int q(int) { return 1; } }\nnamespace acme { @ inline int go() { return q(1); } }\n'+M%'acme',mac='using bits::q;',dep='namespace acme { namespace bits { inline int q(int) { return 9; } } }\n')
pair('rel-other-unused','namespace bits { inline int q(int) { return 1; } }\nnamespace legacy { @ inline int go() { return 1; } }\n'+M%'legacy','namespace bits { inline int q(int) { return 1; } }\nnamespace acme { @ inline int go() { return 1; } }\n'+M%'acme',mac='using bits::q;',dep='namespace acme { namespace bits { inline int q(int) { return 9; } } }\n')
pair('rel-more','namespace legacy { namespace bits { inline int q(long) { return 1; } } @ inline int go() { return q(1); } }\n'+M%'legacy','namespace acme { namespace bits { inline int q(long) { return 1; } } @ inline int go() { return q(1); } }\n'+M%'acme',mac='using bits::q;',dep='namespace acme { namespace bits { inline int q(int) { return 9; } } }\n')
pair('rel-more-unused','namespace legacy { namespace bits { inline int q(long) { return 1; } } @ inline int go() { return 1; } }\n'+M%'legacy','namespace acme { namespace bits { inline int q(long) { return 1; } } @ inline int go() { return 1; } }\n'+M%'acme',mac='using bits::q;',dep='namespace acme { namespace bits { inline int q(int) { return 9; } } }\n')
pair('nested-capture','namespace legacy { namespace N { inline int go() { return q(1); } } }\nint main() { return legacy::N::go(); }\n'.replace('namespace legacy','inline int q(int) { return 1; }\nnamespace legacy { namespace N { @ } }\nnamespace legacy'),'inline int q(int) { return 1; }\nnamespace acme { namespace N { @ } }\nnamespace acme { namespace N { inline int go() { return q(1); } } }\nint main() { return acme::N::go(); }\n',mac='using ::lib::z;',lib='namespace lib { inline void z() {} }\n',dep='namespace acme { namespace N { inline int q(int) { return 9; } } }\n')
