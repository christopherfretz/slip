import json,collections,os,re,sys
for n in sys.argv[1:]:
    p=f'$BUILD/788-scratch/real/{n}/q.json'
    if not os.path.exists(p): continue
    q=json.load(open(p)); print('##',n,q['stop_reason']); C=collections.Counter()
    for r in q['rounds']:
        sl=r.get('site_ladders')
        if isinstance(sl,dict):
            for b in sl['blame']:
                for x in b['refutations']:
                    e=x['evidence']
                    m=(e or {}).get('message') if isinstance(e,dict) else ''
                    if not m: m=json.dumps(e)
                    t=x['target']; C[(b['verify_round']-2**63,x['reason'],x['blame'],re.sub(r"'kw_\w+'","'kw_*'",str(m))[:170],t['path'].split('/')[-1] if isinstance(t,dict) else '')]+=1
    for k,v in sorted(C.items(),key=lambda a:(a[0][0],-a[1])): print('  ',v,k)
