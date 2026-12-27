#!/usr/bin/env python3
"""flip3.py SLIP WORK: the flip made by hand (an owned macro's value changes between the images); does `slip verify` see it? Values clang 19/g++ 13."""
import json,os,pathlib,shutil,subprocess,sys
S,W=sys.argv[1],pathlib.Path(sys.argv[2]); shutil.rmtree(W,ignore_errors=True)
def sh(a,c): return subprocess.run([str(x) for x in a],cwd=c,capture_output=True,text=True)
G={}; exec(open("flip2.py").read().split('P={"literal"')[1].join(['P={"literal"','']).split("def dep(")[0],G); P=G["P"]
P["nothing"]="\n"; P["comment-only macro nobody reads"]="#define DEP_NOBODY 1\n"
P["pack a used class"]=P["pack"]; P["packed-attr"]="#define DEP_ATTR __attribute__((packed))\n"; P["asm-name"]='extern "C" int k2() __asm__("k3");\n'
P["redefine"]="#pragma redefine_extname ka kb\n"; P["pragma weak"]="#pragma weak k4 = k5\n"; P["assume"]="#pragma STDC FP_CONTRACT OFF\n"; P["optimize"]="#pragma clang optimize off\n"
D='''#pragma once
int k();
#define DEP_K 1
#define DEP_ATTR
namespace dep { template <class T> struct V { static constexpr int v = 2; }; }
#if OWN_MODE == %d
%s#endif
extern "C" int ka(); extern "C" int kb();
namespace dep { inline int z(long) { return DEP_K + __LINE__ %% 40; } struct S { char a; int b; } DEP_ATTR; inline int far(double) { return 0; } }
'''
B='''#define OWN_MODE 1
#include "../lib/dep.h"
int k() { return 4; }
extern "C" int k3() { return 33; }
extern "C" int k5() { return 5; }
extern "C" int ka() { return 11; }
extern "C" int kb() { return 22; }
#ifdef DEP_FAST
#define PICKED 30
#else
#define PICKED 0
#endif
struct T1 { char a; long b; };
int main() { return dep::z(0L) + (int)sizeof(dep::S) + (int)sizeof(T1) + __COUNTER__ + PICKED + dep::V<int>::v + ka(); }
'''
for std in ("c++17","c++20","c++23"):
  for pay,body in P.items():
    for way,want in (("enters",2),("leaves",1)):
      r=W/f"{std}-{pay}-{way}".replace(" ","_")
      for p,t in {"s/b.cpp":B,"t/b.cpp":B.replace("OWN_MODE 1","OWN_MODE 2"),"lib/dep.h":D%(want,body)}.items(): q=r/p; q.parent.mkdir(parents=True,exist_ok=True); q.write_text(t)
      v=[]
      for d in "st":
        o=[]
        for cc in ("clang++-19","g++-13"):
          c=sh([cc,"-w","-std="+std,"-I","lib","-o","x",f"{d}/b.cpp"],r); o.append(str(sh([r/"x"],r).returncode) if c.returncode==0 else "no build")
        v.append("/".join(o))
      (r/"cdb.json").write_text(json.dumps([{"directory":str(r),"file":str(r/"s/b.cpp"),"arguments":["clang++-19","-std="+std,"-c",str(r/"s/b.cpp")]}]))
      out=[]
      for w in ([],["--closed-world"]):
        st="st"+("c" if w else "o"); pl=sh([S,"plan",*w,"--db","cdb.json","--store",st],r).stdout.split()[1]
        a=sh([S,"parse","--plan",pl,"--store",st,"-j","1"],r); b=sh([S,"verify","--plan",pl,"--store",st,"-j","1","--root",r/"s","--post",r/"t"],r)
        o=[l for l in b.stdout.splitlines() if l.startswith("finding")]; out.append(f"exit {b.returncode} {b.stdout.splitlines()[-1] if b.stdout else b.stderr[-150:]} {len(o)} finding(s)")
      print(f"{std} | {pay} | {way} | {v[0]} -> {v[1]} | open {out[0]} | closed {out[1]} | {'WRONG' if v[0]!=v[1] and 'exit 0' in out[1] else ''}",flush=True)
