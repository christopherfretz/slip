import sys
import run as Rn
from split import DEP,I,HAS
K='#pragma once\n#include "i.h"\nnamespace legacy { namespace md {\ntemplate <class X> inline std::enable_if_t<detail::Info<X>::value == 4, int> kas(int m) { static int n = 0; return n += m; }\n} }\nint other();\n'
B='#include "k.h"\nint other() { return legacy::md::kas<int>(5); }\n'
M='#include "has.h"\n#include "k.h"\nint main() { other(); return legacy::md::has<int>(3) + legacy::md::kas<int>(2) + legacy::md::apart(); }\n'
for tb in sys.argv[1].split(','):
    t,b=tb.split('='); Rn.BIN=b; Rn.env['X757']=''
    Rn.run('Q-'+t,{'i.h':I%'','has.h':HAS%'1','k.h':K,'b.cpp':B,'m.cpp':M},{'dep.h':DEP},policy='stay legacy::md::has\n',stds=('c++17','c++20','c++23'),modes=sys.argv[2].split(','),show=())
