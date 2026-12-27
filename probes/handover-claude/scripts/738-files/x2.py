import subprocess,os,json,shutil,sys
S=sys.argv[1]; tag=sys.argv[2]
D='#pragma once\nnamespace legacy { extern "C" inline int cf(int x) { return x; } }\n'
O='namespace legacy { int o() { return 1; } }\n'
T='#include "dep/d.h"\nextern "C" int cf(int);\nint main() { return %s(7); }\n'
F={
'nomover_qual':{'dep/d.h':D,'a.cpp':T%'legacy::cf','b.cpp':O},
'nomover_bare':{'dep/d.h':D,'a.cpp':T%'cf','b.cpp':O},
'nomover_unused':{'dep/d.h':D,'a.cpp':(T%'cf').replace('cf(7)','7'),'b.cpp':O},
'dep_declares_only':{'dep/d.h':'#pragma once\nnamespace legacy { extern "C" int cf(int x); }\n','a.cpp':(T%'legacy::cf'),'c.cpp':'extern "C" int cf(int x) { return x; }\n','b.cpp':O},
}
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
    ch=''.join(l for l in open(w+'/p').read().splitlines(1) if l[:1] in '+-' and 'cf' in l) if pub else ''
    print(tag,n,mode,'exit',r.returncode,s,'pub' if pub else 'none','|',' | '.join(c+' '+val(c,std,w+'/src',w+'/x')+'->'+(val(c,std,img,w+'/z') if pub else '-') for c in ('clang++-19','g++-13','g++-14')),ch.strip().replace('\n',' / '),flush=True)
