import subprocess,os,shutil,json
S='$BUILD/scratch/vla3'; HAND='$BUILD/777-scratch/x/hand/bound'
X='$BUILD/777-scratch/'
B={'463m':X+'slip-463m','accept-no777':X+'slip-t28base','accept':X+'slip-t28','either':X+'slip-t29'}
MO={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','20'],'ordinary':[]}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d):
    r=[]
    for cc in('g++-13','clang++-19'):
        p=subprocess.run([cc,'-std=c++23','-w','-I.','m.cpp','r.cpp','-o','../x'],cwd=d,capture_output=True)
        r.append(subprocess.run([d+'/../x']).returncode if p.returncode==0 else 'no-build')
    return r
SRC0='$BUILD/777-scratch/x/fz-bound/src'
os.makedirs(S,exist_ok=True)
def mk(n,dep=None,r=None):
    d=S+'/src-'+n; shutil.rmtree(d,ignore_errors=True); shutil.copytree(SRC0,d)
    if dep: f=d+'/dep/d.h'; s=open(f).read(); assert dep[0] in s; open(f,'w').write(s.replace(*dep))
    if r: f=d+'/r.cpp'; s=open(f).read(); assert r[0] in s; open(f,'w').write(s.replace(*r))
    return d
def both(n,dep,own=None,rr=None):
    d=mk(n,dep,rr)
    if own: f=d+'/own.h'; s=open(f).read(); assert own[0] in s; open(f,'w').write(s.replace(*own))
    return d
T='template<class T> inline int operator+(T, long) { return 50; }'
P={'nontemplate':both('nontemplate',(T,'inline int operator+(Unit, long) { return 50; }'),('struct L { L(E) {} };','struct L { L(Unit) {} };'),('E{} + 1L','Unit{} + 1L')),
 'nontemplate-right':both('nontemplate-right',(T,'inline int operator+(Unit, char*) { return 50; }'),('struct L { L(E) {} };','struct L { L(Unit) {} };'),('E{} + 1L','Unit{} + 1L')),
 'call':both('call',(T,'inline int len(Unit, long) { return 50; }'),('struct L { L(E) {} }; inline int operator+(L, long)','struct L { L(Unit) {} }; inline int len(L, long)'),('E{} + 1L','len(Unit{}, 1L)'))}
B={k:B[k] for k in('accept',)}
for pn,SRC in P.items():
  print('==',pn)
  for b,exe in B.items():
      for m,o in MO.items():
          d=f'{S}/{pn}-{b}-{m}'; shutil.rmtree(d,ignore_errors=True); shutil.copytree(SRC,d+'/src'); os.remove(d+'/src/compile_commands.json')
          json.dump([{"directory":d+'/src',"file":f,"arguments":["clang++","-std=c++23","-I.","-c",f]} for f in('r.cpp','m.cpp')],open(d+'/cdb.json','w'))
          p=subprocess.run([exe,'migrate','run','--db',d+'/cdb.json','--from','legacy','--to','acme','--owned',d+'/src','--readonly',d+'/src/dep','--closed-world','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',d+'/src']+o,capture_output=True,text=True,env=env); open(d+'/out','w').write(p.stdout+p.stderr)
          q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
          old=val(d+'/src'); t=open(d+'/p').read() if os.path.exists(d+'/p') else ''; new='-'
          if t: subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d+'/src'); new=val(d+'/src')
          print(b,m,p.returncode,q.get('stop_reason'),len(t),old,'->',new,flush=True)
          for l in (p.stdout+p.stderr).splitlines():
              if 'rejected' in l or 'refus' in l or 'stays' in l: print('    ',l.replace(d,'')[:260])
