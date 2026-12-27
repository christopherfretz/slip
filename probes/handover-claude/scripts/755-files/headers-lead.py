import subprocess,json,os,sys,concurrent.futures as cf
import sys
S=sys.argv[1]; R='$BUILD/scratch/hdr/w'+sys.argv[2]
def run(a):
    h,std,lib,mode=a; n=f'{h}-{std}-{lib}-{mode}'.replace('/','_'); d=f'{R}/{n}'; subprocess.run(['rm','-rf',d]); os.makedirs(d+'/s')
    open(d+'/s/a.cpp','w').write(f'#include <{h}>\nnamespace legacy {{ struct S {{ int n = 3; }}; }}\nint main() {{ legacy::S s; return s.n; }}\n')
    ar=['g++-13','-std='+std,'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13']+['-c',d+'/s/a.cpp']
    json.dump([dict(directory=d,file=d+'/s/a.cpp',arguments=ar)],open(d+'/c.json','w'))
    m={'eng':['--judged-control','--judge-rounds','40'],'lad':['--site-ladders','--judge-rounds','20'],'ord':[]}[mode]
    try: p=subprocess.run([S,'migrate','run','--db',d+'/c.json','--from','legacy','--to','acme','--owned',d+'/s','--closed-world','--store',d+'/st','-j','1','--summary',d+'/q','--patch',d+'/p','--relative-to',d+'/s']+m,capture_output=True,text=True,timeout=80)
    except subprocess.TimeoutExpired: return n,'timeout',0
    try: r=json.load(open(d+'/q')).get('stop_reason')
    except Exception: r='ERR '+(p.stderr or p.stdout)[:120]
    return n,r,os.path.getsize(d+'/p') if os.path.exists(d+'/p') else 0
J=[(h,s,'g13',m) for m in ('eng',) for s in ('c++20','c++23') for h in sys.argv[3].split(',')]
import collections; T=collections.defaultdict(list)
with cf.ThreadPoolExecutor(4) as ex:
    for n,r,z in ex.map(run,J):
        k=n.split('-'); T[(k[3],k[1],r if len(r)<30 else r[:60], 'moves' if z else 'nothing')].append(k[0])
for k in sorted(T): print(*k,len(T[k]),' '.join(T[k]))
