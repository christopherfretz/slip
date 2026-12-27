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
U='template<class T> int s = 1; template<class T> int s<T[]> = 2; int m() { return s<decltype(two::v)>; }'
G='int n; '
SW("array bound, type",'extern "C" { extern int v[]; }','extern "C" { extern int v[3]; }',U)
SW("gnu::const, two calls",'extern "C" int f(int);','extern "C" [[gnu::const]] int f(int);',"int m() { return two::f(1) + two::f(1); }")
SW("gnu::weak, address",'extern "C" int f(int);','extern "C" [[gnu::weak]] int f(int);',"int m() { return two::f ? 1 : 2; }")
SW("aligned",'extern "C" { extern int v; }','extern "C" { extern int v __attribute__((aligned(16))); }',"int m() { return __alignof__(two::v); }")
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
    def val(t):
        o=[]
        for cc in("g++-13","g++-14","clang++-19"):
            open(OUT+"/v.cpp","w").write(t); open(OUT+"/f.cpp","w").write('extern "C" int f(int a){static int n; return ++n;}')
            e=subprocess.run([cc,"-std="+sys.argv[3],"-O2","-w",OUT+"/v.cpp",*([OUT+"/f.cpp"] if "f(1)" in t else []),"-o",OUT+"/v"],capture_output=True)
            o.append(str(subprocess.run([OUT+"/v"]).returncode) if e.returncode==0 else "ERR")
        return "/".join(o)
    os.makedirs(OUT,exist_ok=True); print(val(x),"->",val(y),end=" ")
    for k in B: print("|",k,run(B[k],f"{i}-{k}",r,x,y,sys.argv[3])[:75],end=" ")
    for cc in("clang++-19","g++-13","g++-14"):
        v=[]
        for t in("pre","post"):
            d=f"{OUT}/{i}-main/{t}"; e=subprocess.run([cc,"-std="+sys.argv[3],"-O2","-w","a.cpp","-o","x"],cwd=d,capture_output=True,text=True)
            v.append(str(subprocess.run([d+"/x"]).returncode) if e.returncode==0 else "ERR")
        print("|",cc,"->".join(v),end=" ")
    print(flush=True)

    print()
