# store.py <A> <B> <std,..>: A's store continued by B, against a fresh store of B (and the same with A and B exchanged)
import json,os,subprocess,shutil,sys,hashlib
A,B=sys.argv[1:3]; STDS=sys.argv[3].split(',')
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','TM_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
M={'engine':['--judged-control','--judge-rounds','40','--closed-world'],'ladders':['--site-ladders','--judge-rounds','20','--closed-world'],'ordinary':['--closed-world']}
S={}; exec(open('progs.py').read())
N=['f1-empty','f1-full','f2-empty','f2-destN','f2-full','tw-dest-overload','tw-relative']
W='work-store'
def run(b,d,m,tag):
 for f in('p','q.json'):
  if os.path.exists(d+'/'+f): os.remove(d+'/'+f)
 r=subprocess.run([b,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--store','st','-j','2','--patch','p','--summary','q.json','--relative-to',d,*M[m]],env=env,cwd=d,capture_output=True,text=True)
 q=json.load(open(d+'/q.json')) if os.path.exists(d+'/q.json') else {}
 p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
 keep={k:v for k,v in q.items() if k in('stop_reason','movers','stayers','plan_state')}
 return r.returncode,q.get('stop_reason'),hashlib.sha256(p.encode()).hexdigest()[:12] if p else '-',json.dumps(keep,sort_keys=True),(r.stderr[-200:] if r.returncode else '')
bad=0
for n in N:
 for std in STDS:
  for m in M:
   for x,y,l in((A,B,'old->new'),(B,A,'new->old')):
    d=f'{W}/{n}-{std[3:]}-{m}-{l[:3]}'; shutil.rmtree(d,ignore_errors=True)
    fs=dict(S[n]); fs.pop('pol','')
    for p,t in fs.items(): os.makedirs(os.path.dirname(d+'/'+p),exist_ok=True); open(d+'/'+p,'w').write(t)
    c=[d+'/'+p for p in fs if p.endswith('.cpp')]
    json.dump([{'directory':d,'file':f,'arguments':['clang++-19','-std='+std,'-I',d,'-c',f]} for f in c],open(d+'/cdb.json','w'))
    first=run(x,d,m,1); cont=run(y,d,m,2); shutil.rmtree(d+'/st'); fresh=run(y,d,m,3)
    ok=cont==fresh; bad+=not ok
    print(f'{n:18} {std} {m:9} {l} first {first[1]} {first[2]} continued {cont[1]} {cont[2]} fresh {fresh[1]} {fresh[2]} {"same" if ok else "DIFFERENT "+str(cont)[:300]}',flush=True)
print('different',bad)
