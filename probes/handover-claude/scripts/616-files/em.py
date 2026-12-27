import subprocess,json,pathlib,shutil,sys,os
from concurrent.futures import ThreadPoolExecutor
S='$BUILD/616-scratch/slip-head-rel'
HEAD='''namespace acme { struct E {}; template <class T> char f(const T &, ...); }
namespace legacy { int f(const acme::E &, int); }
using acme::E;
template <class T> struct Z { ~Z() noexcept(sizeof(f(T{}, 0)) == 1) {} };
struct M { ~M() {} };
'''
RULE='''relocate legacy => :: acme
existing acme::E
existing template <class> char acme::f(const type-parameter-0-0 &, ...)
'''
V='(sizeof(f(E{}, 0)) == 1 ? 7 : 50)'; VT=V.replace('E{}','T{}')
def run(n,pre,post,std,rule=RULE):
    d=pathlib.Path('$BUILD/616-scratch/em')/f'{n}-{std}'
    if d.exists(): shutil.rmtree(d)
    (d/'s').mkdir(parents=True); (d/'post').mkdir(); (d/'s/m.cpp').write_text(pre); (d/'post/m.cpp').write_text(post); (d/'r').write_text(rule)
    (d/'cdb').write_text(json.dumps([{'directory':str(d/'s'),'file':'m.cpp','command':f'clang++ -std={std} -c m.cpp'}]))
    e=dict(os.environ); e.pop('SLIP_HARNESS',None)
    def sh(*a): return subprocess.run([S,*map(str,a)],capture_output=True,text=True,cwd=d,env=e)
    o=sh('parse','-j','1','--db','cdb','--store','st','--owned','s'); plan=next((l[5:].strip() for l in o.stdout.splitlines() if l.startswith('plan ')),None)
    img=['--root',d/'s','--post',d/'post']
    q=sh('declare','--plan',plan,'--store','st','--from','r','--out','d.decl','--owned','s',*img)
    if q.returncode: return n,std,'DECLARE '+q.stderr[-500:]
    q=sh('verify','-j','1','--plan',plan,'--store','st','--declared','d.decl','--locate','64','--report','rep',*img)
    j=json.loads((d/'rep').read_text()); return n,std,j['verdict'],[(g['kind'],g['name']) for g in j['findings']['groups']]
def check(P):
    J=[]
    for n,p in P.items():
        w=HEAD+p.replace('@',V).replace('%',VT)+'\n'; r=w.replace('int f(const acme::E &, int);','int k(const acme::E &, int);')
        for s in ('c++17','c++20','c++23'):
            for m,t in ((n,w),(n+'-right',r)): J.append((m,t,t.replace('namespace legacy','namespace acme'),s))
    with ThreadPoolExecutor(6) as ex: return list(ex.map(lambda a:run(*a),J))
if __name__=='__main__':
    P=eval(open(sys.argv[1]).read()); last={}
    for r in check(P):
        k=str(r[2:]); 
        if last.get(r[0])!=k: print(*r)
        last[r[0]]=k
