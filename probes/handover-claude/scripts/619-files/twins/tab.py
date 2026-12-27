import json,sys
M=sys.argv[1]; S=sys.argv[2].split(',')
for l in open(f'$BUILD/619-scratch/{M}.jsonl'):
    r=json.loads(l); o={}
    for s in S:
        x=json.load(open(f"$BUILD/619-scratch/t/{M}/{r['name']}-{r['std']}/rep-{s}.json")) if r[s]['verdict']!='NOREP' else None
        o[s]='NOREP '+str(r[s]['f'])[-150:] if x is None else 'ACCEPTED' if x['verdict']=='verified' else 'BYOUT' if x['observers']['verified_by_outcome'] else 'refused %d+%d'%(sum('indet' not in f[0] for f in r[s]['f']),sum('indet' in f[0] for f in r[s]['f']))
    w=any(r[c][0]!=r[c][1] for c in('clang++-19','g++-14')); print('WRONG' if w else 'right',r['name'],r['std'],r['clang++-19'],r['g++-14'],o)
