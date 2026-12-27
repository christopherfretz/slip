import os,json,sys
root,ownflags=sys.argv[1],sys.argv[2:]
F={"dep/lib.h":'#pragma once\nnamespace legacy { inline int g(...) { return 40; } }\n#if LIB_OWN\n#include "../b.h"\nnamespace legacy { inline int lib() { return g(1) - 2; } }\n#else\nnamespace legacy { inline int lib() { return 5; } }\n#endif\n',
"a.h":"#pragma once\nnamespace legacy { int f(); }\n","a.cpp":'#include "a.h"\nnamespace legacy { int f() { return 0; } }\n',
"b.h":"#pragma once\nnamespace legacy { int g(int); }\n","b.cpp":'#include "b.h"\nnamespace legacy { int g(int) { return 7; } }\n',
"t.cpp":'#include "dep/lib.h"\nnamespace legacy { static int q() { return lib(); } }\nint t() { return legacy::q(); }\n',
"m.cpp":'#include "b.h"\nint t();\nint main() { return legacy::g(1) + t(); }\n'}
own=root+"/own"
for k,v in F.items():
    p=own+"/"+k; os.makedirs(os.path.dirname(p),exist_ok=True); open(p,"w").write(v)
db=[]
for c in ["a.cpp","b.cpp","t.cpp","m.cpp"]:
    for fl in (ownflags or ["0"]):
        if c!="t.cpp" and fl!=(ownflags or ["0"])[0]: continue
        db.append({"directory":own,"file":own+"/"+c,"arguments":["/usr/bin/clang++-19","-std=c++20","-DLIB_OWN="+fl,"-c",own+"/"+c,"-o",own+"/"+c+fl+".o"]})
json.dump(db,open(root+"/cdb.json","w"))
