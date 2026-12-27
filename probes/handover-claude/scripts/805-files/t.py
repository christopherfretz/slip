"""t.py OUT NAME=BIN...: the directive program under several binaries; cases own (info.h opens neu), ctl (without that line). C++17 and 23, g++-13 arguments."""
import json,os,subprocess as sp,sys,shutil
from concurrent.futures import ThreadPoolExecutor
S="$NOTES/799-files/directive"
T={f:open(f"{S}/{f}").read() for f in("dep.h","info.h","m.cpp")}
OUT=sys.argv[1]; B=dict(a.split('=',1) for a in sys.argv[2:]); STD=os.environ.get('STDS','17').split(','); KEEP=os.environ.get('KEEP')
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
L="namespace neu { class Ref; }\n"
C={"own":T["info.h"],"ctl":T["info.h"].replace(L,"")}
M={"eng":["--judged-control","--judge-rounds","40"],"lad":["--site-ladders","--judge-rounds","20"]}
def one(j):
    b,c,m,s=j; d=f"{OUT}/{b}-{c}-{m}-{s}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+"/dep"); os.makedirs(d+"/own")
    for p,t in(("dep/dep.h",T["dep.h"]),("own/info.h",C[c]),("own/m.cpp",T["m.cpp"])): open(d+"/"+p,"w").write(t)
    json.dump([{"directory":d,"file":d+"/own/m.cpp","arguments":["/usr/bin/g++-13",f"-std=c++{s}","-I"+d,"-c",d+"/own/m.cpp"]}],open(d+"/cdb.json","w"))
    r=sp.run(["nice",B[b],"migrate","run","--db","cdb.json","--from","old","--to","neu","--owned","own","--readonly","dep","--closed-world","--store","st","-j","2","--patch","p","--summary","q","--relative-to",d]+M[m],cwd=d,env=env,capture_output=True,text=True)
    open(d+"/out","w").write(r.stdout+r.stderr)
    q=json.load(open(d+"/q")) if os.path.exists(d+"/q") else {}
    p=open(d+"/p").read() if os.path.exists(d+"/p") else ""
    ok="-"
    if p:
        sp.run(["patch","-p0","-s","-i","p"],cwd=d); ok=sp.run(["g++-13",f"-std=c++{s}","-w","-I"+d,"-fsyntax-only",d+"/own/m.cpp"],capture_output=True).returncode==0
    return f"{b:10} {c} {m} {s} rc {r.returncode} {q.get('stop_reason')} after_ok {ok} | "+" ; ".join(l.strip() for l in p.split("\n") if l[:1] in "+-" and l[:3] not in("+++","---"))+("" if r.returncode in(0,) or p else " ERR "+r.stderr.strip()[-120:].replace("\n"," "))
J=[(b,c,m,s) for b in B for c in C for m in M for s in STD]
with ThreadPoolExecutor(5) as ex:
    for l in ex.map(one,J): print(l,flush=True)
