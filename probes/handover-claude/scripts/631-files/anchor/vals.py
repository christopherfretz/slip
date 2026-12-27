import importlib,sys,subprocess,pathlib,shutil,json
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'$BUILD/619-scratch'); M=sys.argv[1]; P=importlib.import_module(M).P; B=pathlib.Path('$BUILD/631-scratch/vals')/M
def one(j):
    n,s,c=j; q=P[n]; r=[]
    for i,t in enumerate((q[1],q[2] if len(q)>2 else q[1].replace('legacy','acme'))):
        w=B/f'{n}-{s}-{c}-{i}'; w.mkdir(parents=True,exist_ok=True); (w/'m.cpp').write_text(q[0]+t)
        p=subprocess.run([c,'-std='+s,'-w','m.cpp','-o','x'],cwd=w,capture_output=True,text=True); r.append(subprocess.run([w/'x']).returncode if p.returncode==0 else 'E:'+next((l for l in p.stderr.splitlines() if 'error' in l),'')[-90:]); shutil.rmtree(w)
    return n,s,c,r
R={}
with ThreadPoolExecutor(6) as x:
    for n,s,c,r in x.map(one,[(n,s,c) for n in P for s in('c++17','c++20','c++23') for c in('clang++-19','g++-14')]): R.setdefault(n,{}).setdefault(c,[]).append(r)
for n in P:
    f=lambda c: str(R[n][c][0]) if len({str(z) for z in R[n][c]})==1 else str(R[n][c])
    print(f"{n:40} clang {f('clang++-19'):14} gcc {f('g++-14')}")
