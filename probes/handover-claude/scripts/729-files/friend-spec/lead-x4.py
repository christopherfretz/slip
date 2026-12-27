import subprocess,os,json,shutil,sys
S=sys.argv[1]; tag=sys.argv[2]
D='#pragma once\nnamespace legacy { extern "C" inline int cf(int x) { return x; } }\n'
O='namespace legacy { int o() { return 1; } }\n'
T='#include "dep/d.h"\nextern "C" int cf(int);\nint main() { return %s(7); }\n'
D='#pragma once\nnamespace legacy {\ntemplate <class V> class Storage { public: static int get() { return V().s; } };\n}\n'
Hh='#pragma once\nnamespace legacy {\ntemplate <class V> class Storage;\nclass Text { friend class Storage<Text>; int s = 14; public: Text() {} };\n}\n'
Hn=Hh.replace('template <class V> class Storage;\n','')
a_='#include "op.h"\n#include "dep/d.h"\n'; b_='#include "dep/d.h"\n#include "op.h"\n'
use='int main() { return legacy::Storage<legacy::Text>::get(); }\n'; no='int main() { legacy::Text t; (void)t; return 14; }\n'
F={'after_used':{'dep/d.h':D,'op.h':Hh,'a.cpp':a_+use},
'after_unused':{'dep/d.h':D,'op.h':Hh,'a.cpp':a_+no},
'before_unused':{'dep/d.h':D,'op.h':Hh,'a.cpp':b_+no},
'no_ahead_unused':{'dep/d.h':D,'op.h':Hn,'a.cpp':b_+no},
'two_readers':{'dep/d.h':D,'op.h':Hh,'a.cpp':b_+use,'b.cpp':'#include "op.h"\nint other() { legacy::Text t; (void)t; return 0; }\n'}}
env=dict(os.environ,SLIP_HARNESS='1'); env.pop('MAKEFLAGS',None); env.pop('JOBSERVER_FIFO',None)
def val(c,std,src,exe):
    fs=[src+'/'+f for f in sorted(os.listdir(src)) if f.endswith('.cpp')]
    r=subprocess.run([c,'-w','-std='+std,'-I',src,*fs,'-o',exe],capture_output=True,text=True)
    return str(subprocess.run([exe]).returncode) if r.returncode==0 else 'FAIL'
std='c++20'
for n,fs in F.items():
  for mode,fl in (('eng',['--judged-control','--judge-rounds','40']),('lad',['--site-ladders','--judge-rounds','20']),('ord',[])):
    w=f'$BUILD/lead718/x/{tag}-{n}-{mode}'; shutil.rmtree(w,ignore_errors=True); os.makedirs(w+'/src/dep')
    for f,t in fs.items(): open(w+'/src/'+f,'w').write(t)
    json.dump([{'directory':w+'/src','file':w+'/src/'+f,'arguments':['clang++-19','-std='+std,'-I',w+'/src','-c',w+'/src/'+f]} for f in fs if f.endswith('.cpp')],open(w+'/cdb.json','w'))
    r=subprocess.run([S,'migrate','run','--closed-world','--db',w+'/cdb.json','--from','legacy','--to','acme','--owned',w+'/src','--readonly',w+'/src/dep','--store',w+'/st','-j','2','--patch',w+'/p','--summary',w+'/q','--relative-to',w+'/src']+fl,capture_output=True,text=True,env=env,cwd=w)
    s=json.load(open(w+'/q')).get('stop_reason') if os.path.exists(w+'/q') else r.stderr[-150:]
    pub=os.path.exists(w+'/p') and os.path.getsize(w+'/p')>0; img=w+'/img'
    if pub:
      shutil.copytree(w+'/src',img)
      for l in ('1','0'):
        if subprocess.run(['patch','-p'+l,'-s','-f','--dry-run','-d',img,'-i',w+'/p'],capture_output=True).returncode==0:
          subprocess.run(['patch','-p'+l,'-s','-f','-d',img,'-i',w+'/p']); break
    ch=''.join(l for l in open(w+'/p').read().splitlines(1) if l[:1] in '+-' and 'Text' in l) if pub else ''
    print(tag,n,mode,'exit',r.returncode,s,'pub' if pub else 'none','|',' | '.join(c+' '+val(c,std,w+'/src',w+'/x')+'->'+(val(c,std,img,w+'/z') if pub else '-') for c in ('clang++-19','g++-13','g++-14')),ch.strip().replace('\n',' / '),flush=True)
