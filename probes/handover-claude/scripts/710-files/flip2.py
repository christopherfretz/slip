#!/usr/bin/env python3
"""flip2.py MUTANT WORK STD [names]: the run REWRITES an owned macro body and a read-only header's group turns on it.
cond: how the group reads the macro; payload: what the group changes. Only the mutant (checks lifted, --closed-world). Prints whether the macro body
was rewritten and, by clang's own -E, whether the group flips in the published image."""
import json,os,pathlib,shutil,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
MUT,W,STD=sys.argv[1],pathlib.Path(sys.argv[2]),sys.argv[3]; shutil.rmtree(W,ignore_errors=True); W.mkdir(parents=True)
only=sys.argv[4].split(",") if len(sys.argv)>4 else None
def sh(a,cwd,**e): return subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,env={**os.environ,"SLIP_HARNESS":"1",**e})
H="#define DEP_P2(a,b,...) b\n#define DEP_P(...) DEP_P2(__VA_ARGS__)\n#ifndef OWN_CALL\n#define OWN_CALL none::none\n#endif\n#define %s ~,1,\n"
T="#if DEP_P(OWN_CALL,0,0)\n"; U="#undef %s\n"
# cond: (head, open of the group, extra files); after = the group is skipped before the run and entered after it
C={"after":(H%"acme"+T+U%"acme","#endif\n#undef acme\n",{}),
   "before":(H%"legacy"+T+U%"legacy","#endif\n#undef legacy\n",{}),
   "else":(H%"legacy"+T+"#else\n"+U%"legacy","#endif\n#undef legacy\n",{}),
   "elif":(H%"acme"+"#if 0\n#elif DEP_P(OWN_CALL,0,0)\n"+U%"acme","#endif\n#undef acme\n",{}),
   "has-include":("#ifndef OWN_CALL\n#define OWN_CALL none::none\n#endif\n#define DEP_H <OWN_CALL>\n#if __has_include(DEP_H)\n","#endif\n",{"lib/::acme::moved":"#pragma once\n"}),
   "computed":None}
P={"literal":"#undef DEP_K\n#define DEP_K 90\n",
   "overload":"namespace acme { inline int moved(short) { return 70; } template <class T> int moved(T) { return 71; } }\n",
   "overload-old":"namespace legacy { inline int moved(long) { return 72; } }\n",
   "pack":"#pragma pack(1)\n",
   "line":"#line 90\n",
   "counter":"enum { used = __COUNTER__ };\n",
   "flag":"#define DEP_FAST 1\n",
   "default-arg":"namespace dep { int z(int = 9); }\n",
   "using":"namespace dep { inline int k() { return 60; } }\nusing dep::k;\n",
   "specialize":"template <> struct dep::V<int> { static constexpr int v = 50; };\n"}
def dep(cond,pay):
    body=P[pay]; mid=lambda g:"#pragma once\nint k();\n#define DEP_K 1\nnamespace dep { template <class T> struct V { static constexpr int v = 2; }; }\n"+g+"namespace dep { inline int z(long) { return DEP_K + __LINE__ % 40; } struct S { char a; int b; }; }\n"
    if cond=="computed": return mid("#ifndef OWN_CALL\n#define OWN_CALL none::none\n#endif\n#define DEP_H <OWN_CALL>\n#include DEP_H\n"),{"lib/legacy::moved":"","lib/::acme::moved":body,"lib/none::none":""}
    h,e,x=C[cond]; return mid(h+body+e),x
B='#include "own.h"\n%s\n#include "../lib/dep.h"\nint k() { return 4; }\n#ifdef DEP_FAST\n#define PICKED 30\n#else\n#define PICKED 0\n#endif\nint other() { return %s + dep::z(0L) + (int)sizeof(dep::S) + (__COUNTER__) + PICKED + dep::V<int>::v; }\n'
F={"opener":("","legacy::moved(1)"),"object":("#define OWN_CALL legacy::moved","OWN_CALL(1)"),"function":("#define OWN_CALL2(x) legacy::moved(x)\n#define OWN_CALL OWN_CALL2(1)","OWN_CALL")}
F["split"]=F["object"]
def value(r,units):
    o=[]
    for cc in ("clang++-19","g++-13"):
        c=sh([cc,"-w","-std="+STD,"-I","lib","-o","x",*units],r); o.append(str(sh([r/"x"],r).returncode) if c.returncode==0 else "does not build")
    return "/".join(o)
def pre(r): return next(l for l in sh(["clang++-19","-w","-std="+STD,"-I","lib","-E","-P","s/c.cpp" if (r/"s/c.cpp").exists() else "s/b.cpp"],r).stdout.splitlines() if "int z(long)" in l) if 0 else "\n".join(l for l in sh(["clang++-19","-w","-std="+STD,"-I","lib","-E","-P","s/c.cpp" if (r/"s/c.cpp").exists() else "s/b.cpp"],r).stdout.replace("legacy","N").replace("acme","N").splitlines())
M={"engine":("--judged-control","--judge-rounds","40"),"ordinary":(),"ladders":("--site-ladders","--judge-rounds","10")}
def one(a):
    form,cond,pay,lib=a; d,u=F[form]; r=W/f"{form}-{cond}-{pay}-{'lib' if lib else 'nolib'}"; dh,x=dep(cond,pay)
    fs={"s/own.h":"#pragma once\n"+("#define OWN_CALL legacy\nnamespace OWN_CALL {" if form=="opener" else "namespace legacy {")+" inline int moved(int v) { return v + 3; } }\n","s/b.cpp":B%(d,u),"s/m.cpp":'#include "own.h"\nint other();\n'+("int u();\n" if lib else "")+"int main() { return legacy::moved(0) + other()"+(" + u()" if lib else "")+"; }\n","lib/dep.h":dh,**x}
    if form=="split":
        fs["s/mac.h"]="#pragma once\n#define OWN_CALL legacy::moved\n"; fs["s/c.cpp"]=B.replace("int other()","int third()").replace("int k() { return 4; }","")%('#include "mac.h"',"legacy::moved(1)")
        fs["s/b.cpp"]='#include "own.h"\n#include "mac.h"\nint k() { return 4; }\nint third();\nint other() { return OWN_CALL(1) + third(); }\n'
    if lib: fs["lib/dep.cpp"]='#include "dep.h"\nint u() { return (int)dep::z(0L); }\n'
    for p,t in fs.items(): q=r/p; q.parent.mkdir(parents=True,exist_ok=True); q.write_text(t)
    us=["s/m.cpp","s/b.cpp"]+(["s/c.cpp"] if form=="split" else [])+(["lib/dep.cpp"] if lib else [])
    (r/"cdb.json").write_text(json.dumps([{"directory":str(r),"file":str(r/p),"arguments":["clang++-19","-std="+STD,"-I"+str(r/"lib"),"-c",str(r/p)]} for p in us]))
    before=value(r,us); out=[]
    for m,modes in M.items():
        p=sh([MUT,"migrate","run","--from","legacy","--to","acme","-j","1",*modes,"--closed-world","--db","cdb.json","--owned",r/"s","--readonly",r/"lib","--store","st-"+m,"--summary",m+".json","--patch",m+".patch","--vfs",m+".vfs","--relative-to",r/"s"],r,SLIP_LIFT="macro,inc")
        (r/(m+".txt")).write_text(p.stdout+p.stderr); s=json.loads((r/(m+".json")).read_text()) if (r/(m+".json")).exists() else {}
        pt=(r/(m+".patch")).read_text() if (r/(m+".patch")).exists() else ""; after="nothing published"; flips="-"
        if pt.strip():
            q=r/("p-"+m); shutil.copytree(r/"s",q/"s"); shutil.copytree(r/"lib",q/"lib")
            for dd in json.loads((r/(m+".vfs")).read_text())["roots"]:
                for f in dd["contents"]: shutil.copyfile(f["external-contents"],q/pathlib.Path(dd["name"]).relative_to(r)/f["name"])
            after=value(q,us); flips="see value"
        why=(s.get("rounds") or [{}])[-1]; why=(why.get("attempted") or {}).get("pinned_by_class") or (why.get("site_ladders") or {}).get("no_candidate_by_class") or {}
        body=any(l.startswith("+#define OWN_CALL") and "acme" in l for l in pt.splitlines())
        out.append(f"{STD} | {form} | {cond} | {pay} | {'library unit in the run' if lib else 'no library unit'} | {m} | {before} -> {after} | {s.get('stop_reason') or 'exit '+str(p.returncode)+' '+p.stderr[-200:].strip()} | body rewritten {body} | not rewritten because {sorted(k for k in why if k!='unedited')} | group flips {flips} | {'WRONG' if after not in ('nothing published',before) else ''}")
    return out
todo=[(f,c,p,l) for f in F for c in C for p in P for l in (False,True) if (not only or p in only or c in only) and (f in ("object","split") or (p in ("literal","overload") and c in ("after","before")))]
with ThreadPoolExecutor(2) as ex:
    for o in ex.map(one,todo): print("\n".join(o),flush=True)
