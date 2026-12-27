import sys,json,subprocess,shutil,pathlib,os
sys.path.insert(0,'$BUILD/619-scratch'); sys.argv=['x']+sys.argv[1:]
slip=sys.argv[1]; tag=sys.argv[2]
env={**{k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')},'SLIP_HARNESS':'1'}
def sh(c,d): return subprocess.run(c,cwd=d,capture_output=True,text=True,env=env,timeout=300)
for s,n in(('inner6','ctor-var-found-sm-wrong'),('inner6','beside-plain--sm-wrong'),('inner','ret-foundreq-sm-wrong'),('inner','ret-foundreq-vt-wrong')):
  q=__import__(s).P[n]
  for std in('c++20','c++23'):
    w=pathlib.Path(f'$BUILD/scratch/w4/{tag}-{n}-{std}'); shutil.rmtree(w,ignore_errors=True)
    for d in('s','dep'): (w/d).mkdir(parents=True)
    (w/'dep/d.h').write_text(q[0]); (w/'s/m.cpp').write_text('#include "d.h"\n'+q[1])
    (w/'cdb.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['g++-13','--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}]))
    o=sh([slip,'migrate','run','--closed-world','--db','cdb.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store','st','-j','1','--patch','p','--summary','q','--relative-to','s','--judged-control','--judge-rounds','40'],w)
    try: stop=json.loads((w/'q').read_text()).get('stop_reason')
    except Exception: stop='ERR '+o.stderr[-200:]
    p=w/'p'; v={}
    if p.exists() and p.stat().st_size:
      shutil.copytree(w/'s',w/'post'); sh(['patch','-p0','-s','-d',str(w/'post'),'-i',str(p)],w)
      for cc in('g++-13','g++-14','clang++-19'):
        v[cc]=[]
        for d in('s','post'):
          b=sh([cc,'-std='+std,'-I',str(w/'dep'),str(w/d/'m.cpp'),'-o',str(w/'x')],w); v[cc].append(sh([str(w/'x')],w).returncode if b.returncode==0 else 'nobuild')
    print(tag,n,std,stop,v or 'nothing published',flush=True)
