import json,re,collections
M=json.load(open('mainrows.json'));P=json.load(open('portrows.json'))
K=collections.Counter();T=collections.Counter();R=collections.defaultdict(set);KR=collections.defaultdict(set);NS=collections.Counter();gone=0;new=0;mk=collections.Counter();U={}
S={}
def strip(s):
    s=re.sub(r' (<=>|<=|>=|<<|>>|<|>|->) ',' @ ',s).replace('->','@')
    s=re.sub(r'operator(<<=|>>=|<=>|<<|>>|<=|>=|->\*|->|<|>)','operator@',s); o='';d=0
    for c in s:
        if c=='<': d+=1
        elif c=='>': d=max(0,d-1)
        elif d==0: o+=c
    return re.sub(r'\s+',' ',o).strip()
def kind(n):
    m=re.match(r'bindings in (?:the )?(alias|match|satisfaction|deduction|default argument|base-clause|[\w-]+(?: [\w-]+)?)',n)
    return m.group(1) if m else re.sub(r'\d+','#',n[:40])
def ent(n):
    b=re.sub(r'^bindings in (?:the )?(?:alias|match of|satisfaction of|deduction of|default argument \d+ of|base-clause of) ','',n)
    b=strip(b); b=re.sub(r'\(.*','',b); b=re.sub(r'^template ?','',b); b=re.sub(r' for$','',b).strip()
    return b.split(' ')[-1] or b
g=collections.Counter()
for n in P:
    m={k for k,_,_ in M[n]['und']}; p={k for k,_,_ in P[n]['und']}
    for k,e,nm in M[n]['und']:
        mk[kind(nm)]+=1
        if k not in p: gone+=1; g[kind(nm)]+=1
    for k,e,nm in P[n]['und']:
        if k in m: continue
        new+=1; kk=kind(nm); K[kk]+=1; KR[kk].add(n); t=(kk,ent(nm)); T[t]+=1; R[t].add(n); S.setdefault(t,nm); NS[re.split('::',ent(nm))[0]]+=1; U.setdefault(k,(kk,ent(nm)))
print('main',sum(len(r['und']) for r in M.values()),'port',sum(len(r['und']) for r in P.values()),'new',new,'gone',gone,'distinct new keys',len(U))
for k,c in K.most_common(20): print(f'{c} {c/new:.1%} readers {len(KR[k])} main had {mk[k]} gone {g[k]} | {k}')
print()
for t,c in T.most_common(45): print(f'{c} {c/new:.1%} readers {len(R[t])}',*t,'|',S[t][:150])
print(NS.most_common(12))
print('\n--- by template, all kinds')
def tmpl(nm,kk,en):
    if kk=='deduction':
        b=strip(nm.split(' of ',1)[1]); b=re.sub(r'\b(sizeof\.\.\.|decltype|noexcept|__decltype)\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)','@',b)
        m=re.search(r'((?:~?\w+::)*(?:operator\s*\S+?|~?\w+)) ?\(',b); 
        return m.group(1) if m else en
    if en in('requires',):
        b=strip(nm.split(' of ',1)[1]); b=re.split(r' for\b',b)[0]
        m=re.findall(r'(?:\w+::)+(?:operator\S+|\w+)',b.split('(')[0] if 'requires (' not in b else b); return m[-1] if m else en
    return en
A=collections.Counter();AR=collections.defaultdict(set);AK=collections.defaultdict(collections.Counter);AS={}
for n in P:
    m={k for k,_,_ in M[n]['und']}
    for k,e,nm in P[n]['und']:
        if k in m: continue
        kk=kind(nm); t=tmpl(nm,kk,ent(nm)); A[t]+=1; AR[t].add(n); AK[t][kk]+=1; AS.setdefault(t,nm)
for t,c in A.most_common(22): print(f'{c} {c/new:.1%} readers {len(AR[t])}',t,dict(AK[t]),'|',AS[t][:110])
print('sum top5',sum(c for _,c in A.most_common(5))/new,'templates',len(A))
print('std/__gnu_cxx templates',sum(c for t,c in A.items() if re.match(r'(std|__gnu_cxx)::',t))/new)
print('FindFirstPrinter',sum(c for t,c in A.items() if 'FindFirstPrinter' in t))
