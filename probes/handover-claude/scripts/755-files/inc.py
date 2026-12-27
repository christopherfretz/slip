import subprocess,os,json,shutil,sys,glob
exec(open('$BUILD/755-scratch/acc.py').read().split("def val(")[0].replace("sys.argv[1].split(',')","['s3e']") if 0 else '')
S={'s3e':'$BUILD/755-scratch/slip-s3e','main':'$BUILD/755-scratch/slip-rel-main','k':sorted(glob.glob('$BUILD/755-scratch/slip-k-fae*'))[-1]}
C='#pragma once\n#define NS_OPEN namespace legacy {\n#define NS_CLOSE }\n'
KEEP='#pragma once\n#include "dep/cfg.h"\nNS_OPEN struct Kept { int k = 2; }; NS_CLOSE\n'
B='#pragma once\nnamespace legacy { namespace sys { struct P { static int id(); static int two(); }; } struct B { int v = 1; }; }\n'
U='#pragma once\n#include "own/b.h"\nnamespace legacy { namespace sys { inline int u() { return 3; } } }\n'
def cpp(keep,mid): return '#include "dep/d.h"\n#include "own/b.h"\n'+('#include "own/keep.h"\n' if keep else '')+'using namespace legacy;\nusing namespace sys;\nint P::id() { return 7; }\n'+mid+'int main() { B b; '+('Kept k; ' if keep else '')+'return b.v + P::id() + P::two(); }\n'
X='using namespace legacy;\nusing namespace sys;\nint P::two() { return 5; }\n'
XU='#include "own/unix.h"\n'+X
P={}
for keep in (0,1):
  P[f'inc-{keep}']={'own/a.cpp':cpp(keep,'#include "own/x.inc"\n'),'own/x.inc':X}
  P[f'incunix-{keep}']={'own/a.cpp':cpp(keep,'#include "own/x.inc"\n'),'own/x.inc':XU}
  P[f'same-{keep}']={'own/a.cpp':cpp(keep,X)}
  P[f'sameopen-{keep}']={'own/a.cpp':cpp(keep,'namespace legacy { namespace sys { inline int u() { return 3; } } }\n'+X)}
D={'none':'#pragma once\n','empty':'#pragma once\nnamespace acme { }\n'}
M={'engine':['--judged-control','--judge-rounds','40'],'ordinary':[]}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
def val(d,s):
    o=[]
    for c in('clang++-19','g++-13'):
        r=subprocess.run([c,'-std='+s,'-I'+d,d+'/own/a.cpp','-o',d+'/x'],capture_output=True,text=True); o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
std=sys.argv[2] if len(sys.argv)>2 else 'c++17'
for n,fs in P.items():
 for dn,dt in D.items():
  for b in sys.argv[1].split(','):
   for m,a in M.items():
    d=f'$BUILD/755-scratch/w/inc/{std}-{n}-{dn}-{b}-{m}'; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
    for f,t in {**fs,'own/b.h':B,'own/unix.h':U,'own/keep.h':KEEP,'dep/d.h':dt,'dep/cfg.h':C}.items(): open(d+'/'+f,'w').write(t)
    json.dump([{'directory':d,'file':d+'/own/a.cpp','arguments':['clang++-19','-std='+std,'-I'+d,'-c',d+'/own/a.cpp']}],open(d+'/cdb.json','w'))
    v=val(d,std); r=subprocess.run([S[b],'migrate','run','--db','cdb.json','--from','legacy','--to','acme','--owned','own','--readonly','dep','--closed-world','--store','st','-j','2','--patch','p','--summary','q','--relative-to',d,*a],cwd=d,env=env,capture_output=True,text=True)
    p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; q=json.load(open(d+'/q')) if os.path.exists(d+'/q') else {}
    af=None
    if p: subprocess.run(['patch','-s','-p0','-i','p'],cwd=d); af=val(d,std)
    js=json.dumps(q); arms={k:js.count(k) for k in('directive_visibility_unknown','old_leg_unproved','old_leg_unrenamed','old_leg_absent','u1_basis','moved_target') if k in js}
    print(std,n,dn,b,m,q.get('stop_reason') or r.stderr[-160:],v,'->',af,'lines',p.count('\n'),arms,'WRONG' if af and af!=v else '',flush=True)
