import sys,json,os,subprocess,pathlib,shutil,io,contextlib
N='$NOTES/'
sys.path[:0]=[N+'619-files',N+'619-files/scripts',N+'619-files/cxx17','$BUILD/hdr-scratch']
S,tag=sys.argv[1:3]; env={**{k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')},'SLIP_HARNESS':'1'}
def sh(c,d): return subprocess.run(c,cwd=d,capture_output=True,text=True,env=env,timeout=200)
with contextlib.redirect_stdout(io.StringIO()):
    a=sys.argv; sys.argv=['x','lead','sat']; mods={s:__import__(s) for s in('sat','norow')}; sys.argv=a
for s,n in(('sat','start/unsat/c'),('norow','start/noexcept/ret')):
  q=mods[s].P[n]
  for word in('g++-13','clang++-19'):
    w=pathlib.Path(f'$BUILD/scratch/clang28/{tag}-{s}-{word}'); shutil.rmtree(w,ignore_errors=True)
    for d in('s','dep'): (w/d).mkdir(parents=True)
    (w/'dep/d.h').write_text(q[0]); (w/'s/m.cpp').write_text('#include "d.h"\n'+q[1])
    if tag=='C' and word=='g++-13': print('---',s,n); print(q[0]); print(q[1])
    (w/'c.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':[word,'--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13','-std=c++20','-I'+str(w/'dep'),'-c','m.cpp']}]))
    o=sh([S,'migrate','run','--closed-world','--db','c.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store','st','-j','1','--patch','p','--summary','q','--relative-to','s','--judged-control','--judge-rounds','40'],w)
    try: stop=json.loads((w/'q').read_text())['stop_reason']
    except Exception: stop='ERR '+o.stderr[-200:]
    v={}
    if (w/'p').exists() and (w/'p').stat().st_size:
      shutil.copytree(w/'s',w/'post'); sh(['patch','-p0','-s','-d','post','-i',str(w/'p')],w)
      for cc in('g++-13','g++-14','clang++-19'):
        r=[]
        for d in('s','post'):
          b=sh([cc,'-std=c++20','-w','-Idep',d+'/m.cpp','-o','x'],w); r.append(sh(['./x'],w).returncode if b.returncode==0 else 'refused')
        v[cc]=r
    print(tag,s,n,'command',word,stop,v or 'nothing published',flush=True)
