import json,pathlib,shutil,p631
R={}
for l in open('$BUILD/619-scratch/p631.jsonl'): r=json.loads(l); R[r['name'],r['std']]=r
out=pathlib.Path('$BUILD/wt/631p/probes/631'); out.mkdir(parents=True,exist_ok=True)
def ver(n,std,s):
    x=json.load(open(f'$BUILD/619-scratch/t/p631/{n}-{std}/rep-{s}.json')); return 'accepted' if x['verdict']=='verified' or x['observers']['verified_by_outcome'] else 'refused'
rows=[]
PUB=['adl_plus_bcp', 'adl_range_bcp', 'call_init', 'call_plain_bcp', 'ctor_init', 'sat_bcp', 'sat_init']
for n,(dep,pre) in p631.P.items():
    d=out/n; [(d/k).mkdir(parents=True,exist_ok=True) for k in('dep','pre','post')]
    inc='#include "d.h"\n'; (d/'dep/d.h').write_text(dep); (d/'pre/m.cpp').write_text(inc+pre); (d/'post/m.cpp').write_text(inc+pre.replace('legacy','acme'))
    v=[]; 
    for c in('clang++-19','g++-14'):
        for std in('c++20','c++23'): v.append(R[n,std][c])
    assert all(isinstance(a,int) for q in v for a in q),(n,v)
    m={s:{ver(n,std,s) for std in('c++20','c++23')} for s in('main','r')}; assert all(len(q)==1 for q in m.values()),n
    both=all(a!=b for a,b in v); src=dep+pre
    marks=[k for k,t in(('both-compilers',both),('builtin_constant_p','__builtin_constant_p' in src),('main-publishes',(n[6:] if n.startswith('plain_') else n) in PUB)) if t]
    kind='template' if n.startswith('template_') else 'non-template' if n.startswith('plain_') else 'no unsatisfied check'
    rows.append((n,kind,*[f'{a}->{b}' for a,b in v],min(m['main']),min(m['r']),' '.join(marks) or '-'))
H=('program','rejected candidate','clang 20','clang 23','gcc 20','gcc 23','verify main','with row change','marks')
W=[max(len(str(r[i])) for r in [H]+rows) for i in range(len(H))]
fmt=lambda r:'  '.join(str(x).ljust(w) for x,w in zip(r,W)).rstrip()
(out/'TABLE.txt').write_text('\n'.join([fmt(H),fmt(['-'*w for w in W])]+[fmt(r) for r in rows])+'\n')
import collections; print(len(rows),collections.Counter((r[1],r[6],r[7],'both' in r[8],'builtin' in r[8]) for r in rows))
