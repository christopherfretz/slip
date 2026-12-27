import re,sys
s=open('$BUILD/710-scratch/readers.py').read(); i=s.index('dep=\'#pragma once'); exec(s[:i])
OWN="#pragma once\nnamespace legacy { int size(int v); }\n#define OWN_ON 1\n"
def prog(skipped): return {"s/own.h":OWN,"s/own.cpp":'#include "own.h"\nint legacy::size(int v) { return v + 3; }\n',"s/m.cpp":'#include "own.h"\n#include "dep.h"\nint main() { return dep::call() + legacy::size(0); }\n',"s/dep.h":"#pragma once\n"+skipped+"namespace dep { int call(); }\n","s/dep.cpp":'#include "dep.h"\nnamespace legacy { inline int size(long v) { return v + 40; } }\nint dep::call() { return legacy::size(1); }\n'}
show=lambda x:"skipped_includes "+str([y.get("answer") for y in g(x,"skipped_includes","named") or []])+" causes "+str(sorted(set(re.findall(r"ownership/[a-z-]+",json.dumps(x)))))
for m,modes in (("engine",("--judged-control","--judge-rounds","40")),("ordinary",())):
    for n,t in (("S1 skipped include of an owned header",'#if DEP_X\n#include "own.h"\n#endif\n'),("G1 skipped group opens the moved namespace",'#if DEP_X\nnamespace legacy { int size(long); }\n#endif\n'),("G2 skipped group whose condition reads an owned macro",'#if !defined(OWN_ON)\nnamespace legacy { int size(long); }\n#endif\n'),("G3 skipped group names an owned macro",'#if DEP_X\ninline int q() { return OWN_ON; }\n#endif\n')):
        run(n+", "+m,prog(t),[("m.cpp",),("own.cpp",)],["m.cpp","own.cpp","dep.cpp"],modes=modes,show=show)
