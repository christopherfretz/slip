import json,os,pathlib,shutil,subprocess,sys
slip,tag=sys.argv[1:3]
D='''#pragma once
struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
namespace legacy { }
namespace acme { inline int hit(const Inj<int>&) { return 1; } }
struct A { template <class T> A(T) { } };
inline int hit(A) { return 0; }
'''
M='''#include "dep/d.h"
namespace legacy { struct E { int v; }; }
int x = hit(legacy::E{});
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
'''
for std in sys.argv[3:]:
  for mode in ([],['--site-ladders']):
    d=pathlib.Path(f'w/{tag}{std}{len(mode)}').resolve(); shutil.rmtree(d,ignore_errors=True); s=d/'src'; (s/'dep').mkdir(parents=True)
    (s/'dep/d.h').write_text(D); (s/'m.cpp').write_text(M); cdb=s/'compile_commands.json'
    cdb.write_text(json.dumps([{"directory":str(s),"file":str(s/'m.cpp'),"arguments":["/usr/bin/clang++-19",f"-std=c++{std}",f"-I{s}","-c",str(s/'m.cpp')]}]))
    def run(x):
      o=[]
      for cc in('clang++-19','g++-14'):
       for O in('-O0','-O2'):
        c=subprocess.run([cc,O,f'-std=c++{std}',str(x/'m.cpp'),'-o',str(d/'x')],capture_output=True,text=True); o.append('REJ' if c.returncode else subprocess.run([str(d/'x')]).returncode)
      return o
    b=run(s); p=subprocess.run([slip,'migrate','run','--from','legacy','--to','acme','-j','1','--db',cdb,'--owned',s,'--readonly',s/'dep','--store',d/'st','--patch',d/'p','--summary',d/'s.json','--declared',d/'d.decl','--relative-to',s,*mode],capture_output=True,text=True,env=dict(os.environ,SLIP_HARNESS='1'))
    S=json.loads((d/'s.json').read_text()); pt=(d/'p').read_text() if (d/'p').exists() else ''; a=v='-'
    if pt:
      im=d/'im'; shutil.copytree(s,im); subprocess.run(['patch','-p0','-s','-d',str(im)],input=pt,text=True); a=run(im)
      o=subprocess.run([slip,'parse','-j','1','--db',cdb,'--store',d/'vs','--owned',s,'--readonly',s/'dep'],capture_output=True,text=True).stdout
      plan=next(l[5:].strip() for l in o.splitlines() if l.startswith('plan '))
      q=subprocess.run([slip,'verify','-j','1','--plan',plan,'--store',d/'vs','--root',s,'--post',im,'--declared',d/'d.decl','--findings','50'],capture_output=True,text=True).stdout
      v=[l for l in q.splitlines() if l.startswith(('verdict','finding'))]
    print(tag,std,'lad' if mode else 'ord',p.returncode,S.get('stop_reason'),'clang O0,O2,gcc O0,O2 before',b,'after',a,v,flush=True)
print('\n'.join(l for l in pt.splitlines() if l[:1] in '+-'))
