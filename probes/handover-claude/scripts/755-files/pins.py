import sys
R=sys.argv[1]+'/migrate-store/stay-explain.'
prev=None
for i in range(1,40):
  try: L=open(R+str(i)).read().split('\n')
  except: break
  p={l.split('\t')[3]:l.split('\t')[2] for l in L if l.startswith('S6')}
  st={l.split('\t')[3] for l in L if l.startswith('S')}
  n=set(p)-set(prev or {}); print(i,'pins',len(p),'stay',len(st),'new',len(n),sorted(p[k] for k in n)[:14] if len(n)<150 else ''); prev=p
