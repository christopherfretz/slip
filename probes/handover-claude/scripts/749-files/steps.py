import json,collections,re
pins=json.load(open('pins.json')); R=json.load(open('replans.json')); b=json.load(open('blame.json'))
M=collections.defaultdict(list)
for l in open('plans/alias86/dump/dump.2',errors='replace').read().splitlines():
    t=l.split('\t')
    if t[0]=='M': M[t[4]].append((t[1],int(t[2]),int(t[3])))
S='$BUILD/corpus/llvm/src/llvm/'; O=lambda p:p.replace(S,'').replace('include/llvm/','')
names={}
for r in json.load(open('census.json'))['rows']: names[r.get('key') or r.get('unit')]=r.get('name')
for l in open('plans/alias86/dump/dump.2',errors='replace').read().splitlines():
    t=l.split('\t')
    if t[0]=='K': names[t[1]]=t[2]
by=collections.OrderedDict()
for p in pins: by.setdefault((p['verify_round']-2**63,p['reason']),[]).append(p['key'])
line={}
def ln(p,o):
    if p not in line: line[p]=open(p,'rb').read()
    return line[p][:o].count(b'\n')+1
for (v,why),K in by.items():
    print('==== judgment',v,why,len(K))
    if len(K)>40: 
        c=collections.Counter(O(M[k][0][0]) if M[k] else '?' for k in K); print(c.most_common(6)); continue
    x=[y for y in b if y['verify_round']-2**63==v]
    x=x[0] if x else None
    for k in K:
        hits=collections.Counter(); first=0
        for r in (x['refutations'] if x else []):
            e=r['evidence'] or {}; t=r['target'] if isinstance(r['target'],dict) else {}
            pl=t.get('path'),t.get('lo')
            if pl[0] is None and e.get('sites'): pl=e['sites'][0]['path'],e['sites'][0]['lo']
            for (p,lo,hi) in M[k]:
                if p==pl[0] and pl[1] is not None and lo<=pl[1]<hi:
                    hits[(O(p),ln(p,pl[1]),(e.get('message') or r['blame'])[:60],'FIRST' if e.get('first') else '')]+=1
        print(' ',names.get(k,k[:8]),[(O(p),ln(p,lo)) for p,lo,hi in M[k]][:1]); [print('       ',c,h) for h,c in hits.most_common(3)]
