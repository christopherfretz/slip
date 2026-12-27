#!/usr/bin/env python3
"""readers.py SLIP WORK: one program per reader of the declaration, no flag against --closed-world. C++20; values by clang++-19 and g++-14"""
import json,os,pathlib,shutil,subprocess,sys
UN=True; SLIP,W=sys.argv[1],pathlib.Path(sys.argv[2]); shutil.rmtree(W,ignore_errors=True); W.mkdir(parents=True)
def sh(a,cwd): return subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,env={**os.environ,"SLIP_HARNESS":"1"})
def put(r,fs):
    for p,t in fs.items(): q=r/p; q.parent.mkdir(parents=True,exist_ok=True); q.write_text(t)
def db(r,us,name="cdb.json"):
    (r/name).write_text(json.dumps([{"directory":str(r/"s"),"file":str(r/"s"/u),"arguments":["clang++-19","-std=c++20",*f,"-c",str(r/"s"/u)]} for u,*f in us]))
def value(r,srcs):
    o=[]
    for cc in ("clang++-19","g++-14"):
        c=sh([cc,"-w","-std=c++20","-o",r/"x",*srcs],r); o.append(str(sh([r/"x"],r).returncode) if c.returncode==0 else "does not compile: "+(c.stderr.split("error:")+[""])[1][:80].strip())
    return "/".join(o)
def g(d,*ks):
    for k in ks: d=(d or {}).get(k)
    return d
PRE='#pragma once\n#include "dep.h"\nnamespace legacy {\ninline int f(int) { return 1; }\ntemplate <class T> int g(T t) { return f(t); }\n}\n'
POST='#pragma once\n#include "dep.h"\nnamespace acme {\ntemplate <class T> int g(T t) { return f(t); }\ninline int f(int) { return 1; }\n}\n'
OUT='#include "h.h"\nint main() { return %s::g(1); }\n'
def world(r,closed,extra=()): 
    p=sh([SLIP,"plan","--db","cdb.json","--store","st"+closed,*(["--closed-world"] if closed else [])],r); return [l.split()[1] for l in p.stdout.splitlines() if l.startswith("plan ")][0],p
def verify(name,fs,units,decl="",flags=(),listing=True):
    r=W/name; put(r,fs); db(r,units); (r/"rules").write_text("relocate legacy => :: acme\n"+decl)
    for closed in ("","closed"):
        st="st"+closed; pid,p=world(r,closed)
        q=sh([SLIP,"parse","--plan",pid,"--store",st,"-j","2"],r)
        d=sh([SLIP,"declare","--plan",pid,"--store",st,"--from","rules","--out","d"+closed,"--root",r/"s","--post",r/"post","--owned",r/"s","--readonly",r/"s/dep.h"],r)
        v=sh([SLIP,"verify","--plan",pid,"--store",st,"-j","2","--root",r/"s","--post",r/"post","--declared","d"+closed,"--report","r"+closed+".json",*flags],r)
        (r/("out"+closed)).write_text("\n".join(x.stdout+x.stderr for x in (p,q,d,v)))
        j=json.loads((r/f"r{closed}.json").read_text()) if (r/f"r{closed}.json").exists() else {}
        print(f"{name} | verify | {closed or 'no flag'} | exit {v.returncode} | verdict {g(j,'verdict')} | outcome {g(j,'outcome_verdict')} | verified {g(j,'observers','verified')} by_outcome {g(j,'observers','verified_by_outcome')} strict {g(j,'observers','strict_verified')} of {g(j,'observers','selected')} | findings {g(j,'findings','total') if isinstance(g(j,'findings'),dict) else len(g(j,'findings') or [])} | unwitnessed {[x.get('name') for x in g(j,'patterns','unwitnessed') or []]} | effective {g(j,'closed_world_effective')}",(d.stderr+v.stderr)[-200:] if not j else "")
def run(name,fs,units,out,extra=(),modes=("--judged-control","--judge-rounds","40"),show=lambda s:""):
    r=W/name; put(r,fs); db(r,units); before=value(r,[r/"s"/x for x in out])
    for closed in ("","closed"):
        k=closed or "open"
        m=sh([SLIP,"migrate","run","--from","legacy","--to","acme","-j","1",*modes,*extra,*(["--closed-world"] if closed else []),"--db","cdb.json","--owned",r/"s","--readonly",r/"s/dep.h",*(["--unobserved",r/"s"/out[-1]] if UN and len(out)>1 else []),"--store","m"+k,"--summary",k+".json","--patch",k+".patch","--vfs",k+".vfs","--relative-to",r/"s"],r)
        (r/(k+".txt")).write_text(m.stdout+m.stderr); s=json.loads((r/(k+".json")).read_text()) if (r/(k+".json")).exists() else {}
        t=(r/(k+".patch")).read_text() if (r/(k+".patch")).exists() else ""; after="nothing published"
        if t.strip():
            p=r/("p"+k); shutil.copytree(r/"s",p)
            for d in json.loads((r/(k+".vfs")).read_text())["roots"]:
                for f in d["contents"]: shutil.copyfile(f["external-contents"],p/pathlib.Path(d["name"]).relative_to(r/"s")/f["name"])
            q=p/out[-1]; q.write_text(q.read_text().replace("legacy::g(","acme::g(") if "USER" in q.read_text() else q.read_text())
            after=value(r,[p/x for x in out])
        print(f"{name} | migrate run | {closed or 'no flag'} | exit {m.returncode} | {before} -> {after} | {s.get('stop_reason')} | summary closed_world {s.get('closed_world')} | {show(s)}",m.stderr[-300:] if not s else "")
dep='#pragma once\ninline int f(long) { return 3; }\n'
A='#include "h.h"\n'
print("outside build, by hand:",(lambda r:(put(r,{"s/dep.h":dep,"s/h.h":PRE,"s/o.cpp":OUT%"legacy","post/dep.h":dep,"post/h.h":POST,"post/o.cpp":OUT%"acme"}),value(r,[r/"s/o.cpp"])+" -> "+value(r,[r/"post/o.cpp"]))[1])(W/"hand"))
two=lambda pre,post,a:{"s/dep.h":dep,"post/dep.h":dep,"s/h.h":pre,"post/h.h":post,"s/a.cpp":a,"post/a.cpp":a}
verify("V1 header template nobody instantiates",two(PRE,POST,A),[("a.cpp",)])
verify("V1s the same, --strict-patterns",two(PRE,POST,A),[("a.cpp",)],flags=("--strict-patterns",))
M="int main() { return 0; }\n"
main=lambda h:h.replace("#pragma once\n","")+M
v2={"s/dep.h":dep,"post/dep.h":dep,"s/a.cpp":main(PRE),"post/a.cpp":main(POST)}
verify("V2 the template is in the main file",v2,[("a.cpp",)])
verify("V3 V2 and a second unit that breaks",{**v2,"s/b.cpp":"int b();\n","post/b.cpp":"int b(;\n"},[("a.cpp",),("b.cpp",)])
verify("V4 V1 and a second unit that breaks",{**two(PRE,POST,A),"s/b.cpp":"int b();\n","post/b.cpp":"int b(;\n"},[("a.cpp",),("b.cpp",)])
ok={"s/dep.h":dep,"post/dep.h":dep,"s/a.cpp":"namespace legacy { int z() { return 1; } }\n","post/a.cpp":"namespace acme { int z() { return 1; } }\n"}
verify("V5 a right move and a second unit that breaks",{**ok,"s/b.cpp":"int b();\n","post/b.cpp":"int b(;\n"},[("a.cpp",),("b.cpp",)])
verify("V6 a right move, a compile left out",ok,[("a.cpp",),("gone.cpp",)])
verify("V7 V1, a compile left out",two(PRE,POST,A),[("a.cpp",),("gone.cpp",)])
verify("V8 V2, a compile left out",v2,[("a.cpp",),("gone.cpp",)])
# the engine on V1's header: the edit keeps the declarations' places, the lookup by the argument's namespace is the difference (wp526's form)
LK='#pragma once\nnamespace legacy { struct S { const char* p; S(const char* q) : p(q) {} }; }\ntemplate <class X, class U> int pick(X, U) { return 7; }\ntemplate <class T> struct P { int run() { return pick(legacy::S("123"), T(1)); } };\n'
B='#include "h.h"\nnamespace legacy { template <class X> int pick(X, long) { return 50; } }\nint main() { return P<long>().run(); }\n'
AA='#include "h.h"\nint a() { return 0; }\n'
run("M1 lookup, instantiation outside",{"s/dep.h":dep,"s/h.h":LK,"s/a.cpp":AA,"s/b.cpp":B},[("a.cpp",)],["a.cpp","b.cpp"])
ST='#pragma once\nnamespace legacy { struct S { const char* p; S(const char* q) : p(q) {} }; }\ninline int rep(const char *, int) { return 7; }\ntemplate <unsigned long N> int rep(const char (&)[N], long) { return int(N); }\n#define ONE(x) rep(#x, x)\ntemplate <class T> T hw(legacy::S s) { return T(s.p[0]); }\ntemplate <class T> struct P { int run() { return ONE(hw<T>(legacy::S("123"))); } };\n'
run("M2 stringized argument, instantiation outside",{"s/dep.h":dep,"s/h.h":ST,"s/a.cpp":AA,"s/b.cpp":'#include "h.h"\nint main() { return P<long>().run(); }\n'},[("a.cpp",)],["a.cpp","b.cpp"])
PL='#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\nunsigned long long capacity = UINT64_MAX;\nnamespace legacy {\nint move() { return 1; }\nnamespace {\nint stay() { return 2; }\nint other() { return 3; }\n}\n}\nint main() { return legacy::move() + legacy::stay() + legacy::other(); }\n'
show=lambda s:"a5 "+json.dumps({k:g(s,'assumptions','a5',k) for k in('requested','enabled','allowed')})+" a6 closed "+str([x.get('condition_text') for x in g(s,'assumptions','a6','closed') or []])+" disabled_by "+str([x['kind'] for x in g(s,'assumptions','disabled_by') or []])
for n,x in (("P1 placement, no assumptions asked",()),("P2 placement, --placement-assumptions",("--placement-assumptions",))):
    r=W/n; put(r,{"policy":"stay legacy::(anonymous namespace)::stay()\n"})
    run(n,{"s/dep.h":dep,"s/a.cpp":PL},[("a.cpp",)],["a.cpp"],extra=("--policy",r/"policy",*x),show=show)
run("L1 placement with assumptions, a compile left out",{"policy":"stay legacy::(anonymous namespace)::stay()\n","s/dep.h":dep,"s/a.cpp":PL},[("a.cpp",),("gone.cpp",)],["a.cpp"],extra=("--policy",W/"P1 placement, no assumptions asked"/"policy","--placement-assumptions"),show=show)
