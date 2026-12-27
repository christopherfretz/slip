import x616c,subprocess
from concurrent.futures import ThreadPoolExecutor
def one(a):
    std,cc,n,pr=a; t=(x616c.PROBE[n] if pr else x616c.P[n][1]['a.cpp']); o=f'$BUILD/616-scratch/x/p{std}{cc}{n}{pr}'; r=[]
    for s in (t,t.replace('llvm::sys {','llvm::msys {')):
        p=subprocess.run([cc,'-w','-std='+std,'-x','c++','-','-o',o],input=s,capture_output=True,text=True)
        r.append(subprocess.run([o]).returncode if not p.returncode else p.stderr[:200])
    return std,cc,n,pr,r
bad=0
with ThreadPoolExecutor(6) as ex:
    for std,cc,n,pr,r in ex.map(one,[(s,c,n,pr) for s in ('c++17','c++20','c++23') for c in ('clang++-19','g++-14') for n in x616c.P for pr in (0,1)]):
        if r!=[7,50 if pr and not n.endswith('.r') else 7]: print(std,cc,n,'probe' if pr else 'plain',r); bad+=1
print('checked, off',bad)
