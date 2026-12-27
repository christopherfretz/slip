import os,subprocess,sys,json,shutil
B={"main":sys.argv[1],"head":sys.argv[2]}
R="relocate legacy => :: acme\n"
S=R+"stayer legacy::w(int)\n"
W='extern "C" int w(int a) { return a; }'
D='extern "C" int w(int a);'
def ns(n,b): return f"namespace {n} {{ {b} }}\n" if n else b+"\n"
def prog(home,mns,extra="",name=None,w=W,use=None):
    q=(home+"::" if home else "::")
    return "namespace beta { int z(); }\n"+extra+ns(home,w)+ns(mns,f"int m() {{ return {use or q+'w(1)'}; }}")+f"int main() {{ return {mns}::m(); }}\n"
C=[]
def c(n,want,rule,pre,post): C.append((n,want,rule,pre,post))
P=prog("legacy","legacy")
c("stayer stays","ok",S,P,prog("legacy","acme"))
c("stayer to beta","no",S,P,prog("beta","acme"))
c("stayer to global","no",S,P,prog("","acme"))
c("stayer into acme","no",S,P,prog("acme","acme"))
c("stayer to beta::in","no",S,P,prog("beta::in","acme"))
c("stayer to legacy::in","no",S,P,prog("legacy::in","acme"))
N=prog("legacy::in","legacy"); SN=R+"stayer legacy::in::w(int)\n"
c("nested stayer stays","ok",SN,N,prog("legacy::in","acme"))
c("nested stayer to beta","no",SN,N,prog("beta","acme"))
c("nested stayer up to legacy","no",SN,N,prog("legacy","acme"))
c("nested stayer to acme::in","no",SN,N,prog("acme::in","acme"))
def inl(h,m,q): return "namespace beta { int z(); }\n"+f"namespace {h} {{ inline namespace v1 {{ {W} }} }}\n"+ns(m,f"int m() {{ return {q}::w(1); }}")+f"int main() {{ return {m}::m(); }}\n"
c("inline ns: stayer stays","ok",R+"stayer legacy::v1::w(int)\n",inl("legacy","legacy","legacy"),inl("legacy","acme","legacy"))
c("inline ns: stayer to acme::v1","no",R+"stayer legacy::v1::w(int)\n",inl("legacy","legacy","legacy"),inl("acme","acme","acme"))
c("inline ns: stayer out of v1","no",R+"stayer legacy::v1::w(int)\n",inl("legacy","legacy","legacy"),prog("legacy","acme"))
c("inline ns: mover","ok",R,inl("legacy","legacy","legacy"),inl("acme","acme","acme"))
c("inline ns: mover out of v1","no",R,inl("legacy","legacy","legacy"),prog("acme","acme"))
def un(h,m): return "namespace beta { int z(); }\n"+f"namespace {h} {{ namespace {{ {W} }} int k() {{ return w(1); }} }}\n"+ns(m,f"int m() {{ return {h}::k(); }}")+f"int main() {{ return {m}::m(); }}\n"
c("unnamed ns: moves","ok",R,un("legacy","legacy"),un("acme","acme"))
c("unnamed ns: w and k to beta","no",R,un("legacy","legacy"),un("beta","acme"))
def unw(a,b): return f"namespace beta {{ int z(); }}\nnamespace {a} {{ namespace {{ {W} }} }}\nnamespace {b} {{ int m() {{ return {a}::w(1); }} }}\nint main() {{ return {b}::m(); }}\n"
c("unnamed ns: only w to beta","no",R,unw("legacy","legacy"),unw("beta","acme"))
c("unnamed ns: w left","no",R,unw("legacy","legacy"),unw("legacy","acme"))
V='extern "C" { int w = 3; }'
def var(h,m): return prog(h,m,w=V,use=(h+"::" if h else "::")+"w")
SV=R+"stayer legacy::w\n"
c("variable: stayer stays","ok",SV,var("legacy","legacy"),var("legacy","acme"))
c("variable: stayer to beta","no",SV,var("legacy","legacy"),var("beta","acme"))
c("variable: stayer into acme","no",SV,var("legacy","legacy"),var("acme","acme"))
c("variable: mover to beta","no",R,var("legacy","legacy"),var("beta","acme"))
c("mover moves","ok",R,P,prog("acme","acme"))
c("mover to beta","no",R,P,prog("beta","acme"))
c("mover to global","no",R,P,prog("","acme"))
c("mover left behind","no",R,P,prog("legacy","acme"))
c("nested mover left behind","no",R,N,prog("legacy::in","acme"))
c("nested mover up to acme","no",R,N,prog("acme","acme"))
O=ns("acme",W+" int q();")+ns("legacy","int m() { return acme::w(1); }")+"int main() { return legacy::m(); }\n"
O2=O.replace("legacy","acme")
c("owned in acme before, stays there","ok",R,O,O2)
c("the same with an ordinary function","-",R,O.replace('extern "C" ',''),O2.replace('extern "C" ',''))
c("the same, `existing acme::w(int)`","-",R+"existing acme::w(int)\n",O.replace('extern "C" ',''),O2.replace('extern "C" ',''))
c("the same, extern C, `existing acme::w(int)`","-",R+"existing acme::w(int)\n",O,O2)
c("owned in acme before, to beta","no",R,O,prog("beta","acme",extra="namespace acme { int q(); }\n").replace("namespace beta { int z(); }\n","",1))
G=ns("",W)+"namespace beta { int z(); }\n"+ns("legacy","int m() { return ::w(1); }")+"int main() { return legacy::m(); }\n"
c("global, stays","ok",R,G,G.replace("legacy","acme"))
c("global, into acme","no",R,G,prog("acme","acme"))
c("own line legacy::w => acme::w","?","relocate legacy::w(int) => acme::w\n",prog("legacy","legacy",extra="namespace acme { int q(); }\n"),prog("acme","legacy",extra="namespace acme { int q(); }\n"))
c("own line, but to beta","no","relocate legacy::w(int) => acme::w\n",prog("legacy","legacy",extra="namespace acme { int q(); }\n"),prog("beta","legacy",extra="namespace acme { int q(); }\n"))
PD=prog("legacy","legacy",extra=ns("legacy",D))
c("two declarations move","ok",R,PD,prog("acme","acme",extra=ns("acme",D)))
c("two declarations, one left","no",R,PD,prog("acme","acme",extra=ns("legacy",D)))
c("two declarations, both to beta","no",R,PD,prog("beta","acme",extra=ns("beta",D)))
c("redeclaration added, same namespace","?",R,P,prog("acme","acme",extra=ns("acme",D)))
c("redeclaration added in beta","no",R,P,prog("acme","acme",extra=ns("beta",D)))
c("redeclaration added in legacy","no",R,P,prog("acme","acme",extra=ns("legacy",D)))
c("declaration in beta removed","no",R,prog("legacy","legacy",extra=ns("beta",D)),prog("acme","acme"))
c("declaration beta -> gamma","no",R,prog("legacy","legacy",extra=ns("beta",D)+"namespace gamma { int y(); }\n"),prog("acme","acme",extra=ns("gamma",D)+"namespace gamma { int y(); }\n"))
E='extern "C" constexpr int e(int%s'
def two(a,b,m): # a: body in first
    d=E%");"; f=E%" a) { return a; }"
    return ns("one",f if a else d)+ns("two",d if a else f)+ns(m,"template<class T, int V = two::e(T{7})> int p(int) { return 1; } template<class T> int p(...) { return 2; } int m() { return p<int>(0); }")+f"int main() {{ return {m}::m(); }}\n"
c("definition and declaration change places","no",R,two(0,0,"legacy"),two(1,0,"acme"))
def fr(h,m): return "namespace beta { int z(); }\n"+f"namespace other {{ extern \"C\" {{ class K {{ int n = 1; friend int hv(K *); }}; }} }}\n"+ns(h,'extern "C" int hv(other::K *k) { return k->n; }')+ns(m,"int moves();")+f"int main() {{ other::K k; return {h}::hv(&k); }}\n"
c("friend in other, definition to beta","no",R,fr("other","legacy"),fr("beta","acme"))
def fr2(k,m): return "namespace beta { int z(); }\n"+f"namespace {k} {{ extern \"C\" {{ class K {{ int n = 1; friend int hv(K *); }}; }} }}\n"+ns(k,'extern "C" int hv(K *k) { return k->n; }')+ns(m,"int mm();")+f"int main() {{ {k}::K k; return {k}::hv(&k); }}\n"
c("friend and definition move","ok",R,fr2("legacy","legacy"),fr2("acme","acme"))
def us(h,m): return "namespace beta { int z(); }\n"+ns(h,W)+ns(m,f"using {h}::w; int m() {{ return w(1); }}")+f"int main() {{ return {m}::m(); }}\n"
c("using-declaration of a third namespace moves","ok",R,us("other","legacy"),us("other","acme"))
c("the same, target to beta","no",R,us("other","legacy"),us("beta","acme"))
def cc(h,m): return prog(h,m,w='extern "C" { extern "C++" { int w(int a) { return a; } } }')
c('extern "C++" in "C": moves',"ok",R,cc("legacy","legacy"),cc("acme","acme"))
c('extern "C++" in "C": to beta',"no",R,cc("legacy","legacy"),cc("beta","acme"))
c('extern "C++" in "C": stayer to beta',"no",S,cc("legacy","legacy"),cc("beta","acme"))
def ro(m,h="legacy"): return {"dep/d.h":f"#pragma once\nnamespace legacy {{ {D} }}\n","a.cpp":'#include "dep/d.h"\n'+ns(h,W)+ns(m,f"int m() {{ return {h or ''}::w(1); }}")+f"int main() {{ return {m}::m(); }}\n"}
c("read-only declares, definition stays","ok",S,ro("legacy"),ro("acme"))
c("read-only declares, definition moves","no",R,ro("legacy"),ro("acme","acme"))
def ro2(m): return {"dep/d.h":f"#pragma once\nnamespace legacy {{ {D} }}\n","a.cpp":'#include "dep/d.h"\n'+ns(m,"int m() { return legacy::w(1); }")+f"int main() {{ return {m}::m(); }}\n"}
c("read-only only","ok",R,ro2("legacy"),ro2("acme"))
def bl(m): return ns(m,"int m() { extern \"C\" int w(int); return w(1); }") if 0 else 'extern "C" {\n'+ns(m,"int m() { int w(int); return w(1); }")+"}\n"+f"int main() {{ return {m}::m(); }}\n"
c("block scope only, moves","ok",R,bl("legacy"),bl("acme"))
c("X owned in acme before, stays; existing acme::q","ok",R+"existing acme::q()\n",O,O2)
c("X owned in acme before, stays; existing acme","ok",R+"existing acme\n",O,O2)
c("X owned in acme before, to beta; existing q","no",R+"existing acme::q()\n",O,"namespace beta { "+W+" }\nnamespace acme { int q(); }\nnamespace acme { int m() { return beta::w(1); } }\nint main() { return acme::m(); }\n")
c("X legacy's mover joins acme (owned decl there)","no",R+"existing acme::q()\n",ns("acme",D+" int q();")+P,ns("acme",D+" int q();")+prog("acme","acme"))
def clo(m,a,b):
    return ns(m,f'extern "C" int hv(int a = {a}); int g() {{ return hv(); }}')+ns("other",f'extern "C" int hv(int a = {b}); int h() {{ return hv(); }}')+ns(m,'extern "C" int hv(int a) { return a; }')+f"int main() {{ return {m}::g()*10+other::h(); }}\n"
L="[] { return %d; }()"
c("F2 plain defaults","ok",R,clo("legacy","5","7"),clo("acme","5","7"))
c("F2 closures in both","ok",R,clo("legacy",L%5,L%7),clo("acme",L%5,L%7))
c("F2 closure in the first only","ok",R,clo("legacy",L%5,"7"),clo("acme",L%5,"7"))
c("F2 closure in the second only","ok",R,clo("legacy","5",L%7),clo("acme","5",L%7))
c("F2 second closure's body changed","no",R,clo("legacy",L%5,L%7),clo("acme",L%5,L%8))
c("F2 first closure's body changed","no",R,clo("legacy",L%5,L%7),clo("acme",L%6,L%7))
c("F2 bodies swapped","no",R,clo("legacy",L%5,L%7),clo("acme",L%7,L%5))
OUT=os.path.dirname(os.path.abspath(__file__))+"/w"
def run(b,tag,rule,pre,post,std):
    d=f"{OUT}/{tag}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d)
    ro=[]
    for x,t in (("pre",pre),("post",post)):
        t=t if isinstance(t,dict) else {"a.cpp":t}
        for f,s in t.items():
            os.makedirs(os.path.dirname(f"{d}/{x}/{f}"),exist_ok=True); open(f"{d}/{x}/{f}","w").write(s)
        if "dep/d.h" in t and x=="pre": ro=["--readonly",f"{d}/pre/dep"]
    for x in("pre","post"):
        if subprocess.run(["clang++-19",f"-std={std}","-fsyntax-only","-w",f"-I{d}/{x}",f"{d}/{x}/a.cpp"],capture_output=True).returncode: return f"CLANG REFUSES {x}"
    open(d+"/r.txt","w").write(rule)
    json.dump([{"directory":d,"file":f"{d}/pre/a.cpp","arguments":["clang++",f"-std={std}",f"-I{d}/pre","-c",f"{d}/pre/a.cpp"]}],open(d+"/cdb.json","w"))
    def s(*a): return subprocess.run([b,*a],cwd=d,capture_output=True,text=True,env={**os.environ,"SLIP_HARNESS":"1"})
    o=s("parse","--db","cdb.json","--store","st","-j","1")
    pl=[l[5:].strip() for l in o.stdout.splitlines() if l.startswith("plan ")]
    if not pl: return "parse: "+(o.stdout+o.stderr)[-200:]
    im=["--root",d+"/pre","--post",d+"/post"]
    o=s("declare","--plan",pl[0],"--store","st","--from","r.txt","--out","d.decl","--owned",d+"/pre",*ro,*im)
    if o.returncode: return "declare: "+(o.stdout+o.stderr).strip().splitlines()[-1][:150]
    note=" [unwritten]" if "unwritten" in (o.stdout+o.stderr) else ""
    o=s("verify","--plan",pl[0],"--store","st","--round","1","--declared","d.decl","-j","1",*im)
    open(d+"/out","w").write(o.stdout+o.stderr)
    l=o.stdout.strip().splitlines()[-1].replace("verdict ","")
    why=[x for x in o.stdout.splitlines() if x.startswith(("finding","kept unfit","stale")) or " unfit " in x][:1]
    return l+note+("" if l.startswith("verified") else "  | "+(why[0][:90] if why else "?"))
for i,(n,w,r,a,b) in enumerate(C):
    if len(sys.argv)>4 and sys.argv[4] not in n: continue
    for k in B: print(f"{i:2} {n:48} want {w:3} {k} {run(B[k],f'{i}-{k}',r,a,b,sys.argv[3])}",flush=True)
