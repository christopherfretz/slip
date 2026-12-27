import json,glob,subprocess,sys,collections,os
from concurrent.futures import ThreadPoolExecutor
R,rnd=sys.argv[1],int(sys.argv[2])+2**63
fs=glob.glob(f'{R}/migrate-store/shards/*/verify.{rnd}/*.shard')
def b(f): return f,json.loads(subprocess.run(['$BUILD/755-scratch/slip-s3e','dump',f],capture_output=True).stdout)['sections']
n=0; out=collections.Counter(); kinds=collections.Counter(); bos=collections.Counter(); ex={}
db={}
with ThreadPoolExecutor(3) as e:
  for f,s in e.map(b,fs):
    n+=1
    v=s.get('verdict'); bo=s.get('by_outcome'); kinds[(v or {}).get('kind')]+=1; bos[json.dumps(bo)[:90]]+=1
    if n==1 and len(sys.argv)>3: print(list(s)); print(json.dumps(v)[:1500])
    m=[i['path'] for i in s['inputs'] if i['path'].endswith(('.cpp','.c'))]; m=os.path.basename(m[-1]) if m else f[-20:]
    for x in (v or {}).get('findings',[]):
      k=x.get('kind') or x.get('class'); q=x.get('where') or {}; w=q.get('post') or q.get('pre') or {}; w={'path':w.get('file'),'line':w.get('line')}
      if 'ndeterminate' in str(k): continue
      out[(k,str(x.get('key'))[:12],os.path.basename(str(w.get('path'))),w.get('line'))]+=1; ex.setdefault((k,str(x.get('key'))[:12],os.path.basename(str(w.get('path'))),w.get('line')),set()).add(m)
print(n,'shards',dict(kinds)); print(bos.most_common(5))
for k,c in out.most_common(20): print(c,k,sorted(ex[k])[:9])
