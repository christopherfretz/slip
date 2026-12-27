import re,collections,sys
R=collections.OrderedDict(); C=[]
for f in sys.argv[1:]:
  for l in open(f):
    m=re.match(r'(.{34,}?) +(17|20|23) (\S+) +(\S+) +(\S+) +mv(\d+)/st(\d+) (one|own|both): unrelated (\d)/2, the rest (\d+)/(-?\d+) (PUBLISHED \w+|nothing)',l)
    if not m:
        if l[0]!=' ': print('?',l[:200]); 
        continue
    n,s,b,mo,st,mv,sy,o,u,x,y,p=m.groups(); k=(s,b,mo,o); C.append(k) if k not in C else 0; R.setdefault(n.strip(),{})[k]=f'{u}/2 {x}/{y}'+('' if 'same' in p or p=='nothing' else ' WRONG')
print('columns',[' '.join(c) for c in C])
for n,v in R.items(): print(f'{n:52.52}',' | '.join(f'{v.get(c,"-"):8}' for c in C))
