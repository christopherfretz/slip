import json,re,collections,sys
T=collections.Counter(); out=[]; dead=set(); live=set()
for l in open('$BUILD/619-scratch/probe3/'+(sys.argv[1] if len(sys.argv)>1 else 'norow')+'.jsonl'):
    r=json.loads(l); v=r['val']; shape=r['name'].split('/',1)[1]
    g=[v[k] for k in v if k.startswith('g++')]; c=[v[k] for k in v if k.startswith('clang')]
    nb=lambda x:any('NB' in str(q) for q in x)
    ch=lambda x:any(not any('NB' in str(e) for e in q) and q[0]!=q[1] for q in x)
    gc,cc=ch(g),ch(c)
    unres=any('(unresolved)' in y and 'key=sat:C' in y for x in r['rec'].values() for y in x)
    knb=[x for x in r['rec'] if any(y.startswith('NB') for y in r['rec'][x])]
    kind=('g++ ' if gc else '')+('clang' if cc else '') or 'none'
    allnb=nb(g) and nb(c) and not(gc or cc)
    (dead if allnb else live).add(shape)
    T[kind,'failed row' if unres else 'no failed row','gNB' if nb(g) else '','cNB' if nb(c) else '','kNB' if knb else '']+=1
    if gc or cc: out.append((r['name'],kind,unres,next((re.search(r'rows=\d+.*',y)[0] for x in('a20/19',) for y in r['rec'][x] if 'key=sat:C' in y and ' rows=' in y),r['rec']['a20/19'][:1])))
for k,n in sorted(T.items()): print(n,k)
print('shapes live',len(live),'dead',len(dead-live))
for o in out: print(str(o)[:260])
