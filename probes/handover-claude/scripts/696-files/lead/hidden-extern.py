import subprocess,os,json,shutil
S='$BUILD/696-scratch/mig/'; W=os.getcwd(); EXE='$BUILD/target/main-01ba21a98e/release/slip'
def sh(c,d,**k): return subprocess.run(c,cwd=d,capture_output=True,text=True,**k)
def val(d,cc,std,main,O):
    r=sh([cc,f'-std=c++{std}',O,'-I.',main,'../b.cpp','-o','../x'],d)
    return sh(['../x'],d).returncode if r.returncode==0 else 'ERR '+r.stderr[:150]
for t in('const','plain'):
  src=S+f'slip-main01ba20engr1_hidden-extern-{t}/'
  for std in(17,20,23):
    for mn,mode in(('eng',['--judged-control','--judge-rounds','40']),('lad',['--site-ladders','--judge-rounds','20']),('ord',[])):
      d=f'{W}/{t}{std}{mn}'
      if os.path.exists(d): shutil.rmtree(d)
      os.makedirs(d); shutil.copytree(src+'src',d+'/src'); shutil.copy(src+'b.cpp',d+'/b.cpp')
      r=d+'/src'; m=[os.path.relpath(os.path.join(a,f),r) for a,_,fs in os.walk(r) for f in fs if f.endswith('.cpp')][0]; own=os.path.dirname(m)
      t0=open(r+'/'+m).read(); t1=t0.replace('namespace acme { struct E','namespace legacy { struct E').replace('acme::E','legacy::E'); assert t1!=t0; open(r+'/'+m,'w').write(t1)
      json.dump([{'directory':r,'file':m,'arguments':['clang++-19',f'-std=c++{std}','-I.','-c',m,'-o','m.o']}],open(d+'/cdb.json','w'))
      o=sh([EXE,'migrate','run','--closed-world','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',r+'/'+own if own else r+'/'+m,'--readonly',r+'/dep','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',r]+mode,d,env=dict(os.environ,SLIP_HARNESS='1'))
      p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
      line=[t,std,mn,'patch',len(p)] 
      if not p: print(*line,o.stdout[-150:],o.stderr[-250:]); continue
      shutil.copytree(r,d+'/post'); sh(['patch','-p0','-s'],d+'/post',input=p)
      for cc in('clang++-19','g++-13','g++-14'):
          line.append(cc+':'+' '.join(f'{val(r,cc,std,m,O)}->{val(d+"/post",cc,std,m,O)}' for O in('-O0','-O2')))
      print(*line)
