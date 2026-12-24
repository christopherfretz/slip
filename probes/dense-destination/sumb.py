import re,collections,sys
R=collections.OrderedDict(); H={}; cur=None
for f in sys.argv[1:]:
  for l in open(f):
    m=re.match(r'(.{34,}?) +(17|20|23) (\S+) +(engine|ladders|ordinary) +(\S+) +mv(\d+)/st(\d+) (.*)',l)
    if m: cur=(m[1].strip(),m[2],m[3]),m[4]; x=m[8]; R.setdefault(cur[0],{})[m[4]]=(m[5] if x.startswith('nothing') else ('WRONG ' if 'WRONG' in x else 'ok ')+(f'{m[6]}/{int(m[6])+int(m[7])}'))
    elif 'RUNNER' in l: print(l.strip())
    elif cur: H.setdefault(cur[0],{}).setdefault(cur[1],[]).append(l.strip())
for n,v in R.items(): h=H.get(n,{}); print(f"{n[0]:50.50} {n[1]} {n[2]:4} {v.get('engine','-'):13.13} {v.get('ladders','-'):13.13} {v.get('ordinary','-'):13.13} {' ; '.join(next(iter(h.values()),[]))[:int(230)]}")
