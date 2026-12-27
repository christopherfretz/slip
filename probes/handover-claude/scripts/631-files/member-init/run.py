import subprocess,os,json,shutil,sys
SL=sys.argv[1]
DEP=open('$BUILD/631r/nsdmi/ctor-deep/src/dep/d.h').read()
A=open('$BUILD/631r/nsdmi/ctor-deep/src/m.cpp').read()
import re
A=re.sub(r'#include\s+["<][^">]*d\.h[">]','#include "dep/dep.h"',A)
P={'reported':A,'control: no S':re.sub(r'struct S\s*\{[^\n]*\n','',A)}
M={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','10'],'ordinary':[]}
def val(d,std):
    o=[]
    for c in('g++-13','g++-14','clang++-19'):
        e=subprocess.run([c,'-std='+std,'-w','-I.','own/a.cpp','-o','x'],cwd=d,capture_output=True)
        o.append(str(subprocess.run(['./x'],cwd=d).returncode) if e.returncode==0 else 'ERR')
    return '/'.join(o)
for n,src in P.items():
  for std in('c++17','c++20','c++23'):
    for m,a in M.items():
        d=os.path.abspath('w/'+''.join(ch for ch in n+std+m if ch.isalnum())); shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
        open(d+'/dep/dep.h','w').write(DEP); open(d+'/own/a.cpp','w').write(src)
        json.dump([{'directory':d,'file':'own/a.cpp','arguments':['clang++-19','-std='+std,'-w','-I.','-c','own/a.cpp']}],open(d+'/cdb.json','w'))
        pre=val(d,std)
        r=subprocess.run([SL,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--store','st','-j','1','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
        pub=os.path.exists(d+'/p') and os.path.getsize(d+'/p')>0
        post='-'
        if pub: subprocess.run(['patch','-p0','-s','-i','p'],cwd=d); post=val(d,std)
        print(f'{n:22} {std} {m:9} rc {r.returncode} pub {pub} g13/g14/clang {pre} -> {post}',[l.strip()[:90] for l in open(d+'/own/a.cpp') if 'hit(' in l or 'struct E' in l] if pub else (r.stdout+r.stderr).strip().splitlines()[-1:][0][:150],flush=True)
