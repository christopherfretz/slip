# h.py <out> <name=bin[:T737],..> <modes> <stds> [regex]: programs of WP-737. Prints values clang++-19/g++-13 before -> after | stop | verdict-ish | patched files | reason
import sys,os,json,subprocess,shutil,re
from concurrent.futures import ThreadPoolExecutor
MODE={'ord':[],'lad':['--site-ladders','--judge-rounds','20'],'eng':['--judged-control','--judge-rounds','40']}; CC=['clang++-19','g++-13']
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
exec(open('$BUILD/737-scratch/progs.py').read())
def val(c,std,d,x):
  r=subprocess.run([c,'-std='+std,'-w','-I'+d,*[d+'/'+f for f in sorted(os.listdir(d)) if f.endswith('.cpp')],'-o',x],capture_output=True,text=True)
  if r.returncode: return 'ERR'
  q=subprocess.run([x],capture_output=True,text=True); return f'{q.returncode}'+(':'+q.stdout.strip() if q.stdout.strip() else '')
def one(t):
  n,std,mode,(w,exe)=t; exe,_,lev=exe.partition(':'); d=f'{OUT}/{n}-{std}-{mode}-{w}'; shutil.rmtree(d,ignore_errors=True); s=d+'/src'
  F=P[n]; os.makedirs(s+'/dep')
  for p,x in F.items(): os.makedirs(os.path.dirname(f'{s}/{p}'),exist_ok=True); open(f'{s}/{p}','w').write(x)
  src=[p for p in F if p.endswith('.cpp')]
  json.dump([{'directory':s,'file':f'{s}/{p}','arguments':['clang++-19','-I'+s,'-std='+std,'-c',f'{s}/{p}']} for p in src],open(d+'/cdb.json','w'))
  e=dict(env,T737LOG=d+'/log'); 
  if lev: e['T737']=lev
  x=subprocess.run(['nice',exe,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','1','--db',d+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p']+MODE[mode],capture_output=True,text=True,env=e)
  open(d+'/err','w').write(x.stderr); open(d+'/out','w').write(x.stdout); p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
  V=mode=='eng' and w=='p'; a=[val(c,std,s,d+'/x') if V else '?' for c in CC]; post=['-']*2; ver='-'
  if p:
    shutil.copytree(s,d+'/g'); q=subprocess.run(['patch','-p0','-s'],cwd=d+'/g',input=p,text=True,capture_output=True); post=['PATCH']*2 if q.returncode else [val(c,std,d+'/g',d+'/x') if V else 'pub' for c in CC]
  st='EXIT '+x.stderr.strip()[-200:].replace('\n',' '); pub=''
  try:
    q=json.load(open(d+'/q')); st=q['stop_reason']; pb=q['rounds'][-1].get('publication') or {}; pub='unver=%s'%pb.get('unverified')
  except Exception: pass
  left=sum(l.startswith('+') and 'using' in l and 'legacy' in l+'' for l in p.split('\n'))
  bad=' WRONG' if V and p and a!=post else ''
  rej=re.findall(r'error: (.*)',x.stdout+x.stderr)[:1]
  import hashlib; ph=hashlib.sha1(p.encode()).hexdigest()[:10]; shutil.rmtree(d,ignore_errors=True)
  return f"{n} {std} {mode} {w} {'/'.join(a)} -> {'/'.join(post)} | {st} {pub} | {'alias/using' if left else ''}{bad} {rej if not p else ''} sha={ph}"
if __name__=='__main__':
  OUT='$BUILD/737-scratch/w/'+sys.argv[1]; bins=[b.split('=') for b in sys.argv[2].split(',')]; rx=sys.argv[5] if len(sys.argv)>5 else ''
  T=[(n,s,m,b) for n in P if re.search(rx,n) for s in ['c++'+v for v in sys.argv[4].split(',')] for m in sys.argv[3].split(',') for b in bins]
  with ThreadPoolExecutor(4) as ex:
    for l in ex.map(one,T): print(l,flush=True)
