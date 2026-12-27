# und.py <shards dir> <round offset> <slip>: undecided findings of one image by cause, readers and keys; and by place
import json,glob,subprocess,sys,collections,os
from concurrent.futures import ThreadPoolExecutor
R,rnd,B=sys.argv[1],int(sys.argv[2])+2**63,sys.argv[3]
fs=glob.glob(f'{R}/store/shards/*/verify.{rnd}/*.shard')
def b(f): return json.loads(subprocess.run(['nice','-n','10',B,'dump',f],capture_output=True).stdout)['sections']
C=collections.defaultdict(lambda:[set(),set()]); W=collections.defaultdict(lambda:[set(),set()]); K=collections.Counter(); und=set(); only=set(); lim=[0,0]; n=0; cl=0
with ThreadPoolExecutor(4) as e:
  for i,s in enumerate(e.map(b,fs)):
    n+=1; v=s.get('verdict') or {}; K[(v.get('kind'),bool(s.get('by_outcome')))]+=1
    F=v.get('findings',[]); lim[0]+=v.get('total',0); lim[1]+=len(F)
    cs=s.get('causes') or {}; nm=cs.get('names',[]); by={}
    for x in cs.get('findings',[]): 
      a,c=(x['finding'],x['cause']) if isinstance(x,dict) else x; by[a]=nm[c] if isinstance(c,int) else c
    if i==0 and len(sys.argv)>4: print(list(s),json.dumps(cs)[:900],json.dumps(F[:2])[:900])
    if s.get('by_outcome'): continue
    if F: cl+=1
    if F and all('ndeterminate' in f['kind'] for f in F): only.add(i)
    for x in cs.get('not_waived') or []: C[(x.get('rule'),x.get('cause'),x.get('kind'))][0].add(i); C[(x.get('rule'),x.get('cause'),x.get('kind'))][1].add((i,x.get('keys')))
    for j,f in enumerate(F):
      w=(f.get('where') or f.get('location') or {}); w=w.get('post') or w.get('pre') or {}
      if by.get(j) in (None,"unaccounted substitution/unaccounted"): continue
      t=(f['kind'],by.get(j),os.path.basename(str(w.get('file') or w.get('path'))),w.get('line')); W[t][0].add(i); W[t][1].add(f.get('key'))
print(n,'shards',dict(K),'not accepted with findings',cl,'of them only undecided',len(only),'findings total/listed',lim)
print('NOT WAIVED (rule, cause, kind): readers, sum of keys over readers')
for k,(r,s) in sorted(C.items(),key=lambda x:-len(x[1][0]))[:16]: print(len(r),sum(q or 0 for _,q in s),k)
print('PLACES: readers, distinct entities')
for k,(r,s) in sorted(W.items(),key=lambda x:(-len(x[1][0]),-len(x[1][1])))[:22]: print(len(r),len(s),k)
