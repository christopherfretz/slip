D='#pragma once\nnamespace legacy { extern "C" inline int cf(int x) { return x; } }\n'
H='#pragma once\nnamespace legacy { extern "C" int cf(int x); }\n'
DEF='extern "C" int cf(int x) { return x; }\n'
O='namespace legacy { int o() { return 1; } }\n'
I='#include "dep/d.h"\n'
R='extern "C" int cf(int);\n'
M='int main() { return legacy::cf(7); }\n'
F={
 'redecl-inline':{'dep/d.h':D,'a.cpp':I+R+M,'b.cpp':O},
 'redecl-decl':{'dep/d.h':H,'ext/c.cpp':DEF,'a.cpp':I+R+M,'b.cpp':O},
 'redecl-bare-call':{'dep/d.h':H,'ext/c.cpp':DEF,'a.cpp':I+R+'int main() { return cf(7); }\n','b.cpp':O},
 'redecl-mover':{'dep/d.h':H,'ext/c.cpp':DEF,'a.cpp':I+R+'namespace legacy { int m() { return 0; } }\nint main() { return legacy::cf(7) + legacy::m(); }\n','b.cpp':O},
 'def-in-a':{'dep/d.h':H,'a.cpp':I+DEF+M,'b.cpp':O},
 'def-no-header':{'dep/d.h':H,'a.cpp':I+M,'c.cpp':DEF,'b.cpp':O},
 'no-redecl':{'dep/d.h':H,'ext/c.cpp':DEF,'a.cpp':I+M,'b.cpp':O},
}
