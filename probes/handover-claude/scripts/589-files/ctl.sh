cd $BUILD/589-probe; C=$(cat controls)
[ -d w/same ] && find w/same -delete
python3 -u q.py $BUILD/target/f3-main/debug/slip same $C > sameM.txt 2>&1; mv w/same w/sameM
python3 -u q.py ./slip-fix same $C > sameF.txt 2>&1; mv w/same w/sameF
python3 - <<'P'
import json,pathlib,re
C=open('controls').read().split(); n=0; bad={}
def norm(o):
    if isinstance(o,dict): return {k:norm(v) for k,v in o.items() if not(k.endswith('_ns') or 'rss' in k or 'wall' in k)}
    if isinstance(o,list): return [norm(x) for x in o]
    return o
for c in C:
  for m in('ord','lad'):
    a,b=(pathlib.Path(f'w/{l}/{c}-{m}') for l in('sameM','sameF'))
    for f in('p','v.json','d.decl'):
      x,y=((d/f).read_bytes() if (d/f).exists() else None for d in(a,b))
      if x!=y: bad.setdefault(f,[]).append(c+'-'+m)
    x,y=(norm(json.loads((d/'s.json').read_text())) for d in(a,b))
    if x!=y: bad.setdefault('summary',[]).append((c+'-'+m,[k for k in x if x[k]!=y.get(k)]))
    n+=1
print('runs',n,'differences',bad)
P
