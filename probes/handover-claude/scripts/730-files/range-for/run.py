import sys,json,os,subprocess,shutil
B=sys.argv[1]; W='$BUILD/lead718/rf'
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
CC=['clang++-19','clang++-22','g++-13','g++-14']
def val(d,std):
    o=[]
    for c in CC:
        for O in('-O0','-O2'):
            r=subprocess.run([c,'-std='+std,O,'-w','-I.','m.cpp','-o',W+'/prog'],cwd=d,capture_output=True,text=True)
            o.append(str(subprocess.run([W+'/prog']).returncode) if r.returncode==0 else 'NO')
    return '/'.join(o)
for prog in sys.argv[2].split(','):
  for std in('c++17','c++20','c++23'):
    for name,m in(('ord',[]),('lad',['--site-ladders','--judge-rounds','20']),('eng',['--judged-control','--judge-rounds','40'])):
        w=f'{W}/w'; shutil.rmtree(w,ignore_errors=True); shutil.copytree(f'{W}/{prog}',w+'/src')
        json.dump([{'directory':w+'/src','file':'m.cpp','arguments':['clang++-19','-std='+std,'-I.','-c','m.cpp']}],open(w+'/c.json','w'))
        r=subprocess.run([B,'migrate','run','--db','c.json','--from','legacy','--to','acme','--owned','src','--readonly','src/dep','--store','st','-j','2','--patch','p','--summary','q','--relative-to',w+'/src','--closed-world',*m],cwd=w,env=env,capture_output=True,text=True)
        try: s=json.load(open(w+'/q'))['stop_reason']
        except Exception: s=r.stderr[-150:]
        b=val(w+'/src',std); p=open(w+'/p').read() if os.path.exists(w+'/p') else ''
        a='-'
        if p:
            x=subprocess.run(['git','apply','--unsafe-paths','../p'],cwd=w+'/src',capture_output=True,text=True,env={**env,'GIT_CEILING_DIRECTORIES':W})
            if x.returncode: x=subprocess.run('patch -s -p1 < ../p',shell=True,cwd=w+'/src',capture_output=True,text=True)
            a=val(w+'/src',std) if x.returncode==0 else 'PATCH '+x.stderr[-80:]+x.stdout[-80:]
        print(prog,std,name,r.returncode,s,b,'->',a,flush=True)
