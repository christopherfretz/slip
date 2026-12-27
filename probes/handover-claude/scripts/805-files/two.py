"""two.py OUT BIN: a.cpp reads only the owned forward declaration, m.cpp may read the dependency's definition too."""
import json,os,subprocess as sp,sys,shutil
OUT,BIN=sys.argv[1:3]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
DEP="#pragma once\nnamespace neu { struct Taken { int v = 1; }; class Ref { }; }\n"; F="#pragma once\nnamespace neu { class Ref; }\n"
OLD="namespace old { namespace info { extern const int table[2]; enum { first = 1 }; } }\n"
M='#include "info.h"\nusing namespace neu;\nusing namespace old;\nint f() {\n  using namespace info;\n  return first + table[0];\n}\n'
P={"one-unit":(M,None),"a-reads-fwd-only":(M,'#include "fwd.h"\nint a(neu::Ref*) { return 0; }\n'),"a-reads-both":(M,'#include "fwd.h"\n#include "dep/dep.h"\nint a(neu::Ref*) { return 0; }\n')}
for n,(m,a) in P.items():
    d=f"{OUT}/{n}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+"/dep"); os.makedirs(d+"/own")
    fs={"dep/dep.h":DEP,"own/fwd.h":F,"own/info.h":'#pragma once\n#include "fwd.h"\n#include "dep/dep.h"\n'+OLD,"own/m.cpp":m}
    if a: fs["own/a.cpp"]=a
    for p,t in fs.items(): open(d+"/"+p,"w").write(t)
    json.dump([{"directory":d,"file":d+"/"+u,"arguments":["/usr/bin/g++-13","-std=c++17","-I"+d,"-c",d+"/"+u]} for u in fs if u.endswith("cpp")],open(d+"/cdb.json","w"))
    r=sp.run([BIN,"migrate","run","--db","cdb.json","--from","old","--to","neu","--owned","own","--readonly","dep","--closed-world","--store","st","-j","2","--patch","p","--summary","q","--relative-to",d,"--judged-control","--judge-rounds","40"],cwd=d,env=env,capture_output=True,text=True)
    q=json.load(open(d+"/q")); w=[l.split(": ",1)[1] for l in (r.stdout+r.stderr).split("\n") if "first rejected" in l]; print(n,q["stop_reason"],"moved",q["rounds"][-1]["movers"],w)
