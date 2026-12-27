import json,collections as C
O={}
for f in('Cw','Cr'):
    for l in open(f'$BUILD/hdr-scratch/eng-{f}.jsonl'): r=json.loads(l); O[r['set'],r['name']]=r
k=lambda r:(str(r['stop'])[:40],r['pub'],bool(r['equal']),json.dumps(r.get('val')))
n=0; D=C.defaultdict(list)
for l in open('$BUILD/755-scratch/toole/eng-E.jsonl'):
    r=json.loads(l); n+=1; a,b=k(O[r['set'],r['name']]),k(r)
    if a!=b: D[a[:3]+(bool(O[r['set'],r['name']].get('changed')),'->')+b[:3]+(bool(r.get('changed')),r['want'])].append(r['set']+' '+r['name'])
print('programs',n,'of',len(O),'other than tool C',sum(map(len,D.values())))
for x,y in sorted(D.items(),key=lambda x:-len(x[1])): print(len(y),x,y[:6])
import sys; sys.exit(0 if n==len(O)==2471 and not D else 1)
