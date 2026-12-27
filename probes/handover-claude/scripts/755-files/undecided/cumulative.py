# cumulative.py <rows.jsonl> <slice rows.jsonl>: how many equal-rows readers the landed rules would accept if only the named places were decided (every other row as it is)
import sys,json,collections as C,os
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); a,s=sys.argv[1:3]
def load(p): sys.argv=['x',p,'']; g={'__name__':'t'}; exec(open(os.path.dirname(os.path.abspath(__file__))+'/table.py').read(),g); return g
g,h=load(a),load(s); R,B=g['R'],g['B']; E=[r for r in R if r['equal_rows']]; K=set().union(*h['B'].values())
n=C.Counter(p for r in R for p in B[r['reader']]); new=sorted((p for p in n if p not in K),key=lambda p:(-n[p],p)); rows=C.Counter(p for r in R for x in r['rows'] for k,c in [g['causes'](x)] if k for p in [(c[0].replace('unaccounted ',''),g['place'](x))])
print('readers accepted by equal rows',len(E),'blocking places in all 398 readers',len(n),'known from the slice',len(K&set(n)),'new',len(new)); [print('  new',n[p],rows[p],*p) for p in new]
ok=lambda D:sum(B[r['reader']]<=D for r in E)
print('nothing decided',ok(set()),'| slice places',ok(K),*[f'| + top {i} new {ok(K|set(new[:i]))}' for i in range(1,len(new)+1)])
allp=sorted(n,key=lambda p:(-n[p],p)); print('all places by readers, cumulative'); D=set()
for p in allp: D.add(p); print('  ',n[p],*p,'new' if p not in K else '','->',ok(D))
G=C.defaultdict(list)
for p in allp: G[frozenset(r['reader'] for r in R if p in B[r['reader']])].append(p)
print('groups of places that stand in exactly the same readers',len(G)); [print('  ',len(k),[q[1] for q in v]) for k,v in G.items()]
print('most frequent blocking sets'); [print('  ',c,len(k),'places') for k,c in C.Counter(frozenset(B[r['reader']]) for r in E).most_common(8)]
