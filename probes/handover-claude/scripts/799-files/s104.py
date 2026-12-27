import json,re,shlex,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
D=json.load(open('$BUILD/f7/c2/s104.json')); O='$BUILD/799t-scratch/s104/'
S=re.compile(r'(?<![\w$.])_Z[\w$.]+')
own=re.compile(r'^\.(text|data|bss|rodata|tdata|tbss|data\.rel\.ro|init_array|fini_array|gcc_except_table|eh_frame|comment|note|debug)')
def one(x):
    a=shlex.split(x['command']); i=a.index('-o'); del a[i:i+2]; a[a.index('-c')]='-S'; r={}
    for tag,extra in(('opt',[]),('plain',['-Xclang','-disable-llvm-passes'])):
        p=subprocess.run(a+extra+['-w','-o','-'],cwd=x['directory'],capture_output=True,text=True,errors='replace')
        if p.returncode: r[tag]=('FAILED',p.stderr[:200]); continue
        t='\n'.join(l for l in p.stdout.split('\n') if not re.match(r'\s*\.(ascii|asciz|string|file|ident|addrsig)',l))
        ns=sorted(set(S.findall(t))); d=subprocess.run(['c++filt'],input='\n'.join(ns)+'\n',capture_output=True,text=True).stdout.split('\n')
        g=collections.defaultdict(list); [g[k].append(n) for n,k in zip(ns,d)]
        al={k:v for k,v in g.items() if len(v)>1 and len({re.sub(r'(?<=[CD])[0-5](?=[EI])','#',n) for n in v})>1}
        unread=[n for n,k in zip(ns,d) if n==k]
        c=collections.defaultdict(list); cur='.text'
        for l in t.split('\n'):
            m=re.match(r'\s*\.section\s+"?([^",\s]+)"?(.*)',l)
            if m: cur=m[1]
            elif re.match(r'\s*\.(text|data|bss)\s*$',l): cur=l.strip()
            else:
                m=re.match(r'([\w$.]+):',l)
                if m and not m[1].startswith('.L'): c[cur].append(m[1])
        r[tag]=(len(ns),al,unread,{k:v for k,v in c.items() if not own.match(k)})
    return x['file'].split('/')[-1],r,a[0],bool(re.search(r'pch|-include\b|\.gch',x['command']))
with ThreadPoolExecutor(8) as ex: R=list(ex.map(one,D))
json.dump(R,open(O+'r.json','w'))
for tag in('opt','plain'):
    print(tag,'compiled',sum(r[tag][0]!='FAILED' for _,r,_,_ in R),'names',sum(r[tag][0] for _,r,_,_ in R if r[tag][0]!='FAILED'))
    for f,r,_,_ in R:
        if r[tag][0]=='FAILED': print('  FAILED',f,r[tag][1]); continue
        if r[tag][1]: print('  alike',f,len(r[tag][1]),list(r[tag][1].items())[:3])
        if r[tag][3]: print('  section',f,r[tag][3])
    print('  not read by the demangler',sum(len(r[tag][2]) for _,r,_,_ in R if r[tag][0]!='FAILED'),collections.Counter(f for f,r,_,_ in R if r[tag][0]!='FAILED' and r[tag][2]).most_common(8))
print('compilers',collections.Counter(c for _,_,c,_ in R),'pch',sum(p for *_,p in R))
