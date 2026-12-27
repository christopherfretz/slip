import json,collections,sys
m=sys.argv[1]; L=lambda f:{(r['name'],r['std']):r for r in map(json.loads,open(f))}
o,n=L(f'$BUILD/609-scratch/hard-hr{m}.jsonl'),L(f'$BUILD/617-scratch/hard-u5{m}.jsonl'); print(len(o),len(n))
c=collections.Counter((k[0].split('|')[-1],o[k]['st'][:12],n[k]['st'][:12]) for k in n)
for k,v in sorted(c.items()): print(v,k)
b=collections.Counter(); 
for k in n:
    if o[k]['st']=='same' and n[k]['st']!='same': b[(k[0].split('|')[-1],k[0].split('|')[1])]+=1
print('lost by body',dict(sorted((' '.join(k),v) for k,v in b.items())))
b=collections.Counter()
for k in n:
    if n[k]['st']=='same': b[(k[0].split('|')[-1],k[0].split('|')[1])]+=1
print('published by body',dict(sorted((' '.join(k),v) for k,v in b.items())))
