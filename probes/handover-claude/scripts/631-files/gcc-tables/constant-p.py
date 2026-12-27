import subprocess,os,json,shutil,sys
SL=sys.argv[1]
DEP="""#pragma once
extern int k;
template<class T> struct X{ static int m; };
template<class T> int X<T>::m=k+1;
template<class T> int g2(){ return X<T>::m; }
template<class T> int g1(){ return g2<T>(); }
template<class T> auto af(){ return X<T>::m; }
template<class T> struct C{ decltype(af<T>()) k; };
struct B{};
template<class U,class V> int hit(const U&,const V&){ return 0; }
namespace legacy{}
namespace acme{ int hit(const B&,C<int>); }
"""
S="""#include "dep/dep.h"
namespace legacy{ struct E:B{}; }
using U=decltype(hit(legacy::E{},0));
%s
int main(){ return g1<int>(); }
"""
H="int run() { return 7; }\nextern const int v;\nstatic const int m = v + 1;\nint h() { return m + 1; }\nextern const int v = 4;\n"
P={'constant_p':S%(H+'int k = __builtin_constant_p(m) ? 6 : run();'),'literal k, m stays':S%(H+'int k = 7;'),'literal k, no m':S%'int k = 7;'}
M={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','10'],'ordinary':[]}
def val(d,std):
    o=[]
    for c in('g++-13','g++-14','clang++-19'):
        e=subprocess.run([c,'-std='+std,'-w','-I.','own/a.cpp','-o','x'],cwd=d,capture_output=True)
        o.append(str(subprocess.run(['./x'],cwd=d).returncode) if e.returncode==0 else 'ERR')
    return '/'.join(o)
for n,src in P.items():
  for std in('c++17',):
    for m,a in M.items():
        d=os.path.abspath('w/'+''.join(ch for ch in n+std+m if ch.isalnum())); shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
        open(d+'/dep/dep.h','w').write(DEP); open(d+'/own/a.cpp','w').write(src)
        json.dump([{'directory':d,'file':'own/a.cpp','arguments':['clang++-19','-std='+std,'-w','-I.','-c','own/a.cpp']}],open(d+'/cdb.json','w'))
        pre=val(d,std)
        r=subprocess.run([SL,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--store','st','-j','1','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
        pub=os.path.exists(d+'/p') and os.path.getsize(d+'/p')>0
        post='-'
        if pub: subprocess.run(['patch','-p0','-s','-i','p'],cwd=d); post=val(d,std)
        print(f'{n:22} {std} {m:9} rc {r.returncode} pub {pub} g13/g14/clang {pre} -> {post}',[l.strip()[:90] for l in open(d+'/own/a.cpp') if 'decltype(hit' in l] if pub else (r.stdout+r.stderr).strip().splitlines()[-1:][0][:150],flush=True)
