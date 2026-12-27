#!/usr/bin/env python3
"""family.py SLIP MUTANT WORK STD: every form that holds a reader back for what ANOTHER build of a read-only header could do.
lib = the library's own unit: 'outside' the database, 'in' it and in the run, 'unselected' in it but not in the run (--only).
real = the library's build reads own.h; harmless = the hidden thing is <cstddef>. Values of the program linked with the library: clang 19/g++ 13."""
import json,os,re,pathlib,shutil,subprocess,sys
BASE,MUT,W,STD=sys.argv[1],sys.argv[2],pathlib.Path(sys.argv[3]),sys.argv[4]; shutil.rmtree(W,ignore_errors=True); W.mkdir(parents=True)
only=sys.argv[5] if len(sys.argv)>5 else ""
def sh(a,cwd,**e): return subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,env={**os.environ,"SLIP_HARNESS":"1",**e})
OWN="#pragma once\n%snamespace legacy { int size(int v); }\n"
OWNC='#include "own.h"\nint legacy::size(int v) { return v + 3; }\n'
MAIN='%s#include "../lib/dep.h"\nint main() { return dep::call() + legacy::size(0); }\n'
DEP='#pragma once\n%s\nnamespace dep { int call(); }\n'
DEPC='#include "dep.h"\nnamespace legacy { inline int size(long v) { return v + 40; } }\nint dep::call() { return legacy::size(1); }\n'
O='#include "own.h"\n'; X="<own.h>"
# name -> (text before own.h's namespace, m.cpp before dep.h, dep.h body with @ for the hidden header, more files)
F={
 "flag: group skipped, an owned macro is defined":("",O+"#define OWN_FLAG 1\n","#ifndef OWN_FLAG\n#include @\n#endif",{}),
 "undef: group skipped, owned code undefined the library's macro":("",O+'#include "../lib/cfg.h"\n#undef DEP_FULL\n',"#include \"cfg.h\"\n#if DEP_FULL\n#include @\n#endif",{"lib/cfg.h":"#pragma once\n#define DEP_FULL 1\n"}),
 "push: the macro is pushed and popped":("",O+"#define DEP_LIGHT 1\n","#pragma push_macro(\"DEP_LIGHT\")\n#pragma pop_macro(\"DEP_LIGHT\")\n#if !DEP_LIGHT\n#include @\n#endif",{}),
 "counter: the condition reads __COUNTER__":("",O+"enum { used = __COUNTER__ };\n","#if __COUNTER__ == 0\n#include @\n#endif",{}),
 "computed: #include MACRO":("",O+'#define DEP_CFG "small.h"\n','#ifndef DEP_CFG\n#define DEP_CFG "full.h"\n#endif\n#include DEP_CFG',{"lib/small.h":"","lib/full.h":"#include @\n"}),
 "guard: owned code defined the header's guard":("",O+"#define DEP_G_H\n",'#include "g.h"',{"lib/g.h":"#ifndef DEP_G_H\n#define DEP_G_H\n#include @\n#endif\n"}),
 "once: entered first under an owned macro":("",O+"#define OWN_FLAG 1\n",'#define PASS 1\n#if OWN_FLAG\n#include "o.h"\n#endif\n#undef PASS\n#define PASS 2\n#include "o.h"',{"lib/o.h":"#pragma once\n#if PASS == 2\n#include @\n#endif\n"}),
 "tainted: owned header the library reads skips an #include":("#ifdef OWN_EXTRA\n#include @\n#endif\n",'#include "own2.h"\n#include "own.h"\n',"#include <own.h>",{"s/own2.h":"#pragma once\nnamespace legacy { int size(int v); }\n"}),
}
LF={"undef":[],"tainted":["-DOWN_EXTRA"]}
def value(r,lf):
    o=[]
    for cc in ("clang++-19","g++-13"):
        ob=[]
        for x in ("s/m.cpp","s/own.cpp","lib/dep.cpp"):
            y=r/(pathlib.Path(x).name+".o"); c=sh([cc,"-w","-std="+STD,f"-I{r}/s",*(lf if "dep" in x else []),"-c","-o",y,r/x],r); ob.append(y)
            if c.returncode: return "does not build"
        if sh([cc,"-o",r/"x",*ob],r).returncode: return "does not link"
        o.append(str(sh([r/"x"],r).returncode))
    return "/".join(o)
M={"engine":("--judged-control","--judge-rounds","40"),"ordinary":(),"ladders":("--site-ladders","--judge-rounds","10")}
for n,(pre,mb,dep,more) in F.items():
    k=n.split(":")[0]; lf=LF.get(k,[])
    if only and k not in only.split(","): continue
    for kind,h in (("real",X),("harmless","<cstddef>")):
        if k=="tainted": h={"real":"<own2.h>","harmless":"<cstddef>"}[kind]
        for lib in ("outside","in","unselected"):
            if kind=="harmless" and lib!="outside": continue
            r=W/f"{k}-{kind}-{lib}"; tx=lambda s:s.replace("@",h)
            fs={"s/own.h":OWN%tx(pre),"s/own.cpp":OWNC,"s/m.cpp":MAIN%tx(mb),"lib/dep.h":tx(DEP%dep),"lib/dep.cpp":DEPC,**{p:tx(t) for p,t in more.items()}}
            if k=="tainted": fs["s/own.h"]="#pragma once\n"+tx(pre)+"namespace legacy { struct Tag {}; }\n"; fs["s/own.cpp"]='#include "own2.h"\n#include "own.h"\nint legacy::size(int v) { return v + 3; }\n'
            for p,t in fs.items(): q=r/p; q.parent.mkdir(parents=True,exist_ok=True); q.write_text(t)
            us=[("s/m.cpp",[]),("s/own.cpp",[])]+([("lib/dep.cpp",lf)] if lib!="outside" else [])
            (r/"cdb.json").write_text(json.dumps([{"directory":str(r),"file":str(r/u),"arguments":["clang++-19","-std="+STD,f"-I{r}/s",*f,"-c",str(r/u)]} for u,f in us]))
            before=value(r,lf)
            for m,modes in M.items():
                for w,(slip,flag,env) in {"no flag":(BASE,(),{}),"closed":(BASE,("--closed-world",),{}),"closed, check lifted":(MUT,("--closed-world",),{"SLIP_LIFT":"macro,inc,tainted"})}.items():
                    t=m+"-"+w.replace(" ","").replace(",","")
                    p=sh([slip,"migrate","run","--from","legacy","--to","acme","-j","1",*modes,*(("--only","m.cpp","--only","own.cpp") if lib=="unselected" else ()),*flag,"--db","cdb.json","--owned",r/"s","--readonly",r/"lib","--store","st-"+t,"--summary",t+".json","--patch",t+".patch","--vfs",t+".vfs","--relative-to",r/"s"],r,**env)
                    (r/(t+".txt")).write_text(p.stdout+p.stderr); s=json.loads((r/(t+".json")).read_text()) if (r/(t+".json")).exists() else {}
                    pt=(r/(t+".patch")).read_text() if (r/(t+".patch")).exists() else ""; after="nothing published"
                    if pt.strip():
                        q=r/("p-"+t); shutil.copytree(r/"s",q/"s"); shutil.copytree(r/"lib",q/"lib")
                        for d in json.loads((r/(t+".vfs")).read_text())["roots"]:
                            for f in d["contents"]: shutil.copyfile(f["external-contents"],q/pathlib.Path(d["name"]).relative_to(r)/f["name"])
                        after=value(q,lf)
                    txt=json.dumps(s); cs=sorted(set(re.findall(r'ownership/[a-z-]+',txt))); inc=[y.get("answer") for y in (s.get("skipped_includes") or {}).get("named") or []]
                    print(f"{STD} | {k} | {kind} | library {lib} | {m} | {w} | {before} -> {after} | {s.get('stop_reason') or 'exit '+str(p.returncode)+' '+p.stderr[-160:].strip()} | carried {s.get('carried_pending_count')} | {','.join(cs)} | {','.join(inc)}",flush=True)
