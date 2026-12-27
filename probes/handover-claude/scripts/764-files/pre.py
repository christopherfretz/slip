import subprocess as sp,os
B='$BUILD/764-scratch/pre'; T='std::enable_if_t<detail::Info<X>::value == 4, int>'; TI=T.replace('X','int')
def w(d,F):
    os.makedirs(d+'/dep',exist_ok=True); os.makedirs(d+'/../lib',exist_ok=True)
    for f,x in F.items(): open(d+'/'+f,'w').write(x)
P='#pragma once\n#include <type_traits>\nnamespace legacy { namespace md {\nnamespace detail { template <class V> struct Info { static const int value = 4; }; }\n} }\n'
for kind in('extern template','inline'):
    if kind=='inline': K=f'template <class X> inline {T} kas(int m) {{ static int n = 0; return n += m; }}'; L='#include "dep/k.h"\nint other() { return legacy::md::kas<int>(5); }\n'
    else: K=f'template <class X> {T} kas(int m);\nextern template {TI} kas<int>(int);'; L=f'#include "dep/k.h"\nnamespace legacy {{ namespace md {{\ntemplate <class X> {T} kas(int m) {{ static int n = 0; return n += m; }}\ntemplate {TI} kas<int>(int);\n}} }}\nint other() {{ return legacy::md::kas<int>(5); }}\n'
    F={'dep/dep.h':P,'dep/k.h':'#pragma once\n#include "dep.h"\nnamespace legacy { namespace md {\n'+K+'\n} }\nint other();\n','../lib/lib.cpp':L,
     'has.h':f'#pragma once\n#include "dep/dep.h"\nnamespace legacy {{ namespace md {{\ntemplate <class X> inline int has(int m) {{ using R = {T}; return R(1) + m; }}\n}} }}\n',
     'm.cpp':'#include "has.h"\n#include "dep/k.h"\nint main() { other(); return legacy::md::has<int>(3) + legacy::md::kas<int>(2); }\n'}
    d=B+'/'+kind.split()[0]; w(d+'/src',F)
    import json,shutil
    s=d+'/src'; json.dump([{'directory':s,'file':s+'/m.cpp','arguments':['clang++-19','-std=c++20','-I'+s,'-c',s+'/m.cpp']}],open(d+'/db.json','w'))
    for m,a in(('ordinary',[]),('ladders',['--site-ladders','--judge-rounds','20']),('engine',['--judged-control','--judge-rounds','40'])):
        i=d+'/'+m; shutil.rmtree(i,ignore_errors=True); shutil.rmtree(d+'/st',ignore_errors=True); shutil.copytree(s,i)
        env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO','SLIP_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
        if os.path.exists(d+'/p'): os.remove(d+'/p')
        sp.run(['$BUILD/764-scratch/slip-main-daaebf90b6','migrate','run','--from','legacy','--to','acme','-j','1','--closed-world',*a,'--db',d+'/db.json','--owned',s,'--readonly',s+'/dep','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p'],env=env,capture_output=True)
        st=json.load(open(d+'/q'))['stop_reason']
        if not(os.path.exists(d+'/p') and os.path.getsize(d+'/p')): print(kind,m,st,'nothing'); continue
        sp.run(['patch','-s','-p0','-i',d+'/p'],cwd=i,check=True); o=[]
        for c in('clang++-19','clang++-22','g++-13','g++-14'):
            sp.run([c,'-std=c++20','-w','-I'+s,'-c',d+'/lib/lib.cpp','-o',d+'/lib.o'],check=True)
            v=[]
            for t in(s,i):
                r=sp.run([c,'-std=c++20','-w','-I'+t,t+'/m.cpp',d+'/lib.o','-o',d+'/x'],capture_output=True,text=True)
                v.append(str(sp.run([d+'/x']).returncode) if r.returncode==0 else 'NO LINK' if 'undefined' in r.stderr else r.stderr[:200])
            o.append(c+' '+' -> '.join(v))
        print(kind,m,st,'|',' | '.join(o),flush=True)
