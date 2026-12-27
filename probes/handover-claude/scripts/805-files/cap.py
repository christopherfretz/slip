"""cap.py OUT BIN: the shape the resident rule was written for: an owned or read-only destination function competes with a moved or kept one through the added directive."""
import json,os,subprocess as sp,sys,shutil
OUT,BIN=sys.argv[1:3]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
MAIN='int use(){ return g(0); }\nint main(){ return use(); }\n'
R="namespace neu { inline int g(int) { return 7; } }\n"
P={"moves":(R,"","namespace old { inline int g(long) { return 1; } }\n","using namespace old;\n"),
"stays":(R,"namespace old { inline int g(long) { return 1; } }\n","namespace old { inline int other() { return 0; } }\n","using namespace old;\n"),
"block":(R,"","namespace old { inline int g(long) { return 1; } namespace info { extern const int t[2]; enum { first = 1 }; } }\n","using namespace old;\nint h() { using namespace info; return first + g(0); }\n")}
for n,(res,dep,own,top) in P.items():
  for where in("owned","dep"):
    d=f"{OUT}/{n}-{where}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+"/dep"); os.makedirs(d+"/own")
    dh=dep+(res if where=="dep" else ""); oh=(res if where=="owned" else "")+own
    open(d+"/dep/dep.h","w").write("#pragma once\n"+dh); open(d+"/own/info.h","w").write('#pragma once\n#include "dep/dep.h"\n'+oh); open(d+"/own/m.cpp","w").write('#include "info.h"\n'+top+MAIN)
    c=lambda x: (sp.run(["g++-13","-std=c++17","-I"+d,d+"/own/m.cpp","-o",d+"/"+x],capture_output=True).returncode==0 and sp.run([d+"/"+x]).returncode)
    a=c("a"); json.dump([{"directory":d,"file":d+"/own/m.cpp","arguments":["/usr/bin/g++-13","-std=c++17","-I"+d,"-c",d+"/own/m.cpp"]}],open(d+"/cdb.json","w"))
    r=sp.run([BIN,"migrate","run","--db","cdb.json","--from","old","--to","neu","--owned","own","--readonly","dep","--closed-world","--store","st","-j","2","--patch","p","--summary","q","--relative-to",d,"--judged-control","--judge-rounds","40"],cwd=d,env=env,capture_output=True,text=True)
    q=json.load(open(d+"/q")); p=open(d+"/p").read() if os.path.exists(d+"/p") else ""
    if p: sp.run(["patch","-p0","-s","-i","p"],cwd=d)
    b=c("b"); print(f"{n}-{where:6} value before {a} after {b} {'SAME' if a==b and a is not False else 'DIFFERENT'} moved {q['rounds'][-1]['movers']} | "+" ; ".join(l for l in p.split(chr(10)) if l[:1]=='+' and l[:3]!='+++'))
