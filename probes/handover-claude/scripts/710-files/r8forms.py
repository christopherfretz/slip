#!/usr/bin/env python3
"""r8forms.py SLIP WORK [std...]: forms of an edit that turns a directive. {-removed-}{+written+}."""
import json,os,pathlib,re,shutil,subprocess,sys
S,W=sys.argv[1],pathlib.Path(sys.argv[2]); stds=sys.argv[3:] or ["c++20"]
def L(c): return f'{c}\n#line 90\n#else\n#line 7\n#endif\ninline int l(int v = __builtin_LINE()) {{ return v; }}\ninline int z() {{ return l(); }}\n'
G='#pragma once\n'; K='#ifdef OWN_K'; D='#ifdef DEP_K'
# name: hook text, {other files}, includes of the main file after hook.h, condition text of X/group.h
def g(c): return {"X/group.h":G+L(c)}
F={
 # 1. macro bodies
 "through":("#define OWN_B {-0-}{+1+}\n#define OWN_K OWN_B\n",g("#if OWN_K")),
 "through-ro":("#define OWN_B {-0-}{+1+}\n",{"X/mid.h":"#define DEP_K OWN_B\n",**g("#if DEP_K")},["X/mid.h"]),
 "through-cut":("#define OWN_B 0\n#define OWN_K {-OWN_B-}{+1+}\n",g("#if OWN_K")),
 "gains-later":("#define OWN_B 1\n#define OWN_K {-1-}{+OWN_B+}\n#undef OWN_B\n#define OWN_B 0\n",g("#if OWN_K")),
 "loses-later":("#define OWN_B 1\n#define OWN_K {-OWN_B-}{+1+}\n#undef OWN_B\n#define OWN_B 0\n",g("#if OWN_K")),
 "gains-later-ro":("#define OWN_K {-1-}{+DEP_K+}\n",{"X/on.h":"#define DEP_K 0\n",**g("#if OWN_K")},["X/on.h"]),
 "call-to-object":("#define OWN_K{-()-}{+ +} 1\n",g("#if OWN_K")),
 "object-to-call":("#define OWN_K{- -}{+()+} 1\n",g("#if OWN_K")),
 "argument":("#define OWN_K(x) {-x-}{+0+}\n",g("#if OWN_K(1)")),
 "parameter":("#define OWN_K({-x-}{+y+}) x\n",g("#if OWN_K(1)")),
 "paste":("#define OWN_N {-old-}{+fresh+}\n#define OWN_P2(x) x##_F\n#define OWN_P(x) OWN_P2(x)\n#define old_F 1\n",g("#if OWN_P(OWN_N)")),
 "defined":("#define OWN_A\n#define OWN_K defined({-OWN_A-}{+OWN_B+})\n",g("#if OWN_K")),
 "renamed":("#define {-OWN_K-}{+OWN_K2+}\n",g(K)),
 # 2. written and removed includes
 "own-on":('{+#include "on.h"\n+}',{"own/on.h":G+"#define OWN_K\n",**g(K)}),
 "ro-on":('{+#include "../dep/on.h"\n+}',{"dep/on.h":G+"#define DEP_K\n",**g(D)}),
 "ro-off":('#include "../dep/on.h"\n{+#include "../dep/off.h"\n+}',{"dep/on.h":"#define DEP_K\n","dep/off.h":"#undef DEP_K\n",**g(D)}),
 "ro-on-removed":('{-#include "../dep/on.h"\n-}',{"dep/on.h":G+"#define DEP_K\n",**g(D)}),
 "ro-off-removed":('#include "../dep/on.h"\n{-#include "../dep/off.h"\n-}',{"dep/on.h":"#define DEP_K\n","dep/off.h":"#undef DEP_K\n",**g(D)}),
 "own-ro-on":('{+#include "w.h"\n+}',{"own/w.h":G+'#include "../dep/on.h"\n',"dep/on.h":G+"#define DEP_K\n",**g(D)}),
 "between":('{+#include "../X/on.h"\n+}',{"X/on.h":G+"#define OWN_K\n",**g(K)},[],["X/on.h"]),
 "between-guard":('{+#include "../X/on.h"\n+}',{"X/on.h":"#ifndef ON_H\n#define ON_H\n#define OWN_K\n#endif\n",**g(K)},[],["X/on.h"]),
 "early":('{+#include "../X/group.h"\n+}',{"dep/on.h":"#define DEP_K\n",**g(D)},["dep/on.h"]),
 "early-guard":('{+#include "../X/group.h"\n+}',{"dep/on.h":"#define DEP_K\n","X/group.h":"#ifndef G_H\n#define G_H\n"+L(D)+"#endif\n"},["dep/on.h"]),
 "early-own-name":('{+#include "../X/group.h"\n+}',{"own/on.h":"#define OWN_K\n",**g(K)},["own/on.h"]),
 "undone":('{+#include "../X/on.h"\n+}',{"X/on.h":G+"#define DEP_K\n","dep/off.h":"#undef DEP_K\n",**g(D)},["dep/off.h","X/on.h"]),
 "undone-guard":('{+#include "../X/on.h"\n+}',{"X/on.h":"#ifndef ON_H\n#define ON_H\n#define DEP_K\n#endif\n","dep/off.h":"#undef DEP_K\n",**g(D)},["dep/off.h","X/on.h"]),
 # the same place reached another number of times
 "times-written":('#define OWN_K\n{+#include "w.h"\n+}',{"own/w.h":'#include "../X/c.h"\n#undef OWN_K\n',"X/c.h":"#undef DEP_K\n"+K+"\n#define DEP_K\n#endif\n",**g(D)},["X/c.h"]),
 "times-removed":('#define OWN_K\n{-#include "w.h"\n-}',{"own/w.h":'#include "../X/c.h"\n#undef OWN_K\n',"X/c.h":"#undef DEP_K\n"+K+"\n#define DEP_K\n#endif\n",**g(D)},["X/c.h"]),
 # 3. an earlier directive decides
 "chain":("{-#define OWN_K\n-}",{"dep/a.h":K+"\n#define DEP_M\n#endif\n",**g("#ifdef DEP_M")},["dep/a.h"]),
 "chain-ro":('{-#include "../dep/on.h"\n-}',{"dep/on.h":"#define DEP_K\n","dep/a.h":D+"\n#define DEP_M\n#endif\n",**g("#ifdef DEP_M")},["dep/a.h"]),
 "chain-ro-written":('{+#include "../dep/on.h"\n+}',{"dep/on.h":"#define DEP_K\n","dep/a.h":D+"\n#define DEP_M\n#endif\n",**g("#ifdef DEP_M")},["dep/a.h"]),
 "chain-entered":('{+#include "../dep/on.h"\n+}',{"dep/on.h":"#define DEP_K\n","dep/a.h":D+'\n#include "b.h"\n#endif\n',"dep/b.h":"#ifndef DEP_Z\n#define DEP_M\n#endif\n",**g("#ifdef DEP_M")},["dep/a.h"]),
 "computed":('{+#include "../dep/on.h"\n+}',{"dep/on.h":'#undef DEP_N\n#define DEP_N "t.h"\n',"dep/zero.h":'#define DEP_N "f.h"\n',"dep/t.h":"#define DEP_M\n","dep/f.h":"","dep/a.h":"#include DEP_N\n",**g("#ifdef DEP_M")},["dep/a.h"],[],["dep/zero.h"]),
}
def marked(t):
    a=re.sub(r'\{-(.*?)-\}',r'\1',re.sub(r'\{\+.*?\+\}','',t,flags=re.S),flags=re.S)
    b=re.sub(r'\{\+(.*?)\+\}',r'\1',re.sub(r'\{-.*?-\}','',t,flags=re.S),flags=re.S)
    return a,b
def sh(a,c): return subprocess.run([str(x) for x in a],cwd=c,capture_output=True,text=True)
def put(p,t): p.parent.mkdir(parents=True,exist_ok=True); p.write_text(t)
for std in stds:
  for world in ([],["--open-world"]):
    r=W/f"{std}-{len(world)}"; shutil.rmtree(r,ignore_errors=True); cdb=[]; truth={}
    for name,v in F.items():
      hook,files,mid,after,first=(list(v)+[[],[],[]])[:5] if len(v)<5 else v
      for X in ("dep","own"):
        if X=="own" and not any("X/" in x for x in list(files)+[hook]): continue
        for t,i in (("s",0),("post",1)):
          b=r/t/"x"
          case=f"{name}-{X}"
          put(r/t/case/"own/hook.h",marked(G+hook.replace("X/",X+"/")+"namespace {-old-}{+fresh+} { struct T; }\n")[i])
          for d in("own","dep"): put(r/t/case/d/"none.h","")
          for p,x in files.items(): put(r/t/case/p.replace("X/",X+"/"),x.replace("X/",X+"/"))
          inc=[*first,"own/hook.h",*mid,"X/group.h",*after]
          put(r/t/case/f"{case}.cpp","".join(f'#include "{x.replace("X/",X+"/")}"\n' for x in inc)+"int main() { return z(); }\n")
        cdb.append(dict(directory=str(r/"s"/case),file=f"{case}.cpp",command=f"clang++ -std={std} -I. -c {case}.cpp"))
        val=[]
        for cc in ("clang++-19","g++-13"):
          for t in ("s","post"):
            d=r/t/case; o=r/f"x-{cc}-{t}"
            c=sh([cc,"-w","-std="+std,"-I.",f"{case}.cpp","-o",o],d)
            val.append(sh([o],d).returncode if c.returncode==0 else "nobuild "+c.stderr[:150])
        truth[case]=val
    n=len(cdb)
    for part in range(0,n,48):
      q=r/f"p{part}"; q.mkdir(); put(q/"cdb.json",json.dumps(cdb[part:part+48])); put(q/"t.txt","relocate old => :: fresh\n")
      ro=[x for c in cdb[part:part+48] for x in ("--readonly",c["directory"]+"/dep")]
      o=sh([S,"parse","--db","cdb.json","--store","store","-j","4",*world],q); plan=re.search(r"^plan (\w+)",o.stdout,re.M)[1]
      im=["--root",r/"s","--post",r/"post"]
      o=sh([S,"declare","--plan",plan,"--store","store","--from","t.txt","--out","d.decl",*im,"--owned",r/"s",*ro],q)
      assert o.returncode==0,o
      for c in cdb[part:part+48]:
        case=c["file"][:-4]
        o=sh([S,"verify","--plan",plan,"--store","store","-j","1",*im,"--declared","d.decl","--only",f'{c["directory"]}/{c["file"]}'],q)
        v=re.search(r"^verdict (.*)",o.stdout,re.M); v=v[1] if v else o.stderr[:200]
        cause=",".join(re.findall(r"^cause (.*?) groups",o.stdout,re.M))
        t=truth[case]; diff=t[0]!=t[1] or t[2]!=t[3]
        print(f"{std} {'open' if world else 'closed'} {case}: {t} {v} {cause} {'WRONG' if diff and v=='verified' else ''}{'' if diff else 'SAME'}",flush=True)
