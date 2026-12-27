import json,sys,collections
R=[json.loads(l) for f in sys.argv[1:] for l in open(f'$BUILD/619-scratch/a/{f}.jsonl')]
C=collections.defaultdict(collections.Counter); S=collections.defaultdict(dict); wrong=[]
for r in R:
    for k,v in r.items():
        if not isinstance(v,dict) or k=='val': continue
        a=v.get('acc') if k.endswith('ver') else ('pub' if v.get('pub') else 'none')
        C[k][a]+=1; S[k][r['name'],r['std']]=a
        if v.get('wrong'): wrong.append((k,r['name'],r['std']))
for k in C: print(k,dict(C[k]))
print('wrong',wrong)
ok=lambda a:a not in('refused','none','NOREP')
for a,b in(('n4ver','n4sver'),('r2nver','r2s4ver'),('n4ver','n4sm1-uver'),('n4ver','n4sm2-uver'),('n4ver','n4sm3-uver'),('r2nver','r2s4m3-uver'),('r2nver','r2s4m1-uver'),('r2nver','r2s4m2-uver')):
    if a in S and b in S: print(a,b,'lost',sorted(k for k in S[a] if ok(S[a][k]) and k in S[b] and not ok(S[b][k])))
