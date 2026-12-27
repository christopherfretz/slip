#!/usr/bin/env python3
"""r1f1.py SLIP WORK [std ...]: finding F1. A run publishes an edit that flips a read-only group.
Values: clang 19 / g++ 13 before -> after; open = the same run with --open-world."""
import json,os,pathlib,shutil,subprocess,sys
S,W=sys.argv[1],pathlib.Path(sys.argv[2]); stds=sys.argv[3:] or ["c++20"]
shutil.rmtree(W,ignore_errors=True)
def sh(a,c,**k): return subprocess.run([str(x) for x in a],cwd=c,capture_output=True,text=True,**k)
HEAD='#ifndef OWN_NS\n#define OWN_NS none\n#endif\n#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n'
HAS='#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include "dep/on.h"\n#else\n#include "dep/off.h"\n#endif\n'
NOELSE='#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include "dep/on.h"\n#endif\n'
COMP='#include DEP_S(dep/OWN_NS.h)\n'
Z='namespace dep { inline int z() { return %s; } }\n'
TAIL={
 "builtin-line":("",'#define DEP_L\n','#if defined DEP_L\n#line 90\n#else\n#line 7\n#endif\nnamespace dep { inline int l(int v = __builtin_LINE()) { return v; } inline int z() { return l() > 80 ? 90 : 1; } }\n'),
 "gcc-optimize":("",'#pragma GCC optimize("finite-math-only")\n','namespace dep { inline int z() { volatile double d = __builtin_nan(""); return __builtin_isnan(d) ? 1 : 90; } }\n'),
 "macro":("#define DEP_K 1\n","#define DEP_K 90\n",Z%"DEP_K"),
 "comment":("","// nothing\n",Z%"1"),
}
OWN_H='#pragma once\nnamespace legacy { int size(int v); }\n'
MODES={"engine":["--judged-control","--judge-rounds","40"],"ladders":["--site-ladders","--judge-rounds","10"],"ordinary":[]}
def build(r,d,cc,std):
  for i,f in enumerate(U+["dep/dep.cpp"]):
    c=sh([cc,"-w","-std="+std,"-I",d+"/code","-I",d,"-c",f"{d}/{f}","-o",f"{i}.o"],r)
    if c.returncode: return "no build"
  c=sh([cc]+[f"{i}.o" for i in range(len(U)+1)]+["-o","x"],r)
  return sh([r/"x"],r).returncode if c.returncode==0 else "no link"
U=["code/m.cpp","code/own/own.cpp","code/b.cpp"]
for std in stds:
 for name,(off,on,tail) in TAIL.items():
  for shape,inc in (("has-include",HAS),("no-else",NOELSE),("computed",COMP)):
   for mode,flags in MODES.items():
    r=W/f"{std}-{name}-{shape}-{mode}"; s=r/"s"
    F={"code/own/own.h":OWN_H,"code/own/own.cpp":'#include "own/own.h"\nint legacy::size(int v) { return v + 3; }\n',
     "code/own/hook.h":"#pragma once\n#define OWN_NS legacy::size\n",
     "code/m.cpp":'#include "own/own.h"\n#include "own/hook.h"\nint b();\ninline int w() { return OWN_NS(2); }\nint main() { return legacy::size(1) + b(); }\n',
     "code/b.cpp":'#include "own/hook.h"\n#include "dep/dep.h"\nint b() { return dep::z(); }\n',
     "dep/dep.h":"#pragma once\n"+HEAD+inc+tail,"dep/dep.cpp":"int dep_unit() { return 0; }\n"}
    if shape=="computed": F.update({"dep/legacy::size.h":off,"dep/::acme::size.h":on})
    else: F.update({"dep/x/::acme::size.h":"","dep/on.h":on,"dep/off.h":off})
    if shape=="no-else" and off: F["dep/dep.h"]="#pragma once\n"+HEAD+inc+"#ifndef DEP_K\n#define DEP_K 1\n#endif\n"+tail
    for p,t in F.items(): q=s/p; q.parent.mkdir(parents=True,exist_ok=True); q.write_text(t)
    (r/"cdb.json").write_text(json.dumps([{"directory":str(s),"file":str(s/u),"arguments":["clang++-19","-std="+std,f"-I{s}/code",f"-I{s}","-c",str(s/u)]} for u in U]))
    out=[]
    for w in ([],["--open-world"]):
     k="o" if w else "c"
     a=sh([S,"migrate","run","--from","legacy","--to","acme","-j","1",*flags,*w,"--db",r/"cdb.json","--owned",s/"code","--readonly",s/"dep","--store",r/("st"+k),"--summary",r/("sum"+k),"--relative-to",s,"--vfs",r/("vfs"+k),"--patch",r/("p"+k)],r,env=dict(os.environ,SLIP_HARNESS="1"))
     (r/("txt"+k)).write_text(a.stdout+a.stderr)
     p=r/("p"+k); t=p.read_text() if p.exists() else ""
     stop=json.loads((r/("sum"+k)).read_text())["stop_reason"] if (r/("sum"+k)).exists() else a.stderr[-200:]
     if not t: out.append(f"refused ({stop})"); continue
     d="t"+k; shutil.copytree(s,r/d); x=sh(["patch","-p1","-d",r/d,"-i",p],r)
     if x.returncode: x=sh(["patch","-p0","-d",r/d,"-i",p],r)
     v=[(build(r,"s",cc,std),build(r,d,cc,std)) for cc in ("clang++-19","g++-13")]
     moved="+#define OWN_NS" in t; listed="rest on the declaration" in (a.stdout+a.stderr)
     out.append("%s %s published, clang %s -> %s, g++ %s -> %s, macro moved %s, listed %s"%("WRONG" if any(m!=n for m,n in v) else "right",stop,*v[0],*v[1],moved,listed) + (" PATCH FAILED" if x.returncode else ""))
    print(f"{std} | {name} | {shape} | {mode} | closed: {out[0]} | open: {out[1]}",flush=True)
