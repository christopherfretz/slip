# cf.py <slip> <file...>: runs the case files, as the Rust test does. Prints got per case.
import sys,os,subprocess,shutil,json
B=sys.argv[1]; stds=os.environ.get("STDS","c++17,c++20,c++23").split(","); O=f"$BUILD/622-scratch/homes/cf-{os.path.basename(B)}"
bad=0
for fn in sys.argv[2:]:
  for case in open(fn).read().split("=== ")[1:]:
    parts=case.split("--- "); name,want=parts[0].strip().split("\nwant "); f=dict(p.split("\n",1) for p in parts[1:])
    d=O+"/"+"".join(c if c.isalnum() else "-" for c in name); shutil.rmtree(d,ignore_errors=True)
    for t in("s","post"):
        os.makedirs(d+f"/{t}/dep")
        if "dep" in f: open(d+f"/{t}/dep/d.h","w").write(f["dep"])
    open(d+"/s/a.cpp","w").write(f["pre"]); open(d+"/post/a.cpp","w").write(f["post"]); open(d+"/r.txt","w").write(f["rule"])
    for t in("s","post"):
        for s in stds:
            for cc in("clang++-19","g++-14"):
                r=subprocess.run([cc,"-std="+s,"-fsyntax-only","-w","a.cpp"],cwd=d+"/"+t,capture_output=True,text=True)
                if r.returncode: print("REFUSED BY",cc,s,t,name,r.stderr[:300])
    json.dump([{"directory":d+"/s","file":"a.cpp","command":f"clang++ -std={s} -c a.cpp"} for s in stds],open(d+"/cdb.json","w"))
    def s(*a): return subprocess.run([B,*a],cwd=d,capture_output=True,text=True,env={**os.environ,"SLIP_HARNESS":"1"})
    o=s("parse","--db","cdb.json","--store","st","-j","2")
    pl=[l[5:].strip() for l in o.stdout.splitlines() if l.startswith("plan ")][0]; im=["--root",d+"/s","--post",d+"/post"]
    o=s("declare","--plan",pl,"--store","st","--from","r.txt","--out","d.decl","--owned",d+"/s",*(["--readonly",d+"/s/dep"] if "dep" in f else []),*im)
    if o.returncode: got="refused" if ": refused: " in o.stderr else o.stderr
    else:
        o=s("verify","--plan",pl,"--store","st","--round","1","--declared","d.decl","-j","2",*im); open(d+"/out","w").write(o.stdout+o.stderr)
        l=o.stdout.strip().splitlines(); ch=[x.split(" observers ")[1] for x in l if x.startswith("finding changed ")]; stale=[x for x in l if x.startswith("stale ")]
        n=len(stds); ok=l[-1]=="verdict verified"
        got="verified" if ok else ("changed "+ch[0][len(str(n))+1:] if ch and ch[0].startswith(f"{n} ") else l[-1]+" "+" / ".join(ch+stale))
    if got!=want: bad+=1
    print("  " if got==want else "* ",f"{name:55} want {want:30} got {got}",flush=True)
print("bad",bad)
