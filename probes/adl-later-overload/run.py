import subprocess,sys,json,os,pathlib,shutil
S,tag=sys.argv[1:3]; W=pathlib.Path("/tmp/adl-later")/tag; E={**os.environ,"SLIP_HARNESS":"1"}
A="namespace legacy { struct A {}; }\n"; F="namespace legacy { template <class T> int f(T) { return 4; } }\n"; C="namespace legacy { template <class T> int call(T x) { return f(x); } }\n"; G="namespace legacy { inline int f(A) { return 9; } }\n"; M="int main() { return legacy::call(legacy::A{}); }\n"
P={"base":(A+F+C+G+M,"stay legacy::call\nstay legacy::A\n"),"A-moves":(A+F+C+G+M,"stay legacy::call\n"),"no-policy":(A+F+C+G+M,""),"overload-first":(A+F+G+C+M,"stay legacy::call\nstay legacy::A\n")}
def sh(a): return subprocess.run([str(x) for x in a],capture_output=True,text=True,env=E)
def ex(f,cxx): 
    r=sh([cxx,"-std=c++20","-w",f,"-o",str(f)+".out"]); return "REJ "+r.stderr[:80] if r.returncode else subprocess.run([str(f)+".out"]).returncode
for n,(src,pol) in [x for x in P.items() if len(sys.argv)<4 or x[0] in sys.argv[3:]]:
  for mode in ([],["--site-ladders","--judge-rounds","10"]):
    d=W/(n+("-l" if mode else "")); shutil.rmtree(d,ignore_errors=True); (d/"src").mkdir(parents=True); f=d/"src/m.cpp"; f.write_text(src); (d/"pol").write_text(pol)
    (d/"cdb.json").write_text(json.dumps([{"directory":str(d/"src"),"file":str(f),"arguments":["/usr/bin/clang++-19","-std=c++20","-c",str(f)]}]))
    r=sh([S,"migrate","run","--db",d/"cdb.json","--from","legacy","--to","acme","--store",d/"store","--owned",d/"src","--policy",d/"pol","--summary",d/"s.json","--patch",d/"p.patch","--declared",d/"d.decl","--relative-to",d/"src","-j","1",*mode])
    s=json.loads((d/"s.json").read_text()) if (d/"s.json").exists() else {}
    shutil.copytree(d/"src",d/"post"); ap=subprocess.run(["patch","-s","-p0","-i",str(d/"p.patch")],cwd=d/"post",capture_output=True,text=True) if (d/"p.patch").stat().st_size else None
    pre,post=[(ex(x/"m.cpp","clang++-19"),ex(x/"m.cpp","g++")) for x in (d/"src",d/"post")]
    v="-"
    if ap:
      q=sh([S,"parse","-j","1","--db",d/"cdb.json","--store",d/"vs","--owned",d/"src"]); plan=[l[5:].strip() for l in q.stdout.splitlines() if l.startswith("plan ")][0]
      q=sh([S,"verify","--round","1","--findings","100","-j","1","--plan",plan,"--store",d/"vs","--declared",d/"d.decl","--root",d/"src","--post",d/"post","--report",d/"v.json"]); v=json.loads((d/"v.json").read_text())["verdict"] if (d/"v.json").exists() else q.stderr[-200:]
    g=[x.get("publication") for x in s.get("rounds",[]) if x.get("publication")]
    print(f"{n:15}{'ladders' if mode else 'ordinary':9} exit {r.returncode} {s.get('stop_reason')} pre {pre} post {post} verify {v} gate {json.dumps(g[-1])[:260] if g else None}{'   <== WRONG' if pre!=post else ''}")
