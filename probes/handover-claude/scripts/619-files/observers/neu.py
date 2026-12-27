import sys,subprocess,os
from concurrent.futures import ThreadPoolExecutor
sys.path[:0]=['$BUILD/619-scratch/a']; sys.argv=['sm.py','zz','x','ver','none']; exec(open('$BUILD/619-scratch/a/sm.py').read().split('jobs=[')[0])
P=load('fail'); L='struct Later;'; LC='struct Later { };'
def n(name,*reps,s='sa-'):
    d,p=P[s+name]; dd,pp=d,p
    for a,b in reps:
        assert a in d+p,(name,a); dd=dd.replace(a,b); pp=pp.replace(a,b)
    return (d,p),(dd,pp)
CO=((LC,''),(L,'struct Later;struct Later{};'))
def co(name):
    d,p=P['sa-'+name]; return (d,p),(d.replace(L,LC),p.replace(LC,''))
V={k:co(k) for k in P and [x[3:] for x in P if x.startswith('sa-cache') and 'adl_later' not in x]}
V['cache_adl_later']=((lambda d,p:((d,p),(d.replace('struct Q : P { };','struct Q : P { }; inline int pick(Q) { return 7; }'),p.replace('inline int pick(Q) { return 7; }',''))))(*P['sa-cache_adl_later']))
V['start_address']=(P['sa-start_address'],(P['sa-start_address'][0]+'template int vt<int>; template int vt<long>;\n',P['sa-start_address'][1]))
V['start_section']=(P['sa-start_section'],(P['sa-start_section'][0].replace('__attribute__((section("regset"), used))','__attribute__((section("regset"), used)) constinit').replace('sizeof(T) == 4 ? 7 : 50','7'),P['sa-start_section'][1]))
for k in('start_ctorattr','start_mixed'): V[k]=n(k,('__attribute__((constructor)) ',''))
V['start_destructor']=n('start_destructor',('__attribute__((destructor)) ',''))
V['start_dtor']=n('start_dtor',(' _exit(50);',' _exit(n);'))
def run(j):
    k,i,(d,p)=j; w=pathlib.Path(f'$BUILD/619-scratch/obs/w_{k}_{i}'); r=[]
    for q in('s','post'): (w/q).mkdir(parents=True,exist_ok=True)
    (w/'dep').mkdir(exist_ok=True); (w/'dep/d.h').write_text(d); (w/'s/m.cpp').write_text('#include "d.h"\n'+p); (w/'post/m.cpp').write_text('#include "d.h"\n'+p.replace('legacy','acme'))
    o={c:[val(w,q,c,'c++20') for q in('s','post')] for c in('clang++-19','g++-14')}; shutil.rmtree(w); return k,i,o
with ThreadPoolExecutor(6) as e:
    for k,i,o in e.map(run,[(k,i,v) for k,(a,b) in V.items() for i,v in(('as is',a),('neutral',b))]): print(k,i,o)
