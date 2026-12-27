"""far.py OUT BIN: the resident in a second, unrelated owned unit that never meets m.cpp."""
import json,os,subprocess as sp,sys,shutil
OUT,BIN=sys.argv[1:3]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
S="$NOTES/799-files/directive"
T={f:open(f"{S}/{f}").read() for f in("dep.h","info.h","m.cpp")}; T["info.h"]=T["info.h"].replace("namespace neu { class Ref; }\n","")
for n,o in(("far-none","int z;\n"),("far-class","namespace neu { class Ref; }\n"),("far-static","namespace neu { static int q; }\n"),("far-sub","namespace neu { namespace sub { int q; } }\n")):
    d=f"{OUT}/{n}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+"/dep"); os.makedirs(d+"/own")
    for p,t in(("dep/dep.h",T["dep.h"]),("own/info.h",T["info.h"]),("own/m.cpp",T["m.cpp"]),("own/z.cpp",o)): open(d+"/"+p,"w").write(t)
    json.dump([{"directory":d,"file":f"{d}/own/{u}","arguments":["/usr/bin/g++-13","-std=c++17","-I"+d,"-c",f"{d}/own/{u}"]} for u in("m.cpp","z.cpp")],open(d+"/cdb.json","w"))
    r=sp.run([BIN,"migrate","run","--db","cdb.json","--from","old","--to","neu","--owned","own","--readonly","dep","--closed-world","--store","st","-j","2","--patch","p","--summary","q","--relative-to",d,"--judged-control","--judge-rounds","40"],cwd=d,env=env,capture_output=True,text=True)
    q=json.load(open(d+"/q")); w=[l.split(": ",1)[1] for l in (r.stdout+r.stderr).split("\n") if "first rejected" in l]
    print(n,q["stop_reason"],"moved",q["rounds"][-1]["movers"],w)
