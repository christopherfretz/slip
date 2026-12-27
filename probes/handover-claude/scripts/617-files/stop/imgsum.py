import json,collections,re,pathlib
R=[json.loads(l) for l in open('$BUILD/617-scratch/img-all.jsonl')]
g=lambda b:'dtor' if b=='out_dtor' else 'vla' if b.startswith('out_vla') else 'closure'
c=collections.Counter(); sam={}
for r in R:
    d=pathlib.Path('$BUILD/617-scratch/img/all')/(''.join(x if x.isalnum() else '_' for x in r['name']+r['std'])+'ord')
    j=json.load(open(d/'r.json')); G=j['findings']['groups']; ob=j['observers']
    kinds=tuple(sorted({x['kind'] for x in G})); ca=tuple(sorted({x.get('cause') or '' for x in G})); eq=all(x.get('pre')==x.get('post') and x.get('pre') for x in G)
    k=(g(r['name'].split('|')[1]),j['verdict'],'stays' if r['stays'] else 'moves',kinds,ca,'digests equal' if eq else 'DIFFER','trunc' if j['findings']['total']!=len(G) else '','obs',ob['plan'],'mism',ob['mismatch'],'ind_only',ob['indeterminate_only'])
    c[k]+=1; sam[k]=r['name']+r['std']
for k,v in c.most_common(): print(v,*k,'e.g.',sam[k])
