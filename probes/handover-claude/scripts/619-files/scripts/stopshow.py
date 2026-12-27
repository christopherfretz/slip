import json,re,collections
S=lambda l: re.sub(r'@(?:d\.h:)?\d+:\d+','',re.sub(r'^\S+','',l) if not l.startswith('keys') else re.sub(r'=(?:d\.h:)?\d+:\d+(-(?:d\.h:)?\d+:\d+)? ','= ',l))
T=collections.defaultdict(list)
for l in open('$BUILD/619-scratch/probe3/sv.jsonl'):
    r=json.loads(l); ch={k:v for k,v in r['val'].items() if v!=[7,7]}
    rec=[]
    for x in('20/19','20/22','23/19','23/22'):
        b,a=r['rec']['b'+x],r['rec']['a'+x]
        kb,ka=[ [y for y in z if 'key=sat:C' in y and not y.startswith('keys')] for z in(b,a)]
        cert=lambda z:[re.search(r'unaccounted=\d+.*',y)[0] for y in z if y.startswith('keys  key=sat:C') and ' rows=' in y]
        ki=lambda z:sum('K<int>' in y and 'spec' in y for y in z)
        rec.append(('NB' if any('NB' in y for y in b+a) else '', 'rows='+('eq' if sorted(map(S,kb))==sorted(map(S,ka)) else 'DIFF'), cert(b),cert(a),ki(b),ki(a),sum("'hit'" in y for y in ka)))
    print(r['name'],'|',ch if len(ch)<6 or any('NB' in str(v) for v in ch.values()) else 'ALL '+str(set(map(tuple,ch.values()))),'|',rec[0] if len(set(map(str,rec)))==1 else rec)
