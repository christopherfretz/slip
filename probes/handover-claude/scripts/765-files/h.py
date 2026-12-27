import json,subprocess as sp,os,shutil
Q=json.load(open('$BUILD/765-scratch/nd_naive.json')); L=[l.split('orig')[0].strip() for l in open('$NOTES/765-files/device-out-cxx17.txt') if ' orig ' in l][:26]
CC=('clang++-19','clang++-22','g++-13','g++-14'); base={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; base['SLIP_HARNESS']='1'
def put(d,dep,m,q):
    os.makedirs(d+'/own'); os.makedirs(d+'/dep'); n=m.split('#include "dep/')[1].split('"')[0]
    open(d+'/dep/'+n,'w').write(dep); open(d+'/own/main.cpp','w').write('#include "dep/%s"\n'%n+m)
def vals(d,std):
    o=[]
    for c in CC:
        r=sp.run([c,'-w','-std='+std,'-I'+d,d+'/own/main.cpp','-o',d+'/x'],capture_output=True); o.append(sp.run([d+'/x']).returncode if r.returncode==0 else 'CE')
    return o
seen=set()
for q in Q:
    n=q[5].split('/')[-1]+':'+q[0]
    if n not in L or n in seen: continue
    seen.add(n)
    old='template <class T> constexpr int f(T'
    k=old in q[1]; dep=q[1].replace(old,'template <class T> inline int f(T')
    res=[]
    for std in('c++17','c++23'):
        w=os.getcwd()+'/h'; shutil.rmtree(w,ignore_errors=True); put(w+'/a',dep,q[2],q); put(w+'/b',dep,q[3],q); res.append(f'{std} {vals(w+"/a",std)} -> {vals(w+"/b",std)}')
    print(n,'edited' if k else 'NOT EDITED','|',' | '.join(res),flush=True)
print(len(seen),'of',len(L))
