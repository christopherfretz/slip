# price.py <run dir> <details.json> <units.txt> <slip>: how many movers the stay rule (WP-636) would keep back if the readers whose command is not equal were refused by name
import json,sys,subprocess,glob,re,collections as C
from concurrent.futures import ThreadPoolExecutor
D,det,units,slip=sys.argv[1:5]; s=json.load(open(D+'/summary.json')); M=set(s['sides']['movers']); U={u['observer']:u['main_path'] for u in s['units']}
class R:
    def __init__(s,b): s.b=b; s.p=0
    def u8(s): s.p+=1; return s.b[s.p-1]
    def uv(s):
        v=k=0
        while True:
            c=s.u8(); v|=(c&127)<<k; k+=7
            if c<128: return v
    def by(s): n=s.uv(); s.p+=n; return s.b[s.p-n:s.p]
    def dg(s): s.p+=32; return s.b[s.p-32:s.p].hex()
def members(b):  # MembersFact::from_bytes
    r=R(b); out=set()
    for _ in range(r.uv()):
        [r.by() for _ in range(r.uv())]; f=r.u8(); [r.uv() for _ in range(6 if f&4 else 4)]
        for _ in range(r.uv()): r.uv(); r.uv(); out.add(r.dg())
        for _ in range(r.uv()): r.uv(); r.uv(); r.uv()
        r.u8(); r.u8()
        for _ in range(r.uv()): r.uv(); r.uv(); r.by(); r.by()
        if f&8:
            for _ in range(r.uv()): r.uv(); r.uv(); r.dg(); r.u8()
        if f&16:
            for _ in range(r.uv()): r.uv(); r.uv(); r.u8()
    outside={r.dg() for _ in range(r.uv())}; assert r.p==len(b); return out,outside
dump=lambda f: json.loads(subprocess.run(['nice',slip,'dump',f],capture_output=True).stdout)['sections']
def m0(f): x=dump(f); return x['header']['observer'],[i['path'] for i in x['inputs']],x['facts']['blobs']
F=C.defaultdict(set); O=C.defaultdict(set); inp={}; seen=set()
with ThreadPoolExecutor(4) as e:
    for o,i,bl in e.map(m0,glob.glob(D+'/store/shards/*/map.0/*.shard')):
        inp[o]=i
        for b in bl:
            if b in seen: continue
            seen.add(b); r=R(open(D+'/store/blobs/'+b,'rb').read()); r.uv(); f=r.by().decode()
            for _ in range(r.uv()):
                k=r.uv(); p=r.by()
                if k==3: a,z=members(p); F[f]|=a&M; O[f]|=z&M
allm=set().union(*F.values()); print('movers',len(M),'placed in a file by a member row',len(allm),'only outside an opening',len(set().union(*O.values())-allm))
bad={r['file']:r for r in json.load(open(det))['rows'] if r['verdict'] in('differs','undecided')}
name={}
for l in open(units):
    c=l.rstrip('\n').split('\t')
    if c[3]=='declared' and c[0] in M: name[c[0]]=c[7]
tab=[]
for o,p in U.items():
    if p not in bad: continue
    own=F[p]; read=set().union(*(F[i] for i in inp[o])) if inp[o] else set()
    ent=[subprocess.run(['c++filt',n],capture_output=True,text=True).stdout.strip().replace('llvm::','mason::') if n.startswith('_Z') else n.replace('llvm::','mason::') for n in bad[p]['info'].get('differing',[])]
    low=set()
    for k,n in name.items():
        q=re.sub(r'\(.*','',n.replace('llvm::','mason::').replace('(anonymous namespace)','@')).strip().split(' ')[-1].replace('@','(anonymous namespace)')
        if q.startswith('mason::') and not q.endswith('::') and any(re.search(r'(?<![\w:])'+re.escape(q)+r'(?!\w)',e) for e in ent): low.add(k)
    tab.append((p.split('/src/llvm/')[1],own,low,read)); 
L4=('BasicBlock.cpp','Value.cpp','Base64Test.cpp','JSONTest.cpp')
print('reader\town file\tnamed by differing entities\tall it reads')
for p,a,b,c in sorted(tab,key=lambda t:t[0]): print(p,len(a),len(b),len(c),sorted(name.get(k,k) for k in b)[:9],sep='\t')
for t,sel in(('JSON+Base64',[x for x in tab if x[0].endswith(('/Base64Test.cpp','/JSONTest.cpp'))]),('all 14',tab),('the 4',[x for x in tab if x[0].endswith(tuple('/'+q for q in L4))])):
    u=lambda i:set().union(*(x[i] for x in sel)); print(t,len(sel),'| own file',len(u(1)),'| named',len(u(2)),'| own+named',len(u(1)|u(2)),'| all read',len(u(3)),'of',len(M),'| readers with 0 movers of their own',sum(not x[1] for x in sel),'| own file, and all read where the own file has none',len(set().union(*(x[3] if not x[1] else x[1] for x in sel))))
