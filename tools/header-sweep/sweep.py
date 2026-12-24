"""python3 sweep.py <label> <slip> <row> <headers, by commas | all> [eng | lad | ord]

One program per standard header: the header, one struct in `legacy`, a main that uses it. Slip moves `legacy` to `acme`. Prints how many
move, with the header names under each end; for one that does not move, a verify of the hand-made image and the causes that are not
waived. A published patch is compiled and compared (../compare).
Row = <level>-<libstdc++>-<standard>: 22-13-23 (g++-13 as compiler name), 19-13-23 (clang++-19), 22-16-26 (g++-16 with reflection).
The front end takes its Clang compatibility level from the compiler's NAME: clang++-19 is 19, every other name is 22.
Environment: SLIP_WORK (results in $SLIP_WORK/header-sweep/<label>), GCC16 (for the rows with 16), J (runs at once, default 8)."""
import sys,os,json,subprocess,shutil,re
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','compare')); import pair
from concurrent.futures import ThreadPoolExecutor
W=os.environ.get('SLIP_WORK','/build'); G=os.environ.get('GCC16',W+'/gcc16'); I16=G+'/usr/local/include/c++/16.1.0'; X=['-nostdinc++','-isystem',I16,'-isystem',I16+'/x86_64-linux-gnu','-isystem',I16+'/backward']; G16=G+'/g++-16'
C=lambda v:'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/%s'%v
def argv(row,slip=True):
    lv,lib,std=row.split('-')
    if lib=='16': return ([G16] if lv=='22' else ['clang++-19'])+['-std=c++'+std]+(['-freflection'] if std=='26' and lv=='22' else [])+X
    return (['g++-'+lib,'-std=c++'+std]+([C(lib)] if slip else []) if lv=='22' else ['clang++-19','-std=c++'+std,C(lib)])
ALL='''algorithm any array atomic barrier bit bitset cassert cctype cerrno cfenv cfloat charconv chrono cinttypes climits clocale cmath codecvt compare complex concepts condition_variable coroutine csetjmp csignal cstdarg cstddef cstdint cstdio cstdlib cstring ctime cuchar cwchar cwctype deque exception execution expected filesystem format forward_list fstream functional future generator initializer_list iomanip ios iosfwd iostream istream iterator latch limits list locale map memory memory_resource mutex new numbers numeric optional ostream print queue random ranges ratio regex scoped_allocator semaphore set shared_mutex source_location span spanstream sstream stack stacktrace stdexcept stdfloat stop_token streambuf string string_view strstream syncstream system_error thread tuple type_traits typeindex typeinfo unordered_map unordered_set utility valarray variant vector version flat_map flat_set mdspan debugging inplace_vector hazard_pointer rcu text_encoding simd contracts meta linalg'''.split()
OPT={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','TM_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
label,S,row,hs=sys.argv[1:5]; mode=sys.argv[5] if len(sys.argv)>5 else 'eng'; hs=ALL if hs=='all' else hs.split(',')
S=os.path.abspath(S); O=f'{W}/header-sweep/{label}'; os.makedirs(O,exist_ok=True)
def sh(a,cwd,t=400):
    try: return subprocess.run(['nice','-n','5',*a],cwd=cwd,env=env,capture_output=True,text=True,errors='replace',timeout=t)
    except subprocess.TimeoutExpired: return None
def one(h):
    d=f'{O}/{row}-{mode}-{h}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/s'); os.makedirs(d+'/post')
    t=f'#include <{h}>\nnamespace legacy {{ struct S {{ int n = 3; }}; }}\nint main() {{ legacy::S s; return s.n; }}\n'
    open(d+'/s/a.cpp','w').write(t); open(d+'/post/a.cpp','w').write(t.replace('legacy','acme'))
    json.dump([dict(directory=d,file=d+'/s/a.cpp',arguments=argv(row)+['-c',d+'/s/a.cpp'])],open(d+'/c.json','w'))
    if True:
        p=sh([*argv(row,False),'-fsyntax-only',d+'/s/a.cpp'],d)
        if p is None or p.returncode: return h,'does not compile',[]
    p=sh([S,'migrate','run','--db','c.json','--from','legacy','--to','acme','--owned',d+'/s','--closed-world','--store',d+'/st','-j','1','--summary',d+'/q','--patch',d+'/p','--relative-to',d+'/s',*OPT[mode]],d)
    if p is None: return h,'timeout',[]
    try: r=json.load(open(d+'/q')).get('stop_reason')
    except Exception: r='ERR '+(p.stderr or p.stdout)[-160:]
    if os.path.exists(d+'/p') and os.path.getsize(d+'/p'):
        shutil.copytree(d+'/s',d+'/own'); subprocess.run(['patch','-p0','-s','-d',d+'/own'],input=open(d+'/p').read(),text=True,capture_output=True)
        a=argv(row,False); v,i=pair.pair(d+'/s/a.cpp',d+'/own/a.cpp',pair.All('legacy','acme'),a[0],a[1:]+['-O0'])
        moved='acme' in open(d+'/own/a.cpp').read()
        open(O+'/named-'+row,'a').write(json.dumps([h,v,i.get('entities'),i.get('naming_moved')])+'\n'); K=f'{O}/kept/{row}/{h}'; shutil.rmtree(K,ignore_errors=True); os.makedirs(K); shutil.copytree(d+'/s',K+'/s'); shutil.copytree(d+'/own',K+'/post'); json.dump(dict(cc=a[0],flags=a[1:],a='s/a.cpp',b='post/a.cpp',stay=[]),open(K+'/k.json','w')); shutil.rmtree(d); return h,'moves',[] if v=='equal' and moved else ['COMPARISON '+v+' '+json.dumps(i)[:400]+('' if moved else ' PATCH DOES NOT MOVE')]
    open(d+'/rule','w').write('relocate legacy => :: acme\nenumerate\n'); A=['--store',d+'/v','--owned',d+'/s']
    p=sh([S,'parse','-j','1','--db','c.json',*A],d); m=re.search(r'^plan (\S+)',p.stdout if p else '',re.M)
    if not m: return h,r,['parse: '+(p.stderr[-300:] if p else 'timeout')]
    p=sh([S,'declare','-j','1','--plan',m[1],'--from',d+'/rule','--out',d+'/r.out',*A,'--root',d+'/s','--post',d+'/post'],d)
    p=sh([S,'verify','-j','1','--plan',m[1],'--declared',d+'/r.out','--root',d+'/s','--post',d+'/post','--store',d+'/v','--report',d+'/rep'],d)
    try: v=json.load(open(d+'/rep'))
    except Exception: return h,r,['verify: '+(p.stderr[-300:] if p else 'timeout')]
    out=[]
    for n in v.get('not_verified') or []:
        if n.get('message'): out.append('message '+n['message'][:300])
        for w in n.get('not_waived') or []:
            g=[g for g in (v.get('findings') or {}).get('groups',[]) if g.get('cause')==w['cause']]
            nm=sorted({f"{x.get('name','')[:150]} @{os.path.basename(x.get('file') or '?')}:{((x.get('where') or {}).get('pre') or {}).get('line')}" for x in g})
            out.append(f"{w['rule']} {w['cause']} [{w.get('kind')}] keys {w.get('keys')} :: "+' ;; '.join(nm[:6]))
    shutil.rmtree(d+'/st',ignore_errors=True); shutil.rmtree(d+'/v',ignore_errors=True)
    return h,r,out or ['verdict '+str(v.get('verdict'))]
with ThreadPoolExecutor(int(os.environ.get('J','8'))) as ex, open(f'{O}/{row}-{mode}.jsonl','w') as f:
    R=[]
    for x in ex.map(one,hs): R.append(x); f.write(json.dumps(x)+'\n'); f.flush()
g={}
for h,r,c in R: g.setdefault(r,[]).append(h)
print('moves with the comparison equal on the own patch:',sum(r=='moves' and not c for h,r,c in R),'of',sum(r=='moves' for h,r,c in R))
print('emits something that names a moved entity:',sum(1 for l in set(open(O+'/named-'+row)) if json.loads(l)[3]),'of',len(set(open(O+'/named-'+row))))
for k in g: print(f'== {label} {row} {mode} {k}: {len(g[k])}:',' '.join(g[k]))
for h,r,c in R:
    for l in c: print('  ',h,'|',l)
