# stage.py <A> <B> <std,..>: parse with one build, declare and verify with the other, against all with the other
import json,os,subprocess,shutil,sys
A,B=sys.argv[1:3]
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','TM_JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
V={}; exec(open('vp12.py').read()); W='work-stage'
def go(d,p,q,rule,pre_verify=None):
 shutil.rmtree(d+'/st',ignore_errors=True); P=d+'/pre'; Q=d+'/post'
 sh=lambda b,*a: subprocess.run([b,*a],cwd=d,env=env,capture_output=True,text=True)
 r=sh(p,'parse','--db','cdb.json','--store','st','-j','1','--owned',P,'--readonly',P+'/dep')
 plan=[l.split()[1] for l in r.stdout.splitlines() if l.startswith('plan ')]
 assert plan,r.stdout+r.stderr
 open(d+'/rule.txt','w').write(rule)
 r=sh(q,'declare','--plan',plan[0],'--store','st','--from','rule.txt','--out','d.decl','--owned',P,'--readonly',P+'/dep','--root',P,'--post',Q)
 out=[r.returncode,'\n'.join(l for l in r.stdout.splitlines() if 'enumerat' in l)+r.stderr[:200]]
 if r.returncode: return out
 for rnd,b in ((1,pre_verify),(2,q)):
  if b is None: continue
  if os.path.exists(d+'/rep.json'): os.remove(d+'/rep.json')
  sh(b,'verify','--plan',plan[0],'--store','st','--round',str(rnd),'--declared','d.decl','--root',P,'--post',Q,'--findings','1000','--locate','1000','--report','rep.json')
 j=json.load(open(d+'/rep.json')); 
 return out+[j['verdict'],sorted((x.get('kind'),x.get('name')) for x in (j.get('findings') or {}).get('groups',[])),{k:v for k,v in j['observers'].items() if k!='plan'}]
bad=n_=split=0
for n,(pre,post) in V.items():
 for std in sys.argv[3].split(','):
  d=f'{W}/{n}-{std[3:]}'; shutil.rmtree(d,ignore_errors=True)
  for s,fs in(('pre',pre),('post',{**pre,**post})):
   for p,t in fs.items(): os.makedirs(os.path.dirname(f'{d}/{s}/{p}'),exist_ok=True); open(f'{d}/{s}/{p}','w').write(t)
  P=d+'/pre'; json.dump([{'directory':P,'file':'m.cpp','arguments':['clang++-19','-std='+std,'-I.','-c','m.cpp']}],open(d+'/cdb.json','w'))
  for rule,rn in(('relocate legacy => :: acme\n','rule'),('relocate legacy => :: acme\nenumerate\n','enum')):
   f={b:go(d,b,b,rule) for b in(A,B)}
   split+=f[A]!=f[B]
   if n in('m-right','m-lost') : print(n,std,rn,'A',str(f[A])[:300],'\n    B',str(f[B])[:300])
   for x,y,l in((A,B,'old->new'),(B,A,'new->old')):
    for k,r in(('parse',go(d,x,y,rule)),('verify',go(d,y,y,rule,x))):
     n_+=1
     if r!=f[y]: bad+=1; print(n,std,rn,l,k,'\n   mixed',str(r)[:400],'\n   alone',str(f[y])[:400],flush=True)
print('checked',n_,'cases where the builds disagree',split,'different',bad)
