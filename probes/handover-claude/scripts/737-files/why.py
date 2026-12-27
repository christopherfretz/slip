import json,sys,glob,re
for d in sorted(glob.glob('w/'+sys.argv[1]+'/*')):
  if not re.search(sys.argv[2],d): continue
  try: q=json.load(open(d+'/q'))
  except Exception: print(d,'no summary'); continue
  out=set()
  def walk(o):
    if isinstance(o,dict):
      if 'macro_definitions' in o:
        for m in o['macro_definitions'] or []: out.add('def %s: %s'%(m['name'],m.get('reason')))
      for k,v in o.items():
        if k in('refusal_reasons','final_refusal_reasons') and v: out.add('refuse '+','.join(map(str,v)))
        if k=='classes' and isinstance(v,list): out.update('class '+str(x) for x in v if x not in('unedited',))
        if k in ('sites_by_reason','notes_by_reason') and v: out.add(k+' '+json.dumps(v))
        walk(v)
    elif isinstance(o,list): [walk(x) for x in o]
  walk(q); print(d.split('/')[-1],'|',q['stop_reason'],'|',' ; '.join(sorted(out)))
