import sys,collections,json,glob,re
sys.argv=['sm.py','zz','x','ver','none']; exec(open('$BUILD/619-scratch/a/sm.py').read().split('jobs=[')[0])
W=collections.defaultdict(dict)
for f in glob.glob('*.jsonl'):
    for l in open(f):
        r=json.loads(l)
        if 'set' not in r or not isinstance(r.get('val'),dict): continue
        ch=any(isinstance(q,list) and len(q)==2 and all(isinstance(e,int) for e in q) and q[0]!=q[1] for q in r['val'].values())
        W[r['set']][r['name']]=W[r['set']].get(r['name'],False) or ch
def cls(t):
    if re.search(r'struct Later;',t) and 'full<' in t+'full<': return 'd incomplete class'
    if '__start_regset' in t: return 'd section layout'
    if re.search(r'\(unsigned long\)pa <',t): return 'd address order'
    if '__attribute__((constructor))' in t or '__attribute__((destructor))' in t: return 'd constructor/destructor function'
    fr=re.search(r'friend[^;{}]*\([^;{}]*\)\s*(?:noexcept\s*)?\{',t); 
    st=re.search(r'\(n = |= \(n=|n = sizeof|n = 50|n = 7\)|static int v;|~D\(\)',t)
    if fr and 'flag' in t and not re.search(r'\(n = ',t): return 'a friend'
    if 'late = flag' in t: return 'a friend'
    if st: return 'b variable'
    if fr: return 'a friend?'
    if 'ov(T{})' in t: return 'd later declaration'
    if 'struct F;' in t: return 'd incomplete class'
    return 'c lookup result'
T=collections.defaultdict(collections.Counter); O=collections.defaultdict(list); tot=collections.Counter()
for s,d in sorted(W.items()):
    try: P=load(s)
    except BaseException as e: print('no set',s,e); continue
    for n,w in d.items():
        if not w: continue
        if n not in P: O['gone '+s].append(n); continue
        q=P[n]; k=cls(''.join(q)); T[s][k]+=1; tot[k]+=1; O[k].append(s+'/'+n)
for s,c in T.items(): print(s,sum(c.values()),dict(c))

import norow
sys.path[:0]=['$BUILD/619-scratch/res']
for f in('norow','sv'):
    m=__import__('norow' if f=='norow' else 'stop')
    for l in open('$BUILD/619-scratch/probe3/%s.jsonl'%f):
        r=json.loads(l)
        if any(len(q)==2 and not any('NB' in str(e) for e in q) and q[0]!=q[1] for q in r['val'].values()):
            k={'s':'b variable','f':'a friend'}[r['name'][0]]; x=('stop' if f=='sv' else 'norow')+'/'+r['name']
            if x not in O[k]: O[k].append(x)
H={}; U=collections.Counter(); ded=collections.defaultdict(list)
for k,l in O.items():
    for x in ([] if k.startswith('gone') else l):
        s,n=x.split('/',1)
        try: q=(m.P if s=='stop' else load(s))[n]
        except KeyError: U['gone']+=1; continue
        h=''.join(q)
        if h in H: U['same text twice']+=1; continue
        H[h]=x; U[k]+=1; ded[k].append(x)
print('unique programs',sum(v for k,v in U.items() if k[1]==' '),dict(U)); O=ded
print(sum(tot.values()),dict(tot)); json.dump(O,open('$BUILD/619-scratch/obs/lists.json','w'),indent=0)
for k in O:
    if k[0] in 'dog' or '?' in k: print(k,len(O[k]),O[k][:70])
