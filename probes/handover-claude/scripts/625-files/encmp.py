import json,collections
R={}
for m in ('base','targetc','nostay622'):
    for l in open(f'$BUILD/622-scratch/en-{m}.jsonl'):
        d=json.loads(l); R.setdefault((d['case'],d['std'],d['mode']),{})[m]=d
C=['clang19','gcc13','gcc14','gcc16']
v=lambda x: None if x is None else [str(x.get(c,'?'))[:50] for c in C]
cnt=collections.Counter()
for k,r in sorted(R.items()):
    for m in r: cnt[(m,k[2],k[1],r[m]['state'],str(r[m]['stop']))]+=1
for k,n in sorted(cnt.items()): print(n,k)
print('--- before not one value')
for k,r in sorted(R.items()):
    b=v(r['base']['before'])
    if k[2]=='ordinary' and len(set(b))>1: print(k[:2],b)
for a in ('targetc','nostay622'):
    print('---',a,'differs from base')
    for k,r in sorted(R.items()):
        f=lambda d:(d['state'],d['stop'],v(d['after']),d.get('plus'))
        if f(r['base'])!=f(r[a]): print(k,'BASE',f(r['base'])[:3],r['base']['verdict'],a.upper(),f(r[a])[:3],r[a]['verdict'],r[a]['err'][:1])
