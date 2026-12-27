"""img.py BIN: hand images of the owned case, verify's verdict; g++-13 and clang++-19 on each."""
import os,subprocess as sp,sys,shutil
B=sys.argv[1]; W="$BUILD/hdr-scratch/dir/img"; shutil.rmtree(W,ignore_errors=True); H=os.path.dirname(os.path.abspath(__file__))
DEP="#pragma once\nnamespace neu { struct Taken { int v = 1; }; }\n"
I='#pragma once\n#include "dep/dep.h"\nnamespace neu { class Ref; }\n'
PI=I+"namespace old {\nnamespace info {\nextern const int table[2];\nenum { first = 1 };\n}\n}\n"
QI=I+"namespace neu {\nnamespace info {\n}} namespace old { namespace info { extern const int table[2]; }} namespace neu { namespace info {\nenum { first = 1 };\n}\n}\n"
def m(top,body): return '#include "info.h"\nusing namespace neu;\n'+top+'\nint f() {\n'+body+'\n}\n'
O="using namespace old;"; P="using namespace old; namespace neu { } using namespace ::neu;"
PM=m(O,"  using namespace info;\n  return first + table[0];")
IM={"as_written":(O,"  using namespace info;\n  return first + table[0];"),
"A_two_directives":(O,"  using namespace old::info; using namespace neu::info;\n  return first + table[0];"),
"A2_two_rooted":(O,"  using namespace ::old::info; using namespace ::neu::info;\n  return first + table[0];"),
"B_old_only":(O,"  using namespace ::old::info;\n  return ::neu::info::first + table[0];"),
"C_old_only_and_pair":(P,"  using namespace ::old::info;\n  return ::neu::info::first + table[0];"),
"D_neu_only":(O,"  using namespace ::neu::info;\n  return first + ::old::info::table[0];"),
"E_two_and_pair":(P,"  using namespace ::old::info; using namespace ::neu::info;\n  return first + table[0];")}
def wr(d,i,mm):
    for p,t in(("dep/dep.h",DEP),("info.h",i),("m.cpp",mm)): os.makedirs(os.path.dirname(f"{d}/{p}"),exist_ok=True); open(f"{d}/{p}","w").write(t)
wr(W+"/pre",PI,PM); RULE=open(H+"/rule.txt").read().strip().replace("\n",";")
for n,(t,b) in IM.items():
    d=f"{W}/{n}"; wr(d,QI,m(t,b)); cc=[sp.run([c,"-std=c++17","-I"+d,"-fsyntax-only",d+"/m.cpp"],capture_output=True).returncode==0 for c in("g++-13","clang++-19")]
    ir=sp.run(["g++-13","-std=c++17","-I"+d,"-S","-o","-",d+"/m.cpp"],capture_output=True,text=True).stdout
    print("##",n,"g++-13/clang++-19 compile",cc,"table is",sorted({w for w in ir.replace("("," ").split() if "table" in w}))
    for s in("c++17","c++23"):
        r=sp.run([sys.executable,H+"/hand.py",B,s,RULE,W+"/pre",d],capture_output=True,text=True); print("  ",(r.stdout+r.stderr[-300:]).rstrip())
