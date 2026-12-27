import re,sys
s=open('$BUILD/710-scratch/readers.py').read(); i=s.index('dep=\'#pragma once'); exec(s[:i])
UN=False
OWN="#pragma once\nnamespace legacy { int size(int v); }\n"
fs={"s/own.h":OWN,"s/own.cpp":'#include "own.h"\nint legacy::size(int v) { return v + 3; }\n',"s/m.cpp":'#include "own.h"\n#include "../lib/dep.h"\nint main() { return dep::call() + legacy::size(0); }\n',"s/dep.h":"","lib/dep.h":'#pragma once\n#if DEP_X\n#include <own.h>\n#endif\nnamespace dep { int call(); }\n',"lib/dep.cpp":'#include "dep.h"\nnamespace legacy { inline int size(long v) { return v + 40; } }\nint dep::call() { return legacy::size(1); }\n'}
def value(r,srcs):
    o=[]
    for cc in ("clang++-19","g++-14"):
        ob=[]
        for x in srcs:
            y=r/(x.name+".o"); c=sh([cc,"-w","-std=c++20",*(["-DDEP_X=1",f"-I{srcs[0].parent}"] if x.name=="dep.cpp" else []),"-c","-o",y,x],r); ob.append(y)
            if c.returncode: return "does not compile"
        sh([cc,"-o",r/"x",*ob],r); o.append(str(sh([r/"x"],r).returncode))
    return "/".join(o)
U=[("m.cpp",),("own.cpp",),("../lib/dep.cpp","-DDEP_X=1")]; S=["m.cpp","own.cpp","../lib/dep.cpp"]
show=lambda x:str([y.get("answer") for y in g(x,"skipped_includes","named") or []])
db0=db
def db(r,us,name="cdb.json"): db0(r,[(u[0],*u[1:],f"-I{r}/s") for u in us],name)
for m,modes in (("engine",("--judged-control","--judge-rounds","40")),("ordinary",()),("ladders",("--site-ladders","--judge-rounds","10"))):
    run("O0 library's build in the database, "+m,fs,U,S,modes=modes,extra=("--readonly","lib"),show=show)
    run("O1 the same with --only m, own, "+m,fs,U,S,modes=modes,extra=("--readonly","lib","--only","m.cpp","--only","own.cpp"),show=show)
    run("O2 library's build not in the database, "+m,fs,U[:2],S,modes=modes,extra=("--readonly","lib"),show=show)
    run("O3 library's build left out (-imacros), "+m,fs,[*U[:2],("../lib/dep.cpp","-DDEP_X=1","-imacros","/dev/null")],S,modes=modes,extra=("--readonly","lib"),show=show)
