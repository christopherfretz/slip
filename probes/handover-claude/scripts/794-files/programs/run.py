# run.py <slip> <out dir under $BUILD/794-scratch> <names, comma, prefix*> <standards> <commands> <modes> [flags]
import subprocess,os,shutil,json,sys,fnmatch,glob
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); from progs import S
exe,o,names,stds,cmds,modes=sys.argv[1:7]; flags=sys.argv[7:]; T='$BUILD/794-scratch/'+o
CC={'clang19':'/usr/bin/clang++-19','gcc14':'/usr/bin/g++-14','gcc13':'/usr/bin/g++-13'}
MO={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','20'],'ordinary':[]}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
pick=[n for n in S if any(fnmatch.fnmatch(n,p) for p in names.split(','))]
opt=[f for f in flags if not f.startswith('--')]; more=[f for f in flags if f.startswith('--')]
def val(d,s):
    r=[]
    for cc in CC.values():
        p=subprocess.run([cc,'-std='+s,'-w',*opt,'-I.',*sorted(f for f in os.listdir(d) if f.endswith('.cpp')),'-o','../x'],cwd=d,capture_output=True)
        r.append(subprocess.run([d+'/../x']).returncode if p.returncode==0 else 'CE')
    return r
def one(a):
    n,s,c,m=a; d=f'{T}/{n}-{s}-{c}-{m}'; shutil.rmtree(d,ignore_errors=True)
    os.makedirs(d+'/src/dep')
    for f,t in S[n].items(): open(d+'/src/'+f,'w').write(t)
    us=sorted(f for f in S[n] if f.endswith('.cpp'))
    json.dump([{"directory":d+'/src',"file":u,"arguments":[CC[c],"-std="+s,*opt,"-I.","-c",u]} for u in us],open(d+'/cdb.json','w'))
    p=subprocess.run([exe,'migrate','run','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',d+'/src','--readonly',d+'/src/dep','--closed-world','--store',d+'/st','-j','1','--patch',d+'/p','--summary',d+'/q','--relative-to',d+'/src']+MO[m]+more,capture_output=True,text=True,env=env); open(d+'/out','w').write(p.stdout+p.stderr)
    q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    old=val(d+'/src',s); t=open(d+'/p').read() if os.path.exists(d+'/p') else ''; new='nothing'
    if t: subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d+'/src'); new=val(d+'/src',s)
    shutil.rmtree(d+'/st',ignore_errors=True)
    e=','.join(sorted({f"{x['result']}:{x.get('moved_entities')}" for x in q.get('emitted') or []}))
    eq=(p.stdout+p.stderr).count('equal rows accepted')
    un=[(u.get('verify') or {}, u.get('why') or u.get('reason') or '') for u in q.get('unconfirmed') or []]
    return f"{n} {s} cmd={c} {m} rc={p.returncode} {q.get('stop_reason')} moved_ends=[{e}] eq={eq} | {old} -> {new} {str(un)[:160] if un else ''}"
J=[(n,s,c,m) for n in pick for s in stds.split(',') for c in cmds.split(',') for m in modes.split(',')]
with ThreadPoolExecutor(6) as P:
    for l in P.map(one,J): print(l,flush=True)
