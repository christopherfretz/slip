"""v.py OUT BIN: which part of the owned opening matters. Engine, C++17."""
import json,os,subprocess as sp,sys,shutil
from concurrent.futures import ThreadPoolExecutor
OUT,BIN=sys.argv[1:3]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
DEP="#pragma once\nnamespace neu { struct Taken { int v = 1; }; }\n"
OLD="namespace old {\nnamespace info {\nextern const int table[2];\nenum { first = 1 };\n}\n}\n"
M='#include "info.h"\nusing namespace neu;\nusing namespace old;\nint f() {\n  using namespace info;\n  return first + table[0];\n}\n'
I='#pragma once\n#include "dep/dep.h"\n'
V={
 "ctl":(DEP,I+OLD,M),
 "own":(DEP,I+"namespace neu { class Ref; }\n"+OLD,M),
 "own-empty":(DEP,I+"namespace neu { }\n"+OLD,M),
 "own-after":(DEP,I+OLD+"namespace neu { class Ref; }\n",M),
 "own-in-m":(DEP,I+OLD,M.replace('"\n','"\nnamespace neu { class Ref; }\n',1)),
 "own-def":(DEP,I+"namespace neu { struct Ref {}; }\n"+OLD,M),
 "dep-two":(DEP+"namespace neu { class Ref; }\n",I+OLD,M),
 "only-own":("#pragma once\n",I+"namespace neu { class Ref; }\n"+OLD,M),
 "none":("#pragma once\n",I+OLD,M.replace("using namespace neu;\n","")),
 "own-nousing":(DEP,I+"namespace neu { class Ref; }\n"+OLD,M.replace("using namespace neu;\n","")),
 "own-oldinfo":(DEP,I+"namespace neu { class Ref; }\n"+OLD,M.replace("using namespace info;","using namespace old::info;")),
 "ctl-oldinfo":(DEP,I+OLD,M.replace("using namespace info;","using namespace old::info;")),
 "own-reopen-info":(DEP,I+"namespace neu { class Ref; }\n"+OLD,M.replace("using namespace neu;\n","").replace("using namespace old;\n","").replace("int f","namespace old { int f").rstrip()+" }\n"),
}
def one(n):
    d=f"{OUT}/{n}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+"/dep"); os.makedirs(d+"/own")
    for p,t in zip(("dep/dep.h","own/info.h","own/m.cpp"),V[n]): open(d+"/"+p,"w").write(t)
    json.dump([{"directory":d,"file":d+"/own/m.cpp","arguments":["/usr/bin/g++-13","-std=c++17","-I"+d,"-c",d+"/own/m.cpp"]}],open(d+"/cdb.json","w"))
    g=sp.run(["g++-13","-std=c++17","-I"+d,"-fsyntax-only",d+"/own/m.cpp"],capture_output=True).returncode
    r=sp.run([BIN,"migrate","run","--db","cdb.json","--from","old","--to","neu","--owned","own","--readonly","dep","--closed-world","--store","st","-j","2","--patch","p","--summary","q","--relative-to",d,"--judged-control","--judge-rounds","40"],cwd=d,env=env,capture_output=True,text=True)
    open(d+"/out","w").write(r.stdout+r.stderr); p=open(d+"/p").read() if os.path.exists(d+"/p") else ""
    q=json.load(open(d+"/q")) if os.path.exists(d+"/q") else {}
    why=[l for l in (r.stdout+r.stderr).split("\n") if "first rejected" in l]
    return f"{n:16} input {'ok' if g==0 else 'BAD'} {q.get('stop_reason')} moved {q.get('rounds',[{}])[-1].get('movers')} | "+" ; ".join(l.strip() for l in p.split("\n") if l[:2] in("+u","+ ") or 'using' in l and l[:1]=='+')+" "+(why[0].split(": ",1)[1] if why else "")
with ThreadPoolExecutor(5) as ex:
    for l in ex.map(one,V): print(l,flush=True)
