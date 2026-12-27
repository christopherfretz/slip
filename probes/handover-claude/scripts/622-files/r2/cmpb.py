import json,collections
r=lambda t:{(d['case'],d['std'],d['mode']):d for d in map(json.loads,(open('$BUILD/622-scratch/'+t+'.jsonl') if __import__('os').path.exists('$BUILD/622-scratch/'+t+'.jsonl') else []))}
a,b=r('m1'),{**r('b636'),**r('b636d'),**r('b636o')}; print(len(b),'of',len(a)); G=collections.defaultdict(list)
for k,d in b.items():
    e=a.get(k)
    if e is None: print('no head',k); continue
    if (e['state'],e['stop'],e['after'],e['verdict'],e.get('plus'))!=(d['state'],d['stop'],d['after'],d['verdict'],d.get('plus')):
        G[k[0],k[2],e['state'],str(e['stop']),str(e['after']),d['state'],str(d['stop']),str(d['before']),str(d['after']),str(d['verdict'])].append(k[1])
for g,s in sorted(G.items()): print('%s %s | head %s/%s %s | B %s/%s before %s after %s %s'%g,s)
