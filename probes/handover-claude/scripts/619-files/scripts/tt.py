import json,sys,collections
for f in sys.argv[1:]:
    G=collections.OrderedDict()
    for l in open(f'$BUILD/619-scratch/a/{f}.jsonl'):
        r=json.loads(l); d=[]
        for k,v in r.items():
            if not isinstance(v,dict) or k=='val': continue
            if 'acc' in v: d.append((k,v['acc'],json.dumps(v.get('left') or v.get('f') or v.get('err'))))
            else: d.append((k,'PUBLISHED '+('WRONG' if v.get('wrong') else 'ok') if v['pub'] else 'stop',v.get('stop'),json.dumps(v.get('val'))if v['pub'] else ''))
        G.setdefault(str(d),[]).append(r['name']+r['std'][3:])
    print('==',f)
    for k,n in G.items(): print(len(n),k[:420],'\n     ',' '.join(n)[:900])
