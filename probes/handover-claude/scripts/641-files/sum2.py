import re,sys
o={};c=None
for l in open(sys.argv[1]):
    m=re.match(r'(fail|sel|dest)_(\S+) (c\+\+\d+) before (.*?) after\(hand image\) (.*)',l)
    if m: c=o.setdefault(m[2],{}).setdefault(m[1],{}).setdefault(m[3],{'v':m[4][:9]+'>'+m[5][:9],'main':'','head':'','r':[]}); continue
    m=re.match(r'\s+verify (main|head): (\S+)( outcome=\S+)?',l)
    if m: b=m[1]; c[b]=m[2]; continue
    m=re.match(r'\s+(\S+) (\S+) (\S+) \S+ \S+ \| (.*)',l)
    if m and b=='head': c['r'].append((m[1],m[2],m[3],m[4][:80]))
for n,x in o.items():
    for k in('fail','sel','dest'):
        g={}
        for s,y in x.get(k,{}).items(): g.setdefault((y['v'],y['main'],y['head'],tuple(y['r'])),[]).append(s[3:])
        for (v,a,b,r),ss in g.items():
            print(f"{n:20}{k:5}{','.join(ss):9}{v} {a}->{b}")
            if k!='fail' or b!='verified':
                w=[i for i in r if i[0]=='changed'] or r
                for i in w[:4]: print('          ',*i)
