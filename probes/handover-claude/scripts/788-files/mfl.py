# m.py <binary> <std,..> [name substring] : small programs x modes
import json,os,subprocess,shutil,sys
from concurrent.futures import ThreadPoolExecutor
B=sys.argv[1]; STDS=sys.argv[2].split(','); PAT=sys.argv[3] if len(sys.argv)>3 else ''
MODES=os.environ.get('MODES','engine,ladders,ordinary').split(',')
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
M={'engine':['--judged-control','--judge-rounds','40','--closed-world'],'ladders':['--site-ladders','--judge-rounds','20','--closed-world'],'ordinary':['--closed-world']}
S={}; FL=os.environ.get('FLAGS','').split()
exec(open(os.environ.get('PROGS','$BUILD/783-scratch/progs.py')).read())
W=os.environ.get('OUT','$BUILD/783-scratch/w-'+os.path.basename(B))
def val(d,cc,std,mains):
 o=d+'/x-'+cc
 r=subprocess.run([cc,'-std='+std,*FL,'-I',d,*mains,'-o',o],capture_output=True,text=True)
 return 'noc' if r.returncode else subprocess.run([o]).returncode
def one(a):
 n,std,m=a; fs=dict(S[n]); pol=fs.pop('pol','')
 d=f'{W}/{n}-{std[3:]}-{m}'; shutil.rmtree(d,ignore_errors=True)
 for p,t in fs.items(): os.makedirs(os.path.dirname(d+'/'+p),exist_ok=True); open(d+'/'+p,'w').write(t)
 os.makedirs(d+'/dep',exist_ok=True)
 mains=[d+'/'+p for p in fs if p.endswith('.cpp')]
 json.dump([{'directory':d,'file':f,'arguments':['clang++-19','-std='+std,*FL,'-I',d,'-c',f]} for f in mains],open(d+'/cdb.json','w'))
 cmd=[B,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--store','st','-j','2','--patch','p','--summary','q.json','--relative-to',d,*M[m],*os.environ.get('EXTRA','').split()]
 if pol: open(d+'/pol','w').write(pol); cmd+=['--policy','pol']
 open(d+'/cmd','w').write(' '.join(cmd))
 b=[val(d,cc,std,mains) for cc in('clang++-19','g++-13')]
 r=subprocess.run(cmd,env=env,cwd=d,capture_output=True,text=True)
 open(d+'/out','w').write(r.stdout+r.stderr)
 q=json.load(open(d+'/q.json')) if os.path.exists(d+'/q.json') else {}
 p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; v='-'
 if p: subprocess.run(['patch','-p0','-s','-i','p'],cwd=d); v=[val(d,cc,std,mains) for cc in('clang++-19','g++-13')]
 flag='' if v=='-' or v==b else '  <<<<<< WRONG'
 return f"{n:28} {std} {m:9} {str(q.get('stop_reason')):14} {b} -> {v} files {sorted(l[4:] for l in p.splitlines() if l.startswith('+++'))}{flag}"
J=[(n,s,m) for n in S if PAT in n for s in STDS for m in MODES]
with ThreadPoolExecutor(3) as ex:
 for l in ex.map(one,J): print(l,flush=True)
