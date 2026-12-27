# facts35.py <migrate-store> <round> <out>
import subprocess,json,glob,sys
from concurrent.futures import ThreadPoolExecutor
D,rnd,out=sys.argv[1:4]
def b(f): 
  d=json.loads(subprocess.run(['$BUILD/755-scratch/slip-s3e','dump',f],capture_output=True).stdout)['sections']
  return set((d.get('facts') or {}).get('blobs',[])),{s['id']:s['display'] for s in (d.get('edits') or {}).get('subjects',[])}
ids=set(); names={}
with ThreadPoolExecutor(3) as ex:
  for a,n in ex.map(b,glob.glob(f'{D}/shards/*/map.{rnd}/*.shard')): ids|=a; names.update(n)
r=subprocess.run(['$BUILD/755-scratch/k35/target/release/k35',D+'/blobs'],input='\n'.join(sorted(ids))+'\n',capture_output=True,text=True)
print(len(ids),'blobs',r.stderr[:300]); open(out,'w').write(r.stdout); json.dump(names,open(out+'.names','w'))
