import subprocess,os,shutil,itertools
from concurrent.futures import ThreadPoolExecutor
I='#pragma once\n'
D={'dep/d.h':I+'namespace legacy { inline int d() { return 4; } }\n'}
A={**D,'own/u.h':None,'own/m.cpp':'namespace NEW { inline int k() { return 3; } }\n#include "u.h"\nint o();\nint main() { return k() + o(); }\n','own/n.cpp':'#include "d.h"\n#include "u.h"\nint o() { return d(); }\n'}
B={'own/s.h':I+'namespace NEW { inline int k() { return 3; } }\n','own/u.h':None,'own/m.cpp':'#include "s.h"\nnamespace app {\n#include "u.h"\ninline int f() { return k(); } }\nint o();\nint main() { return app::f() + o(); }\n','own/n.cpp':'#include "s.h"\nnamespace app2 { namespace legacy { inline int k() { return 4; } }\n#include "u.h"\ninline int f() { return k(); } }\nint o() { return app2::f(); }\n'}
# form a where the first reader reaches the dependency's part too
A2={**A,'own/m.cpp':'#include "d.h"\nnamespace NEW { inline int k() { return 3; } }\n#include "u.h"\nint o();\nint main() { return k() + o() + d() - 4; }\n'}
T={'before':'using namespace legacy;',
'left':'using namespace legacy;',
'retarget':'using namespace acme;',
'retarget rooted':'using namespace ::acme;',
'pair':'using namespace legacy; using namespace ::acme;',
'pair guarded (today)':'using namespace legacy; namespace acme { } using namespace ::acme;',
'both guarded':'namespace legacy { } using namespace legacy; namespace acme { } using namespace ::acme;',
'old guarded':'namespace legacy { } using namespace legacy; using namespace ::acme;'}
CC=('clang++-19','clang++-22','g++-13','g++-14')
def one(a):
    fn,F,t,std=a; new='legacy' if t=='before' else 'acme'
    d=f'w/{fn}-{t}-{std}'.replace(' ','_').replace('(','').replace(')',''); shutil.rmtree(d,ignore_errors=True)
    out=[];per=[]
    for p,s in F.items():
        os.makedirs(os.path.dirname(d+'/'+p),exist_ok=True); open(d+'/'+p,'w').write((s or T[t]+'\n').replace('NEW',new))
    for c in CC:
        ok=''.join(f if subprocess.run([c,f'-std=c++{std}','-pedantic-errors','-Idep','-Iown','-c',f'own/{f}.cpp','-o',f'{f}-{c}.o'],cwd=d,capture_output=True).returncode==0 else '!'+f for f in 'mn')
        if '!' in ok: out.append(ok)
        else:
            subprocess.run([c,f'm-{c}.o',f'n-{c}.o','-o','x-'+c],cwd=d,check=True); out.append(str(subprocess.run([f'./x-{c}'],cwd=d).returncode))
    return f'{fn:8} c++{std} {t:22} '+' '.join(f'{x:5}' for x in out)
with ThreadPoolExecutor(6) as e:
    for x in e.map(one,[(fn,F,t,s) for fn,F in (('a',A),('a-both',A2),('b',B)) for t in T for s in (17,20,23)]): print(x)
