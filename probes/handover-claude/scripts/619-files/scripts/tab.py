import json,sys,collections
for f in sys.argv[1:]:
    T=collections.defaultdict(collections.Counter); N=collections.defaultdict(list)
    for l in open(f+'.jsonl'):
        r=json.loads(l); w=any(a!=b for a,b in r['val'].values()); g=r['name'].startswith('beside')
        for k,v in r.items():
            if isinstance(v,dict) and 'acc' in v:
                T[k[:-3]][('wrong' if w else 'right')+(' beside' if g else ''),v['acc']]+=1
                if w and v['acc'] in('strict','by_outcome'): N[k[:-3],g].append(r['name']+r['std'][3:])
    print('==',f)
    for k,c in T.items(): print('  ',k,', '.join(f'{a[0]} {a[1]} {n}' for a,n in sorted(c.items())))
    for k,n in N.items(): print('     acc wrong',k,len(n),' '.join(n)[:1500])
