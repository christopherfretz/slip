import sys,re
for f in sys.argv[1:]:
  print('####',f)
  for b in re.split(r'(?m)^(?=== )',open(f).read()):
    if not b.strip(): continue
    L=b.splitlines(); m=re.match(r'== \S+ (\S+) (\S+): pre=(.{0,8}).*?exit=(\d+) stop=(\S+) rounds=(\S+) judge=(\S+) moved=(\S+)',L[0])
    if not m: print(b); continue
    res=[l.strip()[:110] for l in L if l.startswith('   image') or l.startswith('   no ov')]
    fr=[l.strip()[:330] for l in L if 'FROZEN' in l or 'MAPFAIL' in l or 'ERR' in l]
    si=[re.search(r'sites=(\{.*?\})',l)[1] for l in L if 'sites={' in l and 'sites={}' not in l]
    print(*m.groups(),'|',*res,'|',*fr,*si,*[l.strip() for l in L if l.startswith('      +') and 'using' in l])
