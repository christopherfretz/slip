# the permanent cross-file programs of wp625_read_only_names.rs: name -> files (one declaration per line)
_g='int g() { return 5; }'
def P(dep,own,m,b,**x):
    f={'dep/dep.h':dep,'own.h':own,'m.cpp':m,'b.cpp':b}; f.update(x)
    out={}
    for k,v in f.items():
        v=v.strip().split('\n')
        head=['#pragma once'] if k.endswith('.h') else []
        out[k]='\n'.join(head+v)+'\n'
    return dict(files=out,stds=['20','23'])
USING='''namespace other { inline int f(long) { return 1; } }
namespace legacy { using other::f; }'''
OWN='''#include "dep/dep.h"
namespace legacy {
int o();
inline int f(int) { return 2; }
}'''
MAIN='''#include "own.h"
#define F() legacy::f
int main() { return F()(1) * 10 + legacy::o(); }'''
B='''#include "own.h"
namespace legacy {
using other::f;
int o() { return f(1L); }
}'''
NS='''namespace third { inline int k(int) { return 7; } }
namespace fourth { inline int k(int) { return 8; } }'''
PERM={
 'using':P(USING,OWN,MAIN,B),
 'using-header':P(USING,OWN,MAIN,'#include "b.h"\nnamespace legacy { int o() { return f(1L); } }',**{'b.h':'#include "own.h"\nnamespace legacy { using other::f; }'}),
 'using-more':P(USING,OWN,MAIN,'#include "own.h"\nnamespace other { inline int f(double) { return 3; } }\nnamespace legacy {\nusing other::f;\nint o() { return f(1.5) + f(1L); }\n}'),
 'using-other':P(USING,'namespace legacy {\nint o();\ninline int f(int) { return 2; }\n}','#include "dep/dep.h"\n'+MAIN,'#include "own.h"\nnamespace fifth { inline int f(long) { return 6; } }\nnamespace legacy {\nusing fifth::f;\nint o() { return f(1L); }\n}'),
 'using-defined':P('namespace other { int f(long); }\nnamespace legacy { using other::f; }',OWN,MAIN.replace('F()(1)','(F()(1) + F()(1L))'),'#include "own.h"\nnamespace other { int f(long) { return 1; } }\nnamespace legacy {\nusing other::f;\nint o() { return f(1L); }\n}'),
 'using-nested':P('namespace legacy::in { int f(long); }\nnamespace legacy { using in::f; }',OWN,MAIN.replace('F()(1)','(F()(1) + F()(1L))'),'#include "own.h"\nnamespace legacy::in { int f(long) { return 1; } }\nnamespace legacy {\nusing in::f;\nint o() { return f(1L); }\n}'),
 'using-specialized':P('namespace other {\ntemplate <class T> int f(T);\ntemplate <> int f(long);\n}\nnamespace legacy { using other::f; }',OWN,MAIN.replace('F()(1)','(F()(1) + F()(1L))'),'#include "own.h"\nnamespace other { template <> int f(long) { return 1; } }\nnamespace legacy {\nusing other::f;\nint o() { return f(1L); }\n}'),
 'enumerator':P('namespace third { enum class E { a = 7 }; }\nnamespace legacy { using third::E::a; }','#include "dep/dep.h"\nnamespace legacy {\nint o();\nusing enum third::E;\n}','#include "own.h"\n#define A() legacy::a\nint main() { return static_cast<int>(A()) * 10 + legacy::o(); }','#include "own.h"\nnamespace legacy {\nusing third::E::a;\nint o() { return static_cast<int>(a); }\n}'),
 'function':P('namespace legacy { int f(long); }',OWN,MAIN.replace('F()(1)','(F()(1) + F()(1L))'),'#include "own.h"\nnamespace legacy { int f(long) { return 1; } }\nnamespace legacy { int o() { return f(1L); } }'),
 'variable':P('namespace legacy { extern int v; }\n#define V() v','#include "dep/dep.h"\nnamespace legacy { int o(); }','#include "own.h"\nnamespace legacy { int h() { return V(); } }\nint main() { return legacy::h() * 10 + legacy::o(); }','#include "own.h"\nnamespace legacy { int v = 4; }\nnamespace legacy { int o() { return v; } }'),
 'class':P('namespace legacy { struct S; }\n#define S_() S','#include "dep/dep.h"\nnamespace legacy {\nint take(S*);\nS* make();\n}','#include "own.h"\nnamespace legacy {\nint h() {\nS_()* s = make();\nreturn take(s);\n}\n}\nint main() { return legacy::h(); }','#include "own.h"\nnamespace legacy { struct S { int v; }; }\nnamespace legacy { int take(S* s) { return s->v; } }\nnamespace legacy {\nS* make() {\nstatic S s{4};\nreturn &s;\n}\n}'),
 'specialization':P('namespace legacy {\ntemplate <class T> int f(T);\ntemplate <> int f(long);\n}',OWN,MAIN.replace('F()(1)','(F()(1) + F()(1L))'),'#include "own.h"\nnamespace legacy { template <> int f(long) { return 1; } }\nnamespace legacy { int o() { return f(1L); } }'),
}
for how,ref,mac in (('macro','K()(1)','\n#define K() n::k'),('comment','n/*c*/::k(1)','')):
    for which,ns in (('same','third'),('other','fourth')):
        PERM[f'alias-{how}-{which}']=P('#include "ns.h"\nnamespace legacy { namespace n = third; }'+mac,'namespace legacy { int o(); }','#include "dep/dep.h"\n#include "own.h"\nnamespace legacy { int h() { return '+ref+'; } }\nint main() { return legacy::h() * 10 + legacy::o(); }','#include "dep/ns.h"\n#include "own.h"\nnamespace legacy {\nnamespace n = '+ns+';\nint o() { return n::k(1); }\n}',**{'dep/ns.h':NS})
def C(kind,own_def):
    d='namespace legacy { extern "C" '+kind+'int f(long) { return 1; } }'
    dep='namespace legacy { extern "C" '+(kind if 'constexpr' in kind else '')+'int f(long); }'
    m=MAIN.replace('F()(1)','(F()(1) + F()(1L))'); o='namespace legacy { int o() { return f(1L); } }'
    if own_def=='b': return P(dep,OWN,m,'#include "own.h"\n'+d+'\n'+o)
    return P(dep,OWN,'#include "def.h"\n'+m,'#include "def.h"\n#include "own.h"\n'+o,**{'def.h':'#include "dep/dep.h"\n'+d})
PERM['c-function']=C('','b'); PERM['c-inline']=C('inline ','h'); PERM['c-constexpr']=C('constexpr ','h')
PERM['c-variable']=P('namespace legacy { extern "C" int v; }\n#define V() v','#include "dep/dep.h"\nnamespace legacy { int o(); }','#include "own.h"\nnamespace legacy { int h() { return V(); } }\nint main() { return legacy::h() * 10 + legacy::o(); }','#include "own.h"\nnamespace legacy { int v = 4; }\nnamespace legacy { int o() { return v; } }')
