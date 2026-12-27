import subprocess,pathlib,shutil,json,os,sys
S,tag=sys.argv[1:3]; env={**{k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')},'SLIP_HARNESS':'1'}
def sh(c,d): return subprocess.run(c,cwd=d,capture_output=True,text=True,env=env,timeout=200)
FR={'h<>(Arg)':'template <class V> int h(V) { return typename V::T().s; }','h(Arg)':'int h(Arg);'}
for fr,dep in FR.items():
 for std in('c++17','c++20','c++23'):
  for m,fl in(('eng',['--judged-control','--judge-rounds','40']),('lad',['--site-ladders','--judge-rounds','20']),('ord',[])):
   w=pathlib.Path(f'$BUILD/scratch/f466/w-{tag}'); shutil.rmtree(w,ignore_errors=True); (w/'s').mkdir(parents=True); (w/'dep').mkdir()
   plain=fr=='h(Arg)'
   (w/'dep/d.h').write_text('#pragma once\nnamespace legacy { '+('class Arg; ' if plain else '')+dep+' }\n')
   (w/'s/op.h').write_text('#pragma once\n#include "d.h"\nnamespace legacy { class Text; class Arg { public: typedef Text T; }; class Text { friend int '+fr+'; int s; public: Text() : s(7) {} }; }\n')
   (w/'s/m.cpp').write_text('#include "op.h"\n'+('namespace legacy { int h(Arg) { return Arg::T().s; } }\n' if plain else '')+'int main() { return legacy::h(legacy::Arg()); }\n')
   (w/'c.json').write_text(json.dumps([{'directory':str(w/'s'),'file':'m.cpp','arguments':['g++-13','--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13','-std='+std,'-I'+str(w/'dep'),'-c','m.cpp']}]))
   sh([S,'migrate','run','--closed-world','--db','c.json','--from','legacy','--to','acme','--owned','s','--readonly','dep','--store','st','-j','1','--patch','p','--summary','q','--relative-to','s',*fl],w)
   try: stop=json.loads((w/'q').read_text())['stop_reason']
   except Exception as e: stop='ERR'
   v={}; fl_=''
   if (w/'p').exists() and (w/'p').stat().st_size:
    shutil.copytree(w/'s',w/'post'); sh(['patch','-p0','-s','-d','post','-i',str(w/'p')],w); fl_=[l.strip()[:150] for l in (w/'post/op.h').read_text().splitlines() if 'friend' in l]
    for cc in('g++-13','g++-14','clang++-19'):
     r=[]
     for d in('s','post'):
      b=sh([cc,'-std='+std,'-Idep',d+'/m.cpp','-o','x'],w); r.append(sh(['./x'],w).returncode if b.returncode==0 else ([l for l in b.stderr.splitlines() if 'error' in l] or ['?'])[0][-70:])
     v[cc]=r
   print(tag,fr,std,m,stop,v,fl_ if m=='eng' and std=='c++17' else '',flush=True)
