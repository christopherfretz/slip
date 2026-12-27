import json,sys
for d in sys.argv[1:]:
  print('##',d)
  try: q=json.load(open(f'$BUILD/788-scratch/{d}/q.json'))
  except Exception as e: print(e); continue
  print('  stop',q.get('stop_reason'), 'rejected' , str(q.get('rejected') or q.get('rejection'))[:300])
  seen=set()
  for r in q['rounds']:
    sl=r.get('site_ladders')
    if isinstance(sl,dict):
      for b in sl['blame']:
        for x in b['refutations']:
          t=isinstance(x['target'],dict) and (x['target']['path'].split('/')[-1],x['target']['lo'],x['target']['hi'])
          e=x['evidence']; s=(e.get('message') or {k:e[k] for k in('ident','hi','why') if k in e} or str(e)[:200]) if isinstance(e,dict) else str(e)[:200]
          k=str((x['reason'],x['blame'],t,s))[:240]
          if k not in seen: seen.add(k); print('  ',r['round'],b['verify_round']-2**63,k)
