import json,sys,collections,os
d=sys.argv[1]; r=json.load(open(d+'/cols.json')); q=json.load(open(d+'/summary.json'))
obs={}
for u in q.get('units',[]): obs[u['observer']]=u['main_path']
c=collections.Counter(m['verdict'] for m in r['migration_verdicts'])
s=q.get('stayer_census',{})
print('ends',json.dumps({'stop_reason':q.get('stop_reason'),'moved':s.get('movers'),'of':(s.get('movers') or 0)+(s.get('stayers') or 0),'written':s.get('written_declarations'),'patch':os.path.getsize(d+'/patch') if os.path.exists(d+'/patch') else None}))
und=sum(v for k,v in c.items() if 'outcome' in k); ver=c.get('verified',0)
print('by verdict',dict(c))
print(f'decided by the records alone {ver} | accepted with equal undecided rows {und} | accepted only by the comparison 0 (this build has none) | held {sum(c.values())-ver-und}')
with open(d+'/cols.txt','w') as f:
    for m in sorted(r['migration_verdicts'],key=lambda m:obs.get(m['observer'],'')): f.write(f"{obs.get(m['observer'],m['observer'])}\t{m['verdict']}\t{m['reasons']}\n")
