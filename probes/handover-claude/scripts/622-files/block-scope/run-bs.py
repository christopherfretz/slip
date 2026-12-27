import json,os,re,shutil,subprocess as sp,sys
D='$BUILD/scratch/keys'; B={'main':'$BUILD/target/617m/release/slip','eng':'$BUILD/630-scratch/slip-eng-06efae226d'}
E={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','SLIP_JOBSERVER_FIFO','JOBSERVER_FIFO')}; E['SLIP_HARNESS']='1'
def r(c,w): return sp.run(c,cwd=w,env=E,capture_output=True,text=True)
def val(d,std):
    o=[]
    for c in('clang++-19','clang++-19 -O2','g++-13','g++-13 -O2','g++-14','g++-14 -O2'):
        o.append('CE' if r([*c.split(),'-w','-std=c++'+std,'m.cpp','-o','x'],d).returncode else str(r(['./x'],d).returncode))
    return '/'.join(o)
for n in sys.argv[1:]:
  for std in('20','23'):
    for lvl in('clang++-19',):
      for b,x in B.items():
        W=f'{D}/out/{n}-{std}-{lvl}-{b}'; shutil.rmtree(W,ignore_errors=True); os.makedirs(W); shutil.copytree(f'{D}/{n}',W+'/src')
        for t in('id','mv'): shutil.copytree(W+'/src',f'{W}/{t}')
        s=open(W+'/mv/m.cpp').read().replace('namespace legacy','namespace acme').replace('legacy::g','acme::g'); open(W+'/mv/m.cpp','w').write(s)
        json.dump([{'directory':W+'/src','file':'m.cpp','arguments':[lvl,'-std=c++'+std,'-c','m.cpp']}],open(W+'/cdb.json','w')); open(W+'/move.txt','w').write('relocate legacy => :: acme\n')
        o=['--owned','src','--readonly','src/dep','--store','st','-j','1']
        p=r([x,'parse','--db','cdb.json',*o],W); m=re.search(r'^plan (\S+)',p.stdout+p.stderr,re.M)
        if not m: print(n,std,lvl,b,'PARSE',p.stderr[:200]); continue
        P=m[1]; print(n,'c++'+std,lvl,b,'parse',p.returncode)
        q=r([x,'declare','--plan',P,'--from','move.txt','--out','d.decl',*o],W)
        if q.returncode: print('   declare',q.stderr[:200])
        for t in('id','mv'):
            v=r([x,'verify','--plan',P,*(['--declared','d.decl'] if t=='mv' else []),'--root','src','--post',t,'--store','st','-j','1'],W); T=v.stdout+v.stderr; open(f'{W}/{t}.log','w').write(T)
            c=sorted(set(re.sub(r'observers.*','',l.replace(W,'')).strip() for l in T.split('\n') if l.startswith('not_waived') or re.match('  (pre|post) ',l)))
            print('  ',t,'rc',v.returncode,re.findall(r'^verdict (.*)',T,re.M),re.findall(r'^finding (\S+)',T,re.M),c)
        for mode,a in (('old',[]),('ladders',['--site-ladders','--judge-rounds','10']),('judged',['--judged-control'])):
            if b=='main' and mode=='judged' or b=='eng' and mode!='judged': continue
            f=r([x,'migrate','run','-j','1','--from','legacy','--to','acme','--db','cdb.json','--owned','src','--readonly','src/dep','--store','s-'+mode,*a,'--relative-to','src','--patch',mode+'.patch','--summary',mode+'.json'],W)
            pb=os.path.exists(f'{W}/{mode}.patch') and os.path.getsize(f'{W}/{mode}.patch')>0; e=''
            if pb:
                shutil.copytree(W+'/src',f'{W}/a-{mode}'); sp.run(['patch','-s','-p0','-i',f'../{mode}.patch'],cwd=f'{W}/a-{mode}'); e=val(f'{W}/a-{mode}',std)
            print('   run',mode,'published '+e if pb else 'NOTHING rc %d'%f.returncode)
    print('  VALUES',n,std,'before',val(W+'/src',std),'by hand after',val(W+'/mv',std))
