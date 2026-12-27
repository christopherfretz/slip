CASES={}
KC='constexpr'; KI='inline'
CONST='''#include "dep/d.h"
%s
namespace legacy {
template <class T, int V = w(T{7})> int p(int) { return 1; }
template <class T> int p(...) { return 2; }
int g() { return p<int>(0); }
}
int main() { return legacy::g(); }
'''
BODY='''#include "dep/d.h"
%s
namespace legacy { template <class T> int k(T t) { return w(t); } int g() { return k(1); } }
int main() { return legacy::g(); }
'''
DEFC='namespace legacy { extern "C" constexpr int w(int a) { return a; } }'
DEFI='namespace legacy { extern "C" inline int w(int a) { return a; } }'
def add(n,dep,m,**x):
    f={'dep/d.h':'#pragma once\n'+dep,'m.cpp':m}; f.update(x); CASES[n]={'files':f}
for kind,body,df,q in(('const',CONST,DEFC,'constexpr'),('body',BODY,DEFI,'inline')):
    d='extern "C" %s int w(int);'%q; L='namespace legacy { %s }\n'%d; M=body%df
    # the four of the review, and F13 (declared in the old root only)
    add(kind+'-dest',L+'namespace acme { %s }\n'%d,M)
    add(kind+'-global',L+d+'\n',M)
    add(kind+'-old-only',L,M)
    # order of the two declarations
    add(kind+'-dest-first','namespace acme { %s }\n'%d+L,M)
    # elsewhere: another namespace; one with a directive in the destination
    add(kind+'-other',L+'namespace other { %s }\n'%d,M)
    add(kind+'-other-directive',L+'namespace other { %s }\nnamespace acme { using namespace other; }\n'%d,M)
    # nested in the old root; inline namespace of the old root, of the destination
    add(kind+'-nested',L+'namespace legacy { namespace b { %s } }\n'%d,M)
    add(kind+'-dest-nested',L+'namespace acme { namespace b { %s } }\n'%d,M)
    add(kind+'-dest-inline',L+'namespace acme { inline namespace b { %s } }\n'%d,M)
    add(kind+'-old-inline',L.replace('namespace legacy {','namespace legacy { inline namespace b {').replace(' }\n',' } }\n'),M)
    # through a using-declaration: in the destination, at global scope
    add(kind+'-using-dest',L+'namespace acme { using legacy::w; }\n',M)
    add(kind+'-using-global',L+'using legacy::w;\n',M)
    # block scope: the other declaration in a read-only function of the destination
    add(kind+'-block-dest',L+'namespace acme { inline int bs() { extern int w(int); return 0; } }\n' if 0 else L+'extern "C" { namespace acme { inline int bs() { int w(int); return 0; } } }\n',M)
    # owned declarations elsewhere
    add(kind+'-owned-dest',L,M.replace('#include "dep/d.h"\n','#include "dep/d.h"\nnamespace acme { %s }\n'%d))
    add(kind+'-owned-global',L,M.replace('#include "dep/d.h"\n','#include "dep/d.h"\n%s\n'%d))
    # the other declaration comes after the use, in a second read-only header
    late='namespace acme { %s }\n'
    add(kind+'-late-dest',L,M.replace('int main()','#include "dep/e.h"\nint main()'),**{'dep/e.h':'#pragma once\nnamespace acme { %s }\n'%d})
    add(kind+'-late-global',L,M.replace('int main()','#include "dep/e.h"\nint main()'),**{'dep/e.h':'#pragma once\n%s\n'%d})
    # only another reader sees the other declaration; definition and use in an owned header
    own='#pragma once\n'+M.split('int main()')[0].replace('int g()','inline int g()')
    for w,o in(('dest','namespace acme { %s }\n'%d),('global',d+'\n')):
        add(kind+'-reader-'+w,L,'#include "own.h"\nint h();\nint main() { return legacy::g() + h(); }\n',**{'own.h':own,'dep/e.h':'#pragma once\n'+o,'b.cpp':'#include "dep/e.h"\n#include "own.h"\nint h() { return legacy::g(); }\n'})
        # the reader that sees both does not use it; the definition is in a header
        add(kind+'-reader2-'+w,'\n','#include "dep/l.h"\n#include "own.h"\nint h();\nint main() { return legacy::g() + h(); }\n',**{'dep/l.h':'#pragma once\n'+L,'own.h':own,'dep/e.h':'#pragma once\n'+o,'b.cpp':'#include "dep/e.h"\n#include "own.h"\nint h() { return legacy::g(); }\n'})
# a read-only use that stays in the old root, with the declaration in both
for w,o in(('dest','namespace acme { extern "C" constexpr int w(int); }\n'),('global','extern "C" constexpr int w(int);\n')):
    add('ro-use-'+w,'namespace legacy { extern "C" constexpr int w(int); }\n'+o+'namespace legacy { template <class T, int V = legacy::w(T{7})> int q(int) { return 1; } template <class T> int q(...) { return 2; } }\n',(CONST%DEFC).replace('return p<int>(0);','return p<int>(0) * 10 + q<int>(0);'))
# variables
for w,o in(('dest','namespace acme { extern "C" const int v; }\n'),('global','extern "C" const int v;\n'),('old-only','')):
    add('var-'+w,'namespace legacy { extern "C" const int v; }\n'+o,'''#include "dep/d.h"
namespace legacy { extern "C" const int v = 7; }
namespace legacy {
template <class T, int V = v + T{}> int p(int) { return 1; }
template <class T> int p(...) { return 2; }
int g() { return p<int>(0); }
}
int main() { return legacy::g(); }
''')

# argument-dependent lookup: w takes a class type; another overload is found through the argument
for w in('dest','global','old-only'):
    d='extern "C" constexpr int w(int);'
    o={'dest':'namespace acme { %s }\n'%d,'global':d+'\n','old-only':''}[w]
    add('adl-'+w,'namespace legacy { %s }\n'%d+o+'namespace lib { struct A { constexpr operator int() const { return 7; } }; constexpr int w(A) { return 40; } }\n','''#include "dep/d.h"
namespace legacy { extern "C" constexpr int w(int a) { return a; } }
namespace legacy { template <class T> constexpr int k(T t) { return w(t); } int g() { return k(lib::A()) + k(3); } }
int main() { return legacy::g(); }
''')
    # the class type itself moves, and its own overload with it
    add('adl-owned-'+w,'namespace legacy { %s }\n'%d+o,'''#include "dep/d.h"
namespace legacy { extern "C" constexpr int w(int a) { return a; } }
namespace legacy { struct A { constexpr operator int() const { return 7; } }; constexpr int w(A) { return 40; }
template <class T> constexpr int k(T t) { return w(t); } int g() { return k(A()) + k(3); } }
int main() { return legacy::g(); }
''')
for n in ('const-dest','const-global','body-dest','body-global','const-old-only','body-old-only','adl-dest','adl-global','adl-old-only','ro-use-dest','ro-use-global'):
    t='p' if n.startswith('const') or n.startswith('ro') else 'k'
    CASES['held-'+n]=dict(CASES[n],policy='stay legacy::%s\n'%t)
