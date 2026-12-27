import json,sys,collections,glob
d,log=sys.argv[1:3]; r=json.load(open(sorted(glob.glob(d+'/rounds/round-*.json'))[-1]))
B=r['site_ladders']['blame']
kinds=collections.defaultdict(set)
for l in open(log):
  f=l.rstrip('\n').split('\t')
  if 'corpus755' not in l: continue
  path,_,rng=f[5].rpartition(':'); lo,hi=rng.split('-')
  kinds[(path,int(lo))].add((f[2],f[3],f[1],f[0]))
print('distinct sites',len(kinds))
t=collections.Counter(); mixed=0
byk=collections.defaultdict(set)
for s,v in kinds.items():
  for w,role,o,g in v: byk[(w,role,o,g)].add(s)
for b in B:
  ref=collections.defaultdict(set)
  for x in b['refutations']:
    if x['target']: ref[(x['target']['path'],x['target']['lo'])].add((x['blame'],x['evidence'].get('message','')[:70]))
  print('ROUND',b['verify_round'],'refuted sites',len(ref))
  for k,v in sorted(byk.items(),key=lambda z:-len(z[1])):
    h=[s for s in v if s in ref]; print('  ',len(v),'sites; refuted',len(h),k)
    if k[2]=='offered':
      c=collections.Counter(m for s in h for m in ref[s]); 
      for m,n in c.most_common(3): print('        ',n,m)
bm=[s for s in kinds if 'BitmaskEnum' in s[0]]
for s in sorted(bm): print(s[1],kinds[s])
