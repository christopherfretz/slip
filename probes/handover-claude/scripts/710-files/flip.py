#!/usr/bin/env python3
"""flip.py SLIP MUTANT WORK STD [names]: the run's OWN edits flip a skipped group of a read-only header, or change what its #include brings in.
Values of the whole program (every unit of the database), clang 19/g++ 13, before and after. 'lifted' = mutant without the check, --closed-world."""
import json,os,re,pathlib,shutil,subprocess,sys
BASE,MUT,W,STD=sys.argv[1],sys.argv[2],pathlib.Path(sys.argv[3]),sys.argv[4]; shutil.rmtree(W,ignore_errors=True); W.mkdir(parents=True)
only=sys.argv[5].split(",") if len(sys.argv)>5 else None
def sh(a,cwd,**e): return subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,env={**os.environ,"SLIP_HARNESS":"1",**e})
OWN="#pragma once\nnamespace legacy { inline int moved(int v) { return v + 3; } }\n"
MAIN='#include "own.h"\nint other();\n%sint main() { return legacy::moved(0) + other()%s; }\n'
Z="namespace dep { inline int z() { return DEP_K; } }\n"
def B(defs,extra=""): return f'#include "own.h"\n{defs}#include "../lib/dep.h"\n{extra}int other() {{ return legacy::moved(1) + dep::z(); }}\n'
def D(body): return "#pragma once\n"+body+"\n#ifndef DEP_K\n#define DEP_K 1\n#endif\n"+Z
CAT="#define DEP_C2(a,b) a##b\n#define DEP_C(a,b) DEP_C2(a,b)\n"
K9={"lib/k9.h":"#undef DEP_K\n#define DEP_K 90\n"}
DEPU={"lib/dep.cpp":'#include "dep.h"\nnamespace dep { int u() { return z(); } }\n'}
P={
 "paste: the macro names the moved namespace, the group reads NAME##_LITE":({"s/b.cpp":B("#define OWN_NS legacy\nnamespace OWN_NS { inline int q() { return 0; } }\n"),"lib/dep.h":D(CAT+"#define legacy_LITE 1\n#ifndef OWN_NS\n#define OWN_NS none\n#endif\n#if !DEP_C(OWN_NS,_LITE)\n#include \"k9.h\"\n#endif"),**K9}),
 "paste-in-body: the macro body is a qualified name's namespace used in code":({"s/b.cpp":B("#define OWN_NS legacy\n","inline int w() { return OWN_NS::moved(1); }\n"),"lib/dep.h":D(CAT+"#define legacy_LITE 1\n#ifndef OWN_NS\n#define OWN_NS none\n#endif\n#if !DEP_C(OWN_NS,_LITE)\n#include \"k9.h\"\n#endif"),**K9}),
 "value: the condition compares the macro with a number per namespace":({"s/b.cpp":B("#define OWN_NS legacy\n","inline int w() { return OWN_NS::moved(1); }\n"),"lib/dep.h":D("#ifndef OWN_NS\n#define OWN_NS 1\n#endif\n#define legacy 1\n#define acme 2\n#if OWN_NS == 2\n#include \"k9.h\"\n#endif\n#undef legacy\n#undef acme"),**K9}),
 "undefined-name: only the new name is a number":({"s/b.cpp":B("#define OWN_NS legacy\n","inline int w() { return OWN_NS::moved(1); }\n"),"lib/dep.h":D("#ifndef OWN_NS\n#define OWN_NS 0\n#endif\n#define acme 1\n#if OWN_NS\n#include \"k9.h\"\n#endif\n#undef acme"),**K9}),
 "computed: #include builds the file's name from the macro":({"s/b.cpp":B("#define OWN_NS legacy\n","inline int w() { return OWN_NS::moved(1); }\n"),"lib/dep.h":D("#ifndef OWN_NS\n#define OWN_NS legacy\n#endif\n#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n#define DEP_H DEP_S(OWN_NS.h)\n#include DEP_H"),"lib/legacy.h":"","lib/acme.h":K9["lib/k9.h"]}),
 "computed-skipped: the same #include in a group an owned flag skips":({"s/b.cpp":B("#define OWN_NS legacy\n#define OWN_LITE 1\n","inline int w() { return OWN_NS::moved(1); }\n"),"lib/dep.h":D("#ifndef OWN_NS\n#define OWN_NS legacy\n#endif\n#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n#define DEP_H DEP_S(OWN_NS.h)\n#ifndef OWN_LITE\n#include DEP_H\n#endif"),"lib/legacy.h":"","lib/acme.h":K9["lib/k9.h"]}),
 "has-include: __has_include of a name built from the macro":({"s/b.cpp":B("#define OWN_NS legacy\n","inline int w() { return OWN_NS::moved(1); }\n"),"lib/dep.h":D("#ifndef OWN_NS\n#define OWN_NS legacy\n#endif\n#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n#define DEP_H DEP_S(OWN_NS.h)\n#if __has_include(DEP_H)\n#include \"k9.h\"\n#endif"),"lib/acme.h":"",**K9}),
 "has-include-owned: __has_include of an owned file the run edits":({"s/b.cpp":B("#define OWN_LITE 1\n"),"lib/dep.h":D("#if !__has_include(\"../s/own.h\") || !defined(OWN_LITE)\n#include \"k9.h\"\n#endif"),**K9}),
 "flag-value: #if on a number an owned header defines beside what moves":({"s/own.h":OWN+"#define OWN_LEVEL 3\n","s/b.cpp":B(""),"lib/dep.h":D("#if OWN_LEVEL < 3\n#include \"k9.h\"\n#endif"),**K9}),
 "macro-from-mover: the macro is defined under an owned group that asks the namespace's macro":({"s/own.h":"#pragma once\n#define NS legacy\n#define OWN_IS_legacy 1\n#define OWN_J2(a,b) a##b\n#define OWN_J(a,b) OWN_J2(a,b)\n#if OWN_J(OWN_IS_,NS)\n#define OWN_FULL 0\n#else\n#define OWN_FULL 1\n#endif\nnamespace NS { inline int moved(int v) { return v + 3; } }\n","s/b.cpp":B(""),"lib/dep.h":D("#if OWN_FULL\n#include \"k9.h\"\n#endif"),**K9}),
 "include-brings-overload: the flipped group brings a better overload into the destination":({"s/b.cpp":'#include "own.h"\n#define OWN_NS legacy\n#include "../lib/dep.h"\nint other() { return OWN_NS::moved(1) + dep::z(); }\n',"lib/dep.h":"#pragma once\n"+CAT+"#define legacy_LITE 1\n#ifndef OWN_NS\n#define OWN_NS none\n#endif\n#if !DEP_C(OWN_NS,_LITE)\n#include \"over.h\"\n#endif\nnamespace dep { inline int z() { return 1; } }\n","lib/over.h":"#pragma once\nnamespace acme { template <class T> int moved(T) { return 90; } inline int moved(short) { return 91; } }\n"}),
 "counter: owned use of __COUNTER__ before the header":({"s/b.cpp":B("enum { used = __COUNTER__ };\n"),"lib/dep.h":D("#if __COUNTER__ == 0\n#include \"k9.h\"\n#endif"),**K9}),
 "stays-beside: the library's unit reads one owned header, the other may move":({"s/b.cpp":'#include "own.h"\n#include "two.h"\n#define OWN_LITE 1\n#include "../lib/dep.h"\nint other() { return legacy::moved(1) + legacy::two() + dep::z(); }\n',"s/two.h":"#pragma once\nnamespace legacy { inline int two() { return 20; } }\n","lib/dep.h":D("#ifndef OWN_LITE\n#include \"../s/own.h\"\n#endif")}),
 "overload-per-unit: the group brings a library overload of the moving name":({"s/b.cpp":'#include "own.h"\n#define OWN_LITE 1\n#include "../lib/dep.h"\nint other() { return legacy::moved(1L) + dep::z(); }\n',"lib/over.h":"#pragma once\nnamespace legacy { inline int moved(long) { return 70; } }\n","lib/dep.h":D("#ifndef OWN_LITE\n#include \"over.h\"\n#endif"),"s/c.cpp":'#include "own.h"\n#include "../lib/dep.h"\nint third() { return legacy::moved(1L); }\n'}),
}
SRC=lambda r:[p for p in ("s/m.cpp","s/b.cpp","s/c.cpp","lib/dep.cpp") if (r/p).exists()]
def value(r):
    o=[]
    for cc in ("clang++-19","g++-13"):
        c=sh([cc,"-w","-std="+STD,"-o",r/"x",*[r/p for p in SRC(r)]],r)
        o.append(str(sh([r/"x"],r).returncode) if c.returncode==0 else "does not build")
    return "/".join(o)
M={"engine":("--judged-control","--judge-rounds","40"),"ordinary":(),"ladders":("--site-ladders","--judge-rounds","10")}
for n,fs in P.items():
    k=n.split(":")[0]
    if only and k not in only: continue
    for unit in ("no library unit","library unit in the run"):
        r=W/f"{k}-{'lib' if 'in the' in unit else 'nolib'}"; lib="in the" in unit; c="s/c.cpp" in fs
        a={"s/own.h":OWN,"s/m.cpp":MAIN%(("namespace dep { int u(); }\n" if lib else "")+("int third();\n" if c else ""),("+dep::u()" if lib else "")+("+third()" if c else "")),**fs,**(DEPU if lib else {})}
        for p,t in a.items(): q=r/p; q.parent.mkdir(parents=True,exist_ok=True); q.write_text(t)
        (r/"cdb.json").write_text(json.dumps([{"directory":str(r),"file":str(r/u),"arguments":["clang++-19","-std="+STD,"-c",str(r/u)]} for u in SRC(r)]))
        before=value(r)
        for m,modes in M.items():
            for w,(slip,env) in {"closed":(BASE,{}),"lifted":(MUT,{"SLIP_LIFT":"macro,inc"})}.items():
                t=m+"-"+w; p=sh([slip,"migrate","run","--from","legacy","--to","acme","-j","1",*modes,"--closed-world","--db","cdb.json","--owned",r/"s","--readonly",r/"lib","--store","st-"+t,"--summary",t+".json","--patch",t+".patch","--vfs",t+".vfs","--relative-to",r/"s"],r,**env)
                (r/(t+".txt")).write_text(p.stdout+p.stderr); s=json.loads((r/(t+".json")).read_text()) if (r/(t+".json")).exists() else {}
                pt=(r/(t+".patch")).read_text() if (r/(t+".patch")).exists() else ""; after="nothing published"
                if pt.strip():
                    q=r/("p-"+t); shutil.copytree(r/"s",q/"s"); shutil.copytree(r/"lib",q/"lib")
                    for d in json.loads((r/(t+".vfs")).read_text())["roots"]:
                        for f in d["contents"]: shutil.copyfile(f["external-contents"],q/pathlib.Path(d["name"]).relative_to(r)/f["name"])
                    after=value(q)
                flag="WRONG" if after not in ("nothing published",before) else ""
                edited="OWN_NS acme" in pt or "NS acme" in pt
                print(f"{STD} | {k} | {unit} | {m} | {w} | {before} -> {after} | {s.get('stop_reason') or 'exit '+str(p.returncode)+' '+p.stderr[-160:].strip()} | macro body edited {edited} | carried {s.get('carried_pending_count')} | {flag}",flush=True)
