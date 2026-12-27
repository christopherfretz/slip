import pathlib,subprocess,sys
from cases import C
for n,(d,a,b,k) in C.items():
    if len(sys.argv)>1 and not n.startswith(sys.argv[1]): continue
    r=[]
    for s,t in (("pre",a),("post",b)):
        p=pathlib.Path("w/cc")/n/s; (p/"dep").mkdir(parents=True,exist_ok=True); (p/"dep/dep.h").write_text(d); (p/"a.cpp").write_text(t)
        c=subprocess.run(["clang++-19","-std=c++20","-w","-fuse-ld=lld",f"-I{p}",str(p/"a.cpp"),"-o",str(p/"x")],capture_output=True,text=True)
        r.append(str(subprocess.run([str(p/"x")]).returncode) if c.returncode==0 else "REJ "+" | ".join(l.split("error:")[1] for l in c.stderr.splitlines() if "error:" in l)[:250])
    print(n,r)
