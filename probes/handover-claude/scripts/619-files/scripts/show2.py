import json,sys
for f in sys.argv[1:]:
    for l in open(f'$BUILD/619-scratch/a/{f}.jsonl'):
        r=json.loads(l); print(f,r['name'],r['std'],r['val'])
        for k,v in r.items():
            if isinstance(v,dict) and k!='val': print('  ',k,v.get('acc') or ('PUB' if v.get('pub') else 'none'),v.get('left') or '',v.get('stop',''),'WRONG' if v.get('wrong') else '',[x[:90] for x in list(v.get('su',{}))[:1]],list(v.get('f',{}))[:5],v.get('err','')[:150])
