import json,pathlib,re,subprocess,chk631
R={}
for l in open('$BUILD/619-scratch/chk631.jsonl'): r=json.loads(l); R[r['name'],r['std']]=r
PUB={json.loads(l)['name'] for v in(20,23) for l in open(f'$BUILD/619-scratch/pub-gd-{v}.jsonl') if json.loads(l)['state']=='WRONG' and json.loads(l)['mode']=='ord'}
out=pathlib.Path('$BUILD/wt/631p/probes/631/checks'); rows=[]
def ver(n,std,s):
    x=json.load(open(f'$BUILD/619-scratch/t/chk631/{n}-{std}/rep-{s}.json'))
    if x['verdict']=='verified': return 'accepted'
    if x['observers']['verified_by_outcome']: return 'by outcome'
    return 'definite row' if any('indet' not in g['kind'] for g in x['findings']['groups']) else '+'.join(sorted({g['cause'].split()[-1] for g in x['findings']['groups']}))
for n,(dep,pre) in chk631.P.items():
    d=out/n; [(d/k).mkdir(parents=True,exist_ok=True) for k in('dep','pre','post')]; inc='#include "d.h"\n'
    (d/'dep/d.h').write_text(dep); (d/'pre/m.cpp').write_text(inc+pre); (d/'post/m.cpp').write_text(inc+pre.replace('legacy','acme'))
    v=[R[n,s][c] for c in('clang++-19','g++-14') for s in('c++20','c++23')]; assert all(isinstance(a,int) for q in v for a in q),(n,v)
    m={s:{ver(n,q,s) for q in('c++20','c++23')} for s in('main','mn')}; assert all(len(q)==1 for q in m.values()),(n,m)
    mk=[k for k,t in(('both-compilers',all(a!=b for a,b in v)),('main-publishes',n in PUB)) if t]
    rows.append((n,*[f'{a}->{b}' for a,b in v],*m['main'],*m['mn'],' '.join(mk) or '-'))
H=('program','clang 20','clang 23','gcc 20','gcc 23','verify main','account waived','marks')
W=[max(len(str(r[i])) for r in [H]+rows) for i in range(len(H))]; fmt=lambda r:'  '.join(str(x).ljust(w) for x,w in zip(r,W)).rstrip()
(out/'TABLE.txt').write_text('\n'.join([fmt(H),fmt(['-'*w for w in W])]+[fmt(r) for r in rows])+'\n')
bad=0
for r in rows:
    d=out/r[0]
    for i,(cc,std) in enumerate((('clang++-19','20'),('clang++-19','23'),('g++-14','20'),('g++-14','23'))):
        e=[]
        for s in('pre','post'): subprocess.run([cc,'-std=c++'+std,'-w','-I'+str(d/'dep'),str(d/s/'m.cpp'),'-o','$BUILD/619-scratch/chk2.exe'],check=True); e.append(str(subprocess.run(['$BUILD/619-scratch/chk2.exe']).returncode))
        bad+='->'.join(e)!=r[1+i]
import collections; print(len(rows),'mismatches',bad); [print(k,v) for k,v in sorted(collections.Counter((r[0].rsplit('_',2)[0] if r[0].count('_')>2 and not r[0].endswith('ctl') else r[0].split('_')[0],r[5],r[6],r[7]) for r in rows).items())]
