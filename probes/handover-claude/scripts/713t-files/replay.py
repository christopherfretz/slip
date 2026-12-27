# replay.py <run dir> <binary> [n]: a kept run again, from its own copy of the sources, in its own directory
import json,os,re,shutil,subprocess,sys,uuid
f,B,n=sys.argv[1],sys.argv[2],int((sys.argv+['1'])[3])
r=json.load(open(f+'/run.json')); a=r['argv']; src=r['src']; root=os.path.dirname(src)
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
for i in range(n):
  d='$BUILD/713t-scratch/replay/'+uuid.uuid4().hex[:8]; os.makedirs(d); shutil.copytree(f+'/src',d+'/src',symlinks=True)
  fix=lambda s:s.replace(root,d)
  b=[fix(x) for x in a]
  open(b[b.index('--db')+1],'w').write(fix(open(f+'/db.json').read()))
  if '--policy' in b and not os.path.exists(b[b.index('--policy')+1]): open(b[b.index('--policy')+1],'w').write(open(f+'/policy').read() if os.path.exists(f+'/policy') else '')
  if '--patch' not in b: b+=['--patch',d+'/patch']
  p=subprocess.run([B]+b,capture_output=True,text=True,env=env)
  s=json.load(open(b[b.index('--summary')+1])); g=b[b.index('--patch')+1]; t=open(g).read() if os.path.exists(g) else ''
  c=((s.get('rounds') or [{}])[0].get('site_ladders') or {}).get('judged_control') or {}
  print(os.path.basename(B),p.returncode,s.get('stop_reason'),re.findall(r'^--- (\S+)',t,re.M)[:8],'stays',[(len(x['units']),x['units'][0]['name'][:60],x['units'][0]['reason']) for x in c.get('stays',[])],p.stderr[-200:],flush=True)
