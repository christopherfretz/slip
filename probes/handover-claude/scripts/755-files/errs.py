import json,sys,collections,glob,os
d=sys.argv[1]; s=json.load(open(d+'/summary.json')); r=json.load(open(sorted(glob.glob(d+'/rounds/round-*.json'))[-1]))
m={u['observer']:os.path.basename(u['main_path']) for u in s['units']}
L=r['site_ladders']
for b in L['blame']:
  by=collections.OrderedDict()
  for x in b['refutations']: by.setdefault(x['reader'],[]).append(x)
  print('== ROUND',b['verify_round'],'readers',len(by))
  for k,v in by.items():
    f=[x for x in v if x['evidence'].get('first')] or v[:1]
    for x in f[:1]:
      t=x['target'] or {}; e=x['evidence']; q=(e.get('sites') or [{}])[0]
      off=q.get('lo'); p=q.get('path'); ln='?'; txt=''
      try:
        t0=open(p,'rb').read(); ln=t0[:off].count(b'\n')+1; txt=t0.split(b'\n')[ln-1].decode()[:90]
      except Exception: pass
      print(m[k],len(v),'|',e.get('message','')[:110],'|',(p or '').split('/llvm/src/')[-1],f'~{ln}',x['blame'],'|',txt.strip())
print('JC',json.dumps(L['judged_control'])[:1500])
