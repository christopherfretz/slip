import json,os,pathlib,shutil,subprocess,sys
B1='#define B(N) namespace N { } int N::f() { return 3; }\n'
B2='#define B(N) namespace legacy { } int N::f() { return 3; }\n'
USE='namespace legacy { int f(); }\nB(legacy)\n'
K='#pragma once\nnamespace legacy { inline int k() { return 4; } struct S { int v = 0; }; }\n'
P={
 'same-named':{'m.cpp':B1+USE+'\n//\n\nnamespace legacy { int g() { return 4; } }\nint main() { return legacy::f() + legacy::g(); }\n'},
 'same-wide':{'m.cpp':B2+USE+'\n//\n\nnamespace legacy { int g() { return 4; } }\nint main() { return legacy::f() + legacy::g(); }\n'},
 'header-wide':{'k.h':K,'m.cpp':'#include "k.h"\n'+B2+USE+'int main() { return legacy::f() + legacy::k(); }\n'},
 'two-units':{'k.h':K,'a.cpp':B2+USE,'m.cpp':'#include "k.h"\nnamespace legacy { int f(); int z() { return 0; } }\nint main() { return legacy::f() + legacy::k() + legacy::z(); }\n'},
 'other-unit-apart':{'k.h':K,'a.cpp':B2+USE,'m.cpp':'#include "k.h"\nnamespace legacy { int z() { return 0; } }\nint main() { return 3 + legacy::k() + legacy::z(); }\n'},
}
std='23'
for n,F in P.items():
 for tag,slip in (('before','$BUILD/594-scratch/slip-merge'),('after','$BUILD/594-scratch/slip-fix')):
  for mode in ([],['--site-ladders']):
    d=pathlib.Path(f'w/{n}-{tag}-{len(mode)}').resolve(); shutil.rmtree(d,ignore_errors=True); s=d/'src'; s.mkdir(parents=True)
    for f,t in F.items(): (s/f).write_text(t)
    cpp=[f for f in F if f.endswith('.cpp')]
    cdb=s/'compile_commands.json'; cdb.write_text(json.dumps([{"directory":str(s),"file":str(s/f),"arguments":["/usr/bin/clang++-19",f"-std=c++{std}",f"-I{s}","-c",str(s/f)]} for f in cpp]))
    def run(x):
      o=[]
      for cc in('clang++-19','g++-14'):
        c=subprocess.run([cc,f'-std=c++{std}',*[str(x/f) for f in cpp],'-o',str(d/'x')],capture_output=True,text=True); o.append('REJ' if c.returncode else subprocess.run([str(d/'x')]).returncode)
      return o
    b=run(s); p=subprocess.run([slip,'migrate','run','--from','legacy','--to','acme','-j','1','--db',cdb,'--owned',s,'--store',d/'st','--patch',d/'p','--summary',d/'s.json','--relative-to',s,*mode],capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'),timeout=900)
    S=json.loads((d/'s.json').read_text()) if (d/'s.json').exists() else {}; pt=(d/'p').read_text() if (d/'p').exists() else ''; a='-'
    if pt:
      im=d/'im'; shutil.copytree(s,im); subprocess.run(['patch','-p0','-s','-d',str(im)],input=pt,text=True); a=run(im)
    mv={k:v for k,v in S.items() if 'mover' in k or 'stay' in k or k in('stop_reason','pins_added')}
    print(n,tag,'lad' if mode else 'ord',p.returncode,'before',b,'after',a,json.dumps(mv)[:330],flush=True)
