import sys,json,subprocess,os,re,shutil
from guide import P,B
for v in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO'): os.environ.pop(v,None)
os.environ['SLIP_HARNESS']='1'
def sh(a,cwd): return subprocess.run(a,cwd=cwd,capture_output=True,text=True,timeout=100)
for cc in('clang++-19','g++-13'):
 for STD in('c++20','c++23'):
  D=f'$BUILD/802-scratch/adl/gv-{cc}-{STD}'; shutil.rmtree(D,ignore_errors=True)
  for x in('s','post'): os.makedirs(D+'/'+x)
  os.makedirs(D+'/dep'); db=[]
  for n,(h,m) in P.items():
    open(f'{D}/dep/{n}.h','w').write(h)
    for d,t in(('s',m),('post',m.replace('legacy','acme'))): open(f'{D}/{d}/{n}.cpp','w').write(f'#include "{n}.h"\n'+t)
    db.append({'directory':D+'/s','file':n+'.cpp','command':f'/usr/bin/{cc} -std={STD} -I{D}/dep -c {n}.cpp'})
  json.dump(db,open(D+'/cdb.json','w')); open(D+'/r.txt','w').write('relocate legacy => :: acme\n'); said={}
  for b,s in B.items():
    st='st-'+b; o=sh([s]+f'parse --db cdb.json --store {st} -j 4'.split(),D); m=re.search(r'^plan (\S+)',o.stdout,re.M)[1]
    im=['--root',D+'/s','--post',D+'/post']
    d=sh([s]+f'declare --plan {m} --store {st} --from r.txt --out {st}.decl --owned s --readonly dep'.split()+im,D); assert d.returncode==0,d.stderr
    v=sh([s]+f'verify --plan {m} --store {st} -j 8 --declared {st}.decl --limit 1000 --report {st}.json'.split()+im,D)
    r=json.load(open(f'{D}/{st}.json')); nv={q['main'].split('/')[-1][:-4]:'refused '+','.join(sorted({w['cause'] for w in q.get('not_waived',[])})) for q in r.get('not_verified',[])}
    bo={q['main'].split('/')[-1][:-4] for q in r.get('verified_by_outcome',[])}
    for n in P: said[n,b]='BY OUTCOME' if n in bo else nv.get(n,'VERIFIED')
  for n in P: print(cc,STD,n,'| main',said[n,'main'],'| port',said[n,'port'])
