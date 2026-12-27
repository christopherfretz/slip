import json,sys
def find(o,k):
  if isinstance(o,dict):
    if k in o: yield o[k]
    for v in o.values(): yield from find(v,k)
  elif isinstance(o,list):
    for v in o: yield from find(v,k)
q=json.load(open(sys.argv[1]+'/q')); print(q.get('stop_reason'))
for s in find(q,'stays'):
  for x in s:
    print(' STAY',sorted({u['reason'] for u in x['units']}),[u['name'] for u in x['units']],'files',[f['why'] for f in x['files']])
    for r in x['unpublished']['readers']:
      for y in r['rows']: print('    ',y['reason'],json.dumps(y['evidence'])[:260],y['sites'])
for s in find(q,'refused_stay'): print(' REFUSED STAY',str(s)[:500])
for s in find(q,'blame'):
  if isinstance(s,list):
    for b in s: print(' img',b['verify_round'],b['counts'],[(r['reason'],(r['target']),json.dumps(r['evidence'])[:200]) for r in b['refutations']][:4])
for s in list(find(q,'sites')):
  if isinstance(s,list) and s and isinstance(s[0],dict) and 'classes' in s[0]:
    for z in s: print(' site',z['lo'],z['hi'],z['classes'],z['candidates'],z['rung'])
    break
