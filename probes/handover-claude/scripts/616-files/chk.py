import sys,importlib,subprocess
P=importlib.import_module(sys.argv[1]).P
from concurrent.futures import ThreadPoolExecutor
def one(a):
    std,cc,n=a; o=f'$BUILD/616-scratch/x/{std}{cc}{n}'
    p=subprocess.run([cc,'-w','-std='+std,'-x','c++','-','-o',o],input=P[n][1]['a.cpp'],capture_output=True,text=True)
    v=subprocess.run([o]).returncode if not p.returncode else p.stderr[:300]
    t=P[n][1]['a.cpp'].replace('llvm::sys {','llvm::msys {')
    q=subprocess.run([cc,'-w','-std='+std,'-x','c++','-','-o',o],input=t,capture_output=True,text=True)
    w=subprocess.run([o]).returncode if not q.returncode else q.stderr[:300]
    return std,cc,n,v,w
with ThreadPoolExecutor(8) as ex:
    for std,cc,n,v,w in ex.map(one,[(s,c,n) for s in ('c++17','c++20','c++23') for c in ('clang++-19','g++') for n in P]):
        if v!=7 or w!=(7 if n.endswith('.r') else 50): print(std,cc,n,v,w)
