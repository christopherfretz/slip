# the proposed rule, tried on objects: a name that a unit gets by the move and that ANOTHER unit had before the move
import sys,os,runpy
sys.argv=['more.py','none']; src=open(os.path.dirname(os.path.abspath(__file__))+'/more.py').read().replace("open(os.path.dirname(os.path.abspath(__file__))+'/c.py')","open('%s/c.py')"%os.path.dirname(os.path.abspath(__file__))); exec(src[:src.index("if __name__=='__main__':")]); P.update(P0)
two='#pragma once\nnamespace acme { %s }\n'
P['two-kinds']=(12,{'m.cpp':'namespace legacy { namespace S { inline int one() { return 1; } } }\nint b();\nint main() { return legacy::S::one() * 10 + b(); }\n','b.cpp':'#include "dep/dep.h"\nint b() { return acme::S::one(); }\n','dep/dep.h':two%'struct S { static int one() { return 2; } };'},[])
def names(cc,f,inc,o):
  r=sp.run([cc,'-std='+STD,'-I'+inc,'-c',f,'-o',o],capture_output=True,text=True); assert not r.returncode,r.stderr[:300]
  return {l.split()[-1] for l in sp.run(['nm',o],capture_output=True,text=True).stdout.split('\n') if l and l.split()[-2] not in 'tbdr'}
def rule(n):
  w,F,_=P[n]; hand(n); d=f'{R}/{n}-hand'; out=[]
  for cc in ('g++-13','clang++-19'):
    a={u:names(cc,f'{d}/s/{u}',d+'/s',d+'/o') for u in ('m.cpp','b.cpp')}; b={u:names(cc,f'{d}/post/{u}',d+'/post',d+'/o') for u in a}
    hit=sorted({x for u in a for x in b[u]-a[u] for v in a if v!=u and x in a[v]}); v=(val(d+'/s',cc),val(d+'/post',cc)); out.append(f"{cc} {v} {'REFUSED '+hit[0] if hit else 'accepted'}{'' if (v[0]!=v[1])==bool(hit) else '  <- differs from the value'}")
  return f'{n:27} '+' | '.join(out)
with ThreadPoolExecutor(8) as ex:
  for o in ex.map(rule,[n for n in P if n!='cut-ext']): print(o,flush=True)
for m in MODE: print(go(('two-kinds',m)))
