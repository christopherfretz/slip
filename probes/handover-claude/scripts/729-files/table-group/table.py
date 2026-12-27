# As run.py, but the opening also holds a class outside the table (Other) and forward-declares one defined in a second header (Far); Text really stays.
import sys,pathlib
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent)); import run
run.W=pathlib.Path('/tmp/table-group'); run.W.mkdir(exist_ok=True); run.SLIP=sys.argv[1]
DEP='#pragma once\nnamespace legacy {\nclass Text;\nclass Seed { friend class Text; };\n}\n'
H='''#pragma once
#include "../dep/dep.h"
namespace legacy {
class Far;
#define HANDLE(CLASS) class CLASS;
#include "table.def"
#undef HANDLE
class Node { public: int n = 3; };
class Leaf : public Node { public: int l = 2; };
class Text { public: int get() const { return 2; } };
class Other { public: int o = 1; };
int use(const Far &);
}
'''
FAR='#pragma once\n#include "op.h"\nnamespace legacy {\nclass Far { public: int f = 4; };\ninline int use(const Far &x) { return x.f; }\n}\n'
M='#include "far.h"\n#include <cstdio>\nint main() {\n  int r = legacy::Text().get() + legacy::Node().n + legacy::Leaf().l + legacy::Other().o + legacy::use(legacy::Far());\n  std::printf("%d\\n", r);\n  return r;\n}\n'
P={'dep/dep.h':DEP,'own/table.def':'HANDLE(Node)\nHANDLE(Leaf)\nHANDLE(Text)\n','own/op.h':H,'own/far.h':FAR,'own/main.cpp':M}
S={'SLIP_TA_STAY_FIRST':'1','SLIP_T_REFUSE':'1'}
run.case('stay first',P,S)
if len(sys.argv)>2: run.case('stay first, named movers only',P,dict(S,SLIP_T_LOCAL='1'))
run.case('without stay first',P,{'SLIP_T_REFUSE':'1'})
