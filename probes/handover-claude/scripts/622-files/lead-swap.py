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

def sw(x,y,use,k):
    m="legacy" if k==0 else "acme"
    p,q=(x,y) if k==0 else (y,x)
    return ns("one",p)+ns("two",q)+ns(m,use)+f"int main() {{ return {m}::m(); }}\n"
def SW(n,x,y,use): c(n,"no",R,sw(x,y,use,0),sw(x,y,use,1))
PK="template<class T, %s> int p(int) { return 1; } template<class T> int p(...) { return 2; } int m() { return p<int>(0); }"
SW("definition, constexpr",'extern "C" constexpr int e(int);','extern "C" constexpr int e(int a) { return a; }',PK%"int V = two::e(T{7})")
SW("definition, plain use",'extern "C" constexpr int e(int);','extern "C" constexpr int e(int a) { return a; }',"int m() { return __builtin_constant_p(two::e(7)) ? 1 : 2; }")
SW("default argument",'extern "C" int d(int, int);','extern "C" int d(int, int = 1);',PK%"class = decltype(two::d(T{}))")
SW("variable, definition",'extern "C" { extern const int k; }','extern "C" { extern const int k = 7; }',PK%"int V = two::k + sizeof(T)")
SW("variable, definition, if",'extern "C" { extern const int k; }','extern "C" { extern const int k = 7; }',"int m() { return __builtin_constant_p(two::k) ? 1 : 2; }")
SW("array bound",'extern "C" { extern int v[]; }','extern "C" { extern int v[3]; }',PK%"int V = sizeof(two::v) / sizeof(T)")
SW("const attribute",'extern "C" int f(int);','extern "C" [[gnu::const]] int f(int);',"int m() { return 1; }")
SW("deprecated",'extern "C" int f(int);','extern "C" [[deprecated]] int f(int);',"int m() { return 1; }")
SW("return type deduced noexcept in type",'extern "C" int f(int) noexcept;','extern "C" int f(int) noexcept;',"int m() { return 1; }")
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

import itertools
for i,(n,w,r,x,y) in enumerate(C):
    print("%-40s"%n, end="")
    for k in B: print("|",k,run(B[k],f"{i}-{k}",r,x,y,sys.argv[3])[:75],end=" ")
    for cc in("clang++-19","g++-13","g++-14"):
        v=[]
        for t in("pre","post"):
            d=f"{OUT}/{i}-main/{t}"; e=subprocess.run([cc,"-std="+sys.argv[3],"-O2","-w","a.cpp","-o","x"],cwd=d,capture_output=True,text=True)
            v.append(str(subprocess.run([d+"/x"]).returncode) if e.returncode==0 else "ERR")
        print("|",cc,"->".join(v),end=" ")
    print(flush=True)
