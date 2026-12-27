# turned.py: runs whose end differs between slip.old (without the comparison) and 8357523a48; prints only tags not in told.txt; `turned.py told` marks them as sent
import glob,json,os,re,sys
S='$BUILD/713t-scratch/'; told=set(open(S+'told.txt').read().split()) if os.path.exists(S+'told.txt') else set()
new=[];n=0
for f in sorted(glob.glob(S+'runs/*/run.json')):
  r=json.load(open(f)); a=r['argv']; tag=re.sub(r'^slip-cli-wp272-|-\d+-\d+\.\w+$','',os.path.basename(os.path.dirname(f))); n+=1
  m='J' if '--judged-control' in a else 'L' if '--site-ladders' in a else 'O'
  s={k:json.loads(r[k]['summary'] or '{}') for k in('new','old')}
  e={k:(r[k]['rc'],s[k].get('stop_reason'),'patch' if r[k]['patch'] else 'none') for k in s}
  if '--patch' not in a: e={k:v[:2] for k,v in e.items()}   # the old side's patch was not kept
  if '--summary' not in a: e={k:(v[0],) for k,v in e.items()}
  if e['new']==e['old'] and ('--patch' not in a or r['new']['patch']==r['old']['patch']): continue
  if tag+':'+m in told: continue
  new.append((tag,m,e['old'],e['new'],'' if e['new']!=e['old'] else 'only the patch differs'))
print(n,'runs,',len(new),'new turned')
for x in new: print(*x)
if sys.argv[1:]==['told']: open(S+'told.txt','a').write('\n'.join(t+':'+m for t,m,*_ in new)+'\n')
