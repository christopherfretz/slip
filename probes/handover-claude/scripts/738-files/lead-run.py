import subprocess,os,json,shutil
B={'main':'$BUILD/753-scratch/slip-main','pr453':'$BUILD/target/622/release/slip'}
R='extern "C" int cf(int);\n'
DEP='#pragma once\nnamespace legacy { extern "C" inline int cf(int x) { return x; } }\n'
P={'dep-redecl':(DEP,{'a.cpp':'#include "dep/d.h"\n'+R+'int main() { return legacy::cf(7); }\n','b.cpp':'namespace legacy { int o() { return 1; } }\n'}),
 'dep-control':(DEP,{'a.cpp':'#include "dep/d.h"\nint main() { return legacy::cf(7); }\n','b.cpp':'namespace legacy { int o() { return 1; } }\n'}),
 'own-redecl-after':('#pragma once\n',{'a.cpp':'#include "dep/d.h"\nnamespace legacy { extern "C" int cf(int x) { return x; } }\n'+R+'int main() { return legacy::cf(7); }\n','b.cpp':'namespace legacy { int o() { return 1; } }\n'})}
M={'ordinary':[], 'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d):
    o=[]
    for c in('clang++-19','g++-13'):
        r=subprocess.run([c,'-std=c++20','-I'+d,d+'/own/a.cpp',d+'/own/b.cpp','-o',d+'/x'],capture_output=True)
        o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
for b,S in B.items():
  for n,(dep,fs) in P.items():
    for m,a in M.items():
      d=f'$BUILD/scratch/w738/w/{b}-{n}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
      open(d+'/dep/d.h','w').write(dep)
      for f,t in fs.items(): open(d+'/own/'+f,'w').write(t)
      json.dump([{'directory':d,'file':d+'/own/'+f,'arguments':['clang++-19','-std=c++20','-I'+d,'-c',d+'/own/'+f]} for f in fs],open(d+'/cdb.json','w'))
      v=val(d)
      cw=['--closed-world']
      r=subprocess.run([S,'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep',*cw,'--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=env,capture_output=True,text=True)
      p=open(d+'/p').read() if os.path.exists(d+'/p') else ''
      q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
      af=None
      if p: 
        t=subprocess.run(['patch','-s','-p0','-i','p'],cwd=d,capture_output=True,text=True); af=val(d) if t.returncode==0 else 'patch?'
      files=[l.split()[1] for l in p.splitlines() if l.startswith('+++ ')]
      print(b,n,m,'rc',r.returncode,q.get('stop_reason'),'files',files,'before',v,'after',af,(r.stderr[-120:] if r.returncode else ''),flush=True)
