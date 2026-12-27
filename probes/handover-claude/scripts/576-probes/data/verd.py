import gzip,json,sys,collections,pickle
d=sys.argv[1]; s=json.load(gzip.open(d+'/summary.json.gz')); r=json.load(gzip.open(d+'/verify-report.json.gz'))
mv=r['migration_verdicts']; print(collections.Counter(v['verdict'] for v in mv), 'tool_kiln',s['tool_kiln'],'units',len(s['units']))
path={u['observer']:u for u in s['units']}
print('keys', [k for k in s if k.startswith('m4') is False][-60:])
print('frozen',len(s['frozen_observers']))
print('round_evidence statuses',collections.Counter(u['round0_status'] for u in s['units']))
rf=[u for u in s['units'] if u['final_refusal_reasons'] or u['refusal_reasons'] or u['frozen'] or u['round0_status']!='ok' or u['final_map_failed']]
print('units with something',len(rf))
seen=set(v['observer'] for v in mv)
for v in mv:
    if v['verdict'] not in('verified','verified_by_outcome','unchanged'):
        u=path.get(v['observer'],{}); print(json.dumps(v)[:700],'|',u.get('main_path'),u.get('final_refusal_reasons'))
print('units w/o migration verdict',[u['main_path'] for u in s['units'] if u['observer'] not in seen])
print('finding kinds',collections.Counter((g['kind'],g.get('cause')) for g in r['findings']['groups']).most_common(20))
print('stale',len(r['agreement']['stale']),json.dumps(r['agreement']['stale'])[:1500])
