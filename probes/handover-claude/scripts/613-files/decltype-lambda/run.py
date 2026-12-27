#!/usr/bin/env python3
"""run.py <std>: a lambda in decltype whose directive's namespace moves; llvm moves to mason, dep/dep.h is read-only.
A: an overload of the dependency beats the moved function. B: it beats a global one. C: B as a data member's type.
Each with a twin where the dependency's function has another name."""
import os,sys,subprocess,json,shutil
std=sys.argv[1]
DEP='namespace mason { struct Dep { int v; }; inline int %s(char) { return 50; } }\n'
H='#include "dep.h"\n'
P={
'A':H+"namespace llvm { inline int k(int) { return 7; } }\nusing L = decltype([] { using namespace llvm; return k('a'); });\nint g() { return L{}(); }\nint main() { return g(); }\n",
'B':H+"namespace llvm { inline int f() { return 0; } }\ninline int k(int) { return 7; }\nusing L = decltype([] { using namespace llvm; return k('a'); });\nint g() { return L{}(); }\nint main() { return g() + llvm::f(); }\n",
'C':H+"namespace llvm { inline int f() { return 0; } }\ninline int k(int) { return 7; }\nstruct S { decltype([] { using namespace llvm; return k('a'); }) m; };\nint g() { return S().m(); }\nint main() { return g() + llvm::f(); }\n",
}
MODES={'ordinary':('$BUILD/target/main/release/slip',[]),
'ladders':('$BUILD/target/main/release/slip',['--site-ladders','--judge-rounds','20']),
'judged':('$BUILD/target/584n/release/slip',['--judged-control','--judge-rounds','40'])}
CC=('clang++-19','g++-14')
def value(cc,root):
    r=subprocess.run([cc,'-w','-std='+std,'-Idep',root+'/m.cpp','-o','x'],capture_output=True,text=True)
    return subprocess.run(['./x']).returncode if r.returncode==0 else 'CE '+r.stderr[:160]
def rows(o):
    out=[]
    if isinstance(o,dict):
        if 'Derived' in str(o.get('kind')) or o.get('kind') in ('Changed','Indeterminate','Added','Removed'): out.append(o['kind']+' '+str(o.get('name') or o.get('entity') or o.get('key'))[:90])
        for v in o.values(): out+=rows(v)
    elif isinstance(o,list):
        for v in o: out+=rows(v)
    return out
for n,src in P.items():
  for twin in (0,1):
    for m,(slip,flags) in MODES.items():
        W=f'$BUILD/613-scratch/decl/w/{std}-{n}{"-twin" if twin else ""}-{m}'
        shutil.rmtree(W,ignore_errors=True); os.makedirs(W+'/src'); os.makedirs(W+'/dep'); os.chdir(W)
        open('dep/dep.h','w').write(DEP%('z' if twin else 'k')); open('src/m.cpp','w').write(src)
        json.dump([{'directory':W+'/src','file':W+'/src/m.cpp','arguments':['clang++-19','-std='+std,f'-I{W}/dep','-c',W+'/src/m.cpp']}],open('cdb.json','w'))
        pre=[value(c,'src') for c in CC]
        r=subprocess.run(['timeout','300',slip,'migrate','run','--from','llvm','--to','mason','-j','1',*flags,'--db','cdb.json','--owned','src','--closed-world','--store','store','--summary','s.json','--relative-to','src','--patch','p'],capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
        open('out.txt','w').write(r.stdout+r.stderr)
        pub=os.path.exists('p') and os.path.getsize('p')>0; post='-'
        if pub:
            shutil.copytree('src','img/src'); subprocess.run(['patch','-s','-p0','-d','img/src','-i',W+'/p'],check=True); post=[value(c,'img/src') for c in CC]
        s=json.load(open('s.json')) if os.path.exists('s.json') else {}
        print(f'{std} {n}{"-twin" if twin else "":5} {m:8} {"PUBLISHED" if pub else "not published"} exit={r.returncode} stop={s.get("stop_reason")} clang/g++ before={pre} after={post} rows={sorted(set(rows(s)))}',flush=True)
        shutil.rmtree('store',ignore_errors=True)
