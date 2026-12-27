import subprocess,os,json,shutil,sys
sys.argv=['x','/bin/true','x']+sys.argv[1:]
src=open('$BUILD/727-scratch/f1/hand.py').read().split('CASES=')[0]; exec(src)
for name,exe in (('main','$BUILD/753-scratch/slip-main'),('head','$BUILD/727-scratch/slip-p')):
  for mode,opt in (('engine',['--judged-control','--judge-rounds','40']),('ladders',['--site-ladders','--judge-rounds','20']),('ordinary',[])):
    for std in (17,20,23):
      d=f'$BUILD/727-scratch/f1/run/{name}-{mode}-{std}'; shutil.rmtree(d,ignore_errors=True); r=d+'/src'; put(r,prog('pick'),'legacy')
      json.dump([{'directory':r,'file':'own/m.cpp','arguments':['clang++-19',f'-std=c++{std}','-Idep','-Iown','-c','own/m.cpp','-o','m.o']}],open(d+'/cdb.json','w'))
      o=subprocess.run([exe,'migrate','run','--closed-world','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r+'/own','--readonly',r+'/dep','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',r]+opt,cwd=d,capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'))
      p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; v='nothing published'
      if p:
        shutil.copytree(r,d+'/img'); subprocess.run(['patch','-p0','-s'],cwd=d+'/img',input=p,text=True); v=[val(d+'/img',c,std) for c in ('clang++-19','g++-13')]
      try: s=json.load(open(d+'/q'))['stop_reason']
      except Exception: s=o.stderr[:200]
      print(name,mode,std,'exit',o.returncode,s,[val(r,c,std) for c in ('clang++-19','g++-13')],'->',v,flush=True)
