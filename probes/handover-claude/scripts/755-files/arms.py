# arms.py <run dir>: for each map round, the arm of each refused directive, by unit's main file
import sys,os,glob,re,collections,json
R=sys.argv[1]; S=R+'/migrate-store/shards'
out=collections.defaultdict(lambda:collections.defaultdict(collections.Counter))
for p in glob.glob(S+'/*'):
  for m in sorted(glob.glob(p+'/map.*')):
    for f in os.listdir(m):
      b=open(m+'/'+f,'rb').read()
      for x in re.findall(rb'directive_visibility_unknown: ([a-z0-9_]+?)(?=[^a-z0-9_]|$)',b):
        mm=re.search(rb'/lib/[A-Za-z]+/[A-Za-z0-9_/]+\.cpp',b); out[os.path.basename(p)[:8]+'/'+os.path.basename(m)][x.decode()][(mm.group(0).decode() if mm else f[:8])]+=1
for k in sorted(out,key=lambda k:os.path.getmtime(glob.glob(S+'/'+k.split('/')[0]+'*/'+k.split('/')[1])[0])):
  for a,c in out[k].items(): print(k,a,sum(c.values()),dict(c))
