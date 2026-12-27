# attack.py <slip> <tag> <mode> [std...]: the original text names something else after the move, in many forms.
# The .def argument is a declaration's name once (so its qualified text is refuted) and a use in a function that moves.
import sys,itertools,os
EXE,TAG,MODE=sys.argv[1:4]; STDS=sys.argv[4:] or ['17','20','23']
src=open('$BUILD/tokdef/p.py').read()
sys.argv=['p.py',EXE,TAG]
pre,post=src.split("MODES=")
exec(pre.replace("exec(open('$BUILD/tokdef/cases.py').read()) if os.path.exists('$BUILD/tokdef/cases.py') else None",''))
exec("MODES="+post.split("with ThreadPoolExecutor")[0])
FN={ # what else the name can mean in the destination, or around it
'none':'',
'acme-int':'namespace acme { inline int f(int) { return 50; } }',
'acme-long':'namespace acme { inline int f(long) { return 50; } }',
'acme-default':'namespace acme { inline int f(int, int = 0) { return 50; } }',
'acme-template':'namespace acme { template <class T> int f(T) { return 50; } }',
'acme-inline':'namespace acme { inline namespace v1 { inline int f(int) { return 50; } } }',
'acme-using':'namespace other { inline int f(int) { return 50; } } namespace acme { using other::f; }',
'acme-udir':'namespace other { inline int f(int) { return 50; } } namespace acme { using namespace other; }',
'acme-object':'namespace acme { struct F { constexpr int operator()(int) const { return 50; } }; inline constexpr F f{}; }',
'global-int':'inline int f(int) { return 50; }',
'global-long':'inline int f(long) { return 50; }',
'acme-same':'namespace acme { inline int f(int) { return 7; } }',
}
USE={
'call':'inline int use() { return 0\n#define ITEM(X) + X(1)\n#include "items.def"\n; }',
'pointer':'inline int use() { int r = 0;\n#define ITEM(X) { int (*p)(int) = &X; r += p(1); }\n#include "items.def"\n return r; }',
'instance':'template <class T> int each(T t) { return 0\n#define ITEM(X) + X(int(sizeof(t) > 0))\n#include "items.def"\n; }\ninline int use() { return each(1); }',
'argument':'template <int (*P)(int)> int each() { return P(1); }\ninline int use() { return 0\n#define ITEM(X) + each<X>()\n#include "items.def"\n; }',
'member':'template <class T> struct Each { int m(T) { return 0\n#define ITEM(X) + X(1)\n#include "items.def"\n; } };\ninline int use() { return Each<int>().m(1); }',
'constexprif':'template <class T> int each(T) { if constexpr (sizeof(T) > 0) { return 0\n#define ITEM(X) + X(1)\n#include "items.def"\n; } return 1; }\ninline int use() { return each(1); }',
'nondependent':'template <class T> int each(T) { return 0\n#define ITEM(X) + X(1)\n#include "items.def"\n; }\ninline int use() { return each(1); }',
'lambda':'inline int use() { auto g = [] { return 0\n#define ITEM(X) + X(1)\n#include "items.def"\n; }; return g(); }',
'default':'inline int got(int a = 0\n#define ITEM(X) + X(1)\n#include "items.def"\n) { return a; }\ninline int use() { return got(); }',
'local':'inline int use() { struct L { int m() { return 0\n#define ITEM(X) + X(1)\n#include "items.def"\n; } }; return L().m(); }',
'uninstantiated':'template <class T> int each(T) { return 0\n#define ITEM(X) + X(1)\n#include "items.def"\n; }\ninline int use() { return 7; }',
}
H='#pragma once\n#include "dep.h"\nnamespace legacy { namespace in {\n#define ITEM(X) int X(int);\n#include "items.def"\n} }\n'
D='#ifndef ITEM\n#define ITEM(X)\n#endif\nITEM(f)\n#undef ITEM\n'
A='#include "items.h"\nnamespace legacy {\nusing namespace in;\n%s\nint shown() { return use(); }\n}\n'
B='#include "items.h"\nnamespace legacy { namespace in { int f(int) { return 7; } } int shown(); }\nint main() { return legacy::shown(); }\n'
K={f'{u}-{t}':{'dep/dep.h':'#pragma once\nnamespace legacy { namespace in { int f(int); } }\n'+FN[t]+'\n','own/items.def':D,'own/items.h':H,'own/a.cpp':A%USE[u],'own/m.cpp':B} for u in USE for t in FN}
import os as _o
FO=_o.environ.get('FORM'); TW=_o.environ.get('TWIN')
K={n:v for n,v in K.items() if (not FO or n.split('-')[0] in FO.split(',')) and (not TW or n.split('-',1)[1] in TW.split(','))}
N={}
with ThreadPoolExecutor(4) as ex:
    for l in ex.map(one,[(n,int(s),MODE) for n in K for s in STDS]):
        print(l,flush=True)
