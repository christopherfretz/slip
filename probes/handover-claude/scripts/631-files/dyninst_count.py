"""Units with an INSTANTIATED variable that needs start-up code (dynamic initialization or a registered destructor),
read from clang's own output (@llvm.global_ctors), without the front end's record.
usage: dyninst_count.py <compile_commands.json> <out.jsonl> <workers> [sample size]"""
import json,sys,re,subprocess,random,shlex,collections
from concurrent.futures import ThreadPoolExecutor
db,out,w=sys.argv[1],sys.argv[2],int(sys.argv[3]); n=int(sys.argv[4]) if len(sys.argv)>4 else 0
c=[x for x in {x['file']:x for x in json.load(open(db))}.values() if not x['file'].endswith(('.c','.S','.s'))]
if n: random.seed(631); c=random.sample(c,min(n,len(c)))
ENT=re.compile(r'\{ i32 \d+, ptr @([\w.$"]+), ptr (null|@[\w.$"]+) \}')
def one(x):
    a=x.get('arguments') or shlex.split(x['command']); b=[]; i=0
    while i<len(a):
        if a[i]=='-o': i+=2; continue
        if a[i] in('-c','-Werror') or a[i].startswith('-Werror='): i+=1; continue
        b.append(a[i]); i+=1
    p=subprocess.run(b+['-w','-S','-emit-llvm','-Xclang','-disable-llvm-passes','-o','-'],cwd=x['directory'],capture_output=True,text=True,errors='replace')
    if p.returncode: return {'file':x['file'],'error':p.stderr[-300:]}
    e=[l for l in p.stdout.split('\n') if l.startswith('@llvm.global_ctors')]; v=[]; internal=0
    for f,d in (ENT.findall(e[0]) if e else []):
        if f.startswith('__cxx_global_var_init'):
            if d=='null': internal+=1
            else: v.append(d[1:].strip('"'))
    names=subprocess.run(['llvm-cxxfilt-19'],input='\n'.join(v),capture_output=True,text=True).stdout.split('\n') if v else []
    return {'file':x['file'],'inst':[m for m in names if '<' in m],'inline':[m for m in names if m and '<' not in m],'internal':internal}
with ThreadPoolExecutor(w) as t, open(out,'w') as o:
    R=[]
    for r in t.map(one,c): R.append(r); o.write(json.dumps(r)+'\n'); o.flush()
ok=[r for r in R if 'error' not in r]; g=[r for r in ok if r['inst'] or r['internal']]
print(f"{out}: C++ units {len(R)}, compiled {len(ok)}, failed {len(R)-len(ok)}")
print(f"  with an instantiated variable that needs start-up code: {len(g)}; two or more: {sum(len(r['inst'])+r['internal']>1 for r in ok)}; internal ones in {sum(r['internal']>0 for r in ok)}")
print(f"  with an ordinary inline variable of that kind: {sum(bool(r['inline']) for r in ok)}")
for k,m in collections.Counter(m for r in ok for m in r['inst']).most_common(25): print(f'  {m:5} {k[:170]}')
for r in g[:12]: print('   ',r['file'].split('/llvm/src/')[-1],len(r['inst']),r['internal'])
