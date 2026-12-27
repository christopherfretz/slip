import subprocess,os,json,shutil,sys
SLIP='$BUILD/764-scratch/slip-main-daaebf90b6'
M={'ordinary':[],'ladders':['--site-ladders','--judge-rounds','20'],'engine':['--judged-control','--judge-rounds','40']}
env={k:v for k,v in os.environ.items() if k not in('MAKEFLAGS','CARGO_MAKEFLAGS','JOBSERVER_FIFO')}; env['SLIP_HARNESS']='1'
T='std::enable_if_t<detail::Info<X>::value == 4, int>'
LIB='''#pragma once
#include <type_traits>
namespace legacy { namespace md {
namespace detail { template <class V> struct Info { static const int value = 4; }; }
} }
'''
CNT='''#pragma once
#include "dep/lib.h"
namespace legacy { namespace md {
template <class X> inline %s count() { static int n = 0; return ++n; }
} }
'''%T
OWN={'signature':'template <class X> inline %s mine() { return 1; }'%T,
 'body':'template <class X> inline int mine() { %s v = 1; return v; }'%T,
 'member':'template <class X> struct S { %s v = 1; }; template <class X> inline int mine() { return S<X>().v; }'%T,
 'alias':'template <class X> using Al = %s; template <class X> inline int mine() { return Al<X>(1); }'%T,
 'control: no type':'template <class X> inline int mine() { return detail::Info<X>::value - 3; }'}
def vals(d,s):
    o=[]
    for c in('clang++-19','clang++-22','g++-13','g++-14'):
        r=subprocess.run([c,'-std='+s,'-I'+d,d+'/own/a.cpp',d+'/own/m.cpp','-o',d+'/x'],capture_output=True)
        o.append(subprocess.run([d+'/x']).returncode if r.returncode==0 else 'noc')
    return o
for s in sys.argv[1].split(','):
  for n,own in OWN.items():
    for m in M:
      d=f"$BUILD/scratch/f764b/w2/{s}-{n.replace(' ','').replace(':','')}-{m}"; shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/own'); os.makedirs(d+'/dep')
      open(d+'/dep/lib.h','w').write(LIB); open(d+'/dep/count.h','w').write(CNT)
      open(d+'/own/mine.h','w').write('#pragma once\n#include "dep/lib.h"\nnamespace legacy { namespace md {\n%s\n} }\n'%own)
      open(d+'/own/a.cpp','w').write('#include "own/mine.h"\n#include "dep/count.h"\nint first() { return 10 * legacy::md::count<int>() + legacy::md::mine<int>(); }\n')
      open(d+'/own/m.cpp','w').write('#include "dep/count.h"\nint first();\nint main() { int a = first(); return a + legacy::md::count<int>(); }\n')
      json.dump([{'directory':d,'file':f'{d}/own/{u}.cpp','arguments':['clang++-19','-std='+s,'-I'+d,'-c',f'{d}/own/{u}.cpp']} for u in 'am'],open(d+'/db.json','w'))
      b=vals(d,s)
      subprocess.run([SLIP,'migrate','run','--db',d+'/db.json','--from','legacy','--to','acme','--owned',d+'/own','--readonly',d+'/dep','--closed-world','--store',d+'/st','-j','2','--patch',d+'/p','--summary',d+'/q','--relative-to',d,*M[m]],env=env,capture_output=True)
      st=json.load(open(d+'/q')).get('stop_reason') if os.path.exists(d+'/q') else 'none'
      if os.path.exists(d+'/p') and os.path.getsize(d+'/p'):
        subprocess.run(['patch','-s','-p0','-i',d+'/p'],cwd=d,check=True); a=vals(d,s)
      else: a=None
      print(s,n,m,st,b,'->',a,'' if a is None else 'WRONG' if a!=b else 'same',flush=True)
