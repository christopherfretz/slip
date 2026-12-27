import gzip,json,sys,collections
d=sys.argv[1]; s=json.load(gzip.open(d+'/summary.json.gz')); r=json.load(gzip.open(d+'/verify-report.json.gz'))
print('report keys',[ (k,len(v) if hasattr(v,'__len__') else v) for k,v in r.items()][:40])
last=s['rounds'][-1]
print('round keys',[(k,len(v) if hasattr(v,'__len__') else v) for k,v in last.items()])
u=[x for x in s['units'] if 'spell_rejected' in x['final_refusal_reasons']][0]; print(json.dumps(u)[:3000])
bad=[g for g in r['findings']['groups'] if g['kind'] not in('derived_indeterminate',)]
for g in bad[:30]: print(json.dumps(g)[:700])
