import json,os,sys,collections
s=json.load(open(sys.argv[1])); r=s['rounds'][-1]; L=r['site_ladders']
print('END',s['stop_reason'],'movers',s['stayer_census']['movers'],'stayers',s['stayer_census']['stayers'],'plans',r['round'])
def ln(p,lo):
  try: t=open(p,'rb').read(); n=t[:lo].count(b'\n')+1; return f"{n}: "+t.split(b'\n')[n-1].decode().strip()[:80]
  except Exception: return '?'
for b in L['blame']:
  c=collections.Counter()
  for x in b['refutations']:
    g=x['target'] if isinstance(x['target'],dict) else {}; e=x['evidence'] if isinstance(x['evidence'],dict) else {'message':str(x['evidence'])}
    c[(x['blame'],x['reason'],os.path.basename(g.get('path','-') or '-'),ln(g['path'],g['lo']) if g.get('path') else '',str(e.get('message',''))[:110])]+=1
  print('IMG',b['verify_round'],b['counts'],'readers',len({x['reader'] for x in b['refutations']}))
  for k,v in c.most_common(int(sys.argv[2]) if len(sys.argv)>2 else 8): print('   ',v,k)
S=L['judged_control'].get('stays') or []
for st in S:
  w=collections.Counter(u['reason'] for u in st['units']); 
  print('STAY',st['verify_round'],len(st['units']),dict(w),[u['name'] for u in st['units']][:10],[(os.path.basename(str(f['main'])),f['reason'],f['held'],f['why'][:100]) for f in st['files']][:12],'more files',max(0,len(st['files'])-12))
print('unwritten',json.dumps(L['judged_control'].get('unwritten'))[:700])
print(json.dumps(s['stayer_census']['by_rule']))
