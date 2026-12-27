# raw.py <source.s> <image.s> [from to]: raw linkage names, position by position (F7), and sections with several objects (F4)
import re,sys,subprocess,collections
S=re.compile(r'(?<![\w$.])_Z[\w$.]+'); T=lambda f:open(f,errors='replace').read()
a,b=T(sys.argv[1]),T(sys.argv[2]); fr,to=(sys.argv[3:5]+['clang','llvm'])[:2] if len(sys.argv)>4 else ('clang','llvm')
def dem(ns):
    ns=sorted(ns); return dict(zip(ns,subprocess.run(['c++filt'],input='\n'.join(ns)+'\n',capture_output=True,text=True).stdout.split('\n')))
strip=lambda s:'\n'.join(l for l in s.split('\n') if not re.match(r'\s*\.(ascii|asciz|string|file|ident|addrsig)',l))
a,b=strip(a),strip(b); sa,sb=S.findall(a),S.findall(b); D=dem(set(sa)|set(sb))
def alike(ns):
    g=collections.defaultdict(set); [g[D[n]].add(n) for n in ns]; return {k:sorted(v) for k,v in g.items() if len(v)>1}
def kind(v): return 'ctor/dtor' if len({re.sub(r'(?<=[CD])[0-5](?=[EI])','#',x) for x in v})==1 else 'other'
for n,x in(('source',sa),('image',sb)):
    g=alike(set(x)); c=collections.Counter(kind(v) for v in g.values()); print(n,len(set(x)),'raw symbols; printed alike:',dict(c)); [print('    ',k[:140],v) for k,v in g.items() if kind(v)=='other']
def fns(t):
    o=[]; cur=None
    for l in t.split('\n'):
        m=re.match(r'([\w$.]+):',l)
        if m and not m[1].startswith('.L'): cur=(m[1],[]); o.append(cur)
        elif cur: cur[1].append(l)
    return o
A,B=fns(a),fns(b); print('entities',len(A),len(B)); F,G=collections.defaultdict(set),collections.defaultdict(set); bad=0
r=lambda s:s.replace(f'{len(fr)}{fr}',f'{len(to)}{to}')
IB={n:(n,l) for n,l in B}; lost=[]
if [r(n) for n,_ in A]==[r(n) for n,_ in B]: P=list(zip(A,B))
else:
    pr=lambda s:D.get(s,s).replace(fr+'::',to+'::'); k=collections.defaultdict(list); [k[pr(n)].append((n,l)) for n,l in B]; P=[]
    for x in A:
        c=k[pr(x[0])]
        if c: P.append((x,c.pop(0)))
        else: lost.append(x)
u=[v[0] for v in k.values() for v in [v] if v] if lost else []
sk=lambda s:re.sub(r'S[0-9A-Z]*_|[NE]','',s.replace(f'{len(fr)}{fr}','').replace(f'{len(to)}{to}',''))
if len(lost)==len(u) and all(sk(x[0])==sk(y[0]) for x,y in zip(lost,u)): P+=list(zip(lost,u)); print('paired by shape',len(u)); lost=[]
print('paired',len(P),'without a partner',[x[0] for x in lost][:5])
odd=[]
for (n,x),(m,y) in P:
    p,q=S.findall('\n'.join(x)),S.findall('\n'.join(y))
    if len(p)!=len(q): bad+=1; odd.append((n,len(p),len(q))); continue
    for s,i in [(n,m)]+list(zip(p,q)): F[s].add(i); G[i].add(s)
print('entities with another number of names',bad,odd[:4])
print('one name against two:',[(s,sorted(v)) for s,v in F.items() if len(v)>1][:6],[(s,sorted(v)) for s,v in G.items() if len(v)>1][:6])
eq=sum(1 for s,v in F.items() if v=={s}); rn=[(s,*v) for s,v in F.items() if len(v)==1 and v!={s}]
un=[(s,i) for s,i in rn if r(s)!=i]; sk=lambda s:re.sub(r'S[0-9A-Z]*_|[NE]','',s.replace(f'{len(fr)}{fr}','').replace(f'{len(to)}{to}','')); wrong=[(s,i) for s,i in un if sk(s)!=sk(i)]; print('of these another shape than abbreviations and the root:',len(wrong),wrong[:5])
un=wrong
L=sorted({n for t in rn for n in t if D[n]==n}); D2=dict(D); D2.update(zip(L,subprocess.run(['/usr/lib/llvm-19/bin/llvm-cxxfilt'],input='\n'.join(L)+'\n',capture_output=True,text=True).stdout.split('\n')))
dd=[(x,i) for x,i in rn if r(x)!=i and D2[x].replace(fr+'::',to+'::').replace(fr+' ',to+' ')!=D2[i].replace(fr+' ',to+' ')]
print('TOTAL entities',len(A),len(B),'paired',len(P),'names compared',len(F),'uses',sum(len(S.findall('\n'.join(x[1])))+1 for x,_ in P),'one against two',sum(len(v)>1 for v in F.values())+sum(len(v)>1 for v in G.values()),'other number',bad,'unpaired',len(lost),'other spelling once the root is replaced',len(dd),'alike',sum(kind(v)=='other' for q in(sa,sb) for v in alike(set(q)).values()),'unread',sum(n==D[n] for n in set(sa)),sum(n==D[n] for n in set(sb)))
for x,i in dd: print('SPELL',x[:300],'->',i[:300],'|',D[x][:300],'->',D[i][:300])
for n in sorted(x for x in set(sa)|set(sb) if D[x]==x): print('UNREAD',n[:300],'in',(['source'] if n in set(sa) else [])+(['image'] if n in set(sb) else []))
print('same bytes',eq,'only the root replaced',len(rn)-len(un),'other',len(un)); [print('    ',s[:200],'\n      ->',i[:200],'\n        ',D[s][:160],'\n        ',D[i][:160]) for s,i in un[:12]]
# F4
def secs(t):
    c=collections.defaultdict(list); cur='.text'
    for l in t.split('\n'):
        m=re.match(r'\s*\.section\s+"?([^",\s]+)"?(.*)',l)
        if m: cur=m[1]+(' '+m[2].split(',')[-1] if 'comdat' in m[2] or 'unique' in m[2] else '')
        elif re.match(r'\s*\.(text|data|bss)\s*$',l): cur=l.strip()
        else:
            m=re.match(r'([\w$.]+):',l)
            if m and not m[1].startswith('.L'): c[cur].append(m[1])
    return c
own=re.compile(r'^\.(text|data|bss|rodata|tdata|tbss|data\.rel\.ro|init_array|fini_array|gcc_except_table|eh_frame|comment|note|debug)')
for n,t in(('source',a),('image',b)): c=secs(t); print(n,'sections',len(c),'with a name of the program:',{k:v for k,v in c.items() if not own.match(k)},'several objects:',{k[:60]:len(v) for k,v in c.items() if len(v)>1})

for n,t in(('source',a),('image',b)): c=secs(t); print('SECTIONS',n,'of the program',sum(not own.match(k) for k in c),'with several objects',sum(len(v)>1 for v in c.values()))
