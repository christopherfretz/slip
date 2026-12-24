import re,collections
def rd(p):
  d={}
  for l in open(p):
    m=re.match(r'(\S+) (\S+) (look|lookoff) engine (\S+) (.*?) stays (.*)',l)
    if m: d[m[1],m[2]]=(m[4],m[5],m[6])
  return d
on,off=rd('lookbound.txt'),rd('lookoff.txt'); print(len(on),len(off),'missing',set(on)-set(off))
c=collections.Counter()
for k in sorted(on):
  if k not in off: continue
  a,b=on[k],off[k]; pa,pb=('None' not in a[1]),('None' not in b[1]); c[(k[0],'tw' if k[1][:2]=='tw' else 'ch' if k[1][:2]=='ch' else 'main',a[0],'pub' if pa else '-','off:',b[0],'pub' if pb else '-')]+=1
  va=eval(a[1].split('->')[0]); 
  if pa and va!=eval(a[1].split('->')[1]): print('WRONG',k,a)
  if 'budget' in a[0] and 'budget' not in b[0]: print('INVARIANT',k,a,b)
  if pb and not pa: print('LESS',k,a,b)
for k,v in sorted(c.items()): print(v,k)
