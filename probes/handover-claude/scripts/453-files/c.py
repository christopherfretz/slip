# WP-453 (c): two units that never see each other. usage: c.py [names]
import os,sys,json,subprocess as sp,shutil
from concurrent.futures import ThreadPoolExecutor
SLIP=os.environ.get('SLIP','$BUILD/776/slip-main-fa20'); R=os.environ.get('R','$BUILD/453'); STD='c++23'
env={k:v for k,v in os.environ.items() if 'MAKEFLAGS' not in k and 'JOBSERVER' not in k}; env['SLIP_HARNESS']='1'
MODE={'eng':['--judged-control','--judge-rounds','40'],'lad':['--site-ladders','--judge-rounds','40'],'ord':[]}
OWN='#pragma once\nnamespace legacy { %s }\n'; DEP='#pragma once\nnamespace acme { %s }\n'
def cls(n,v): return f'struct {n} {{ int v() const {{ return {v}; }} }};'
def prog(own,dep,a='legacy::Module{}.v()',b='acme::Module{}.v()',**k):
  return dict({'m.cpp':'#include "own.h"\nint b();\nint main() { return %s * 10 + b(); }\n'%a,'b.cpp':'#include "dep/dep.h"\nint b() { return %s; }\n'%b,'own.h':OWN%own,'dep/dep.h':DEP%dep},**k)
f=lambda v:f'inline int v() {{ return {v}; }}'
t=lambda v:f'template <class T> struct Module {{ int v() const {{ return {v}; }} }};'
vt=lambda v:f'struct Module {{ virtual int v() const {{ return {v}; }} }}; inline int call(const Module &m) {{ return m.v(); }}'
P={ # name: (value before, files, commands left out of the database)
 'class':(12,prog(cls('Module',1),cls('Module',2)),[]),
 'class-cut':(12,prog(cls('Module',1),cls('Module',2)),['b.cpp']),
 'twin-other-name':(12,prog(cls('Module',1),cls('Other',2),b='acme::Other{}.v()'),[]),
 'twin-same-entity':(11,{'m.cpp':'#include "own.h"\nint b();\nint main() { return legacy::Module{}.v() * 10 + b(); }\n','b.cpp':'#include "own.h"\nint b() { return legacy::Module{}.v(); }\n','own.h':OWN%cls('Module',1)},[]),
 'twin-equal-text':(11,prog(cls('Module',1),cls('Module',1)),[]),
 'function':(12,prog(f(1),f(2),'legacy::v()','acme::v()'),[]),
 'function-cut':(12,prog(f(1),f(2),'legacy::v()','acme::v()'),['b.cpp']),
 'function-return-type':(12,prog(f(1),'inline long v() { return 2; }','legacy::v()','(int)acme::v()'),[]),
 'template':(12,prog(t(1),t(2),'legacy::Module<int>{}.v()','acme::Module<int>{}.v()'),[]),
 'vtable':(12,prog(vt(1),vt(2).replace('call','other'),'legacy::call(legacy::Module{})','acme::other(acme::Module{})'),[]),
 'inline-variable':(12,prog('inline int x = 1;','inline int x = 2;','legacy::x','acme::x'),[]),
 'argument':(12,prog('struct Module {}; } inline int v(legacy::Module) { return 1; } namespace legacy {','struct Module {}; } inline int v(acme::Module) { return 2; } namespace acme {','v(legacy::Module{})','v(acme::Module{})'),[]),
 'argument-dep-declared-only':(12,prog('struct Module {}; } inline int v(legacy::Module *) { return 1; } namespace legacy {','struct Module; } inline int v(acme::Module *) { return 2; } namespace acme {','v((legacy::Module *)nullptr)','v((acme::Module *)nullptr)'),[]),
 'private':(12,{'m.cpp':'namespace legacy { static int v() { return 1; } }\nint b();\nint main() { return legacy::v() * 10 + b(); }\n','b.cpp':'#include "dep/dep.h"\nint b() { return acme::v(); }\n','dep/dep.h':DEP%f(2)},[]),
 'owned-resident':(12,{'m.cpp':'namespace legacy { '+cls('Module',1)+' }\nint b();\nint main() { return legacy::Module{}.v() * 10 + b(); }\n','b.cpp':'namespace acme { '+cls('Module',2)+' }\nint b() { return acme::Module{}.v(); }\n'},[]),
}
def val(d,cc):
  c=[f'{d}/{x}' for x in ('m.cpp','b.cpp')]; x=f'{d}-{cc}'
  r=sp.run([cc,'-std='+STD,'-I'+d,*c,'-o',x],capture_output=True,text=True); return sp.run([x]).returncode if not r.returncode else 'ERR '+[l for l in r.stderr.split('\n') if 'error' in l or 'multiple' in l][0][-90:]
def go(j):
  n,m=j; w,F,out=P[n]; d=f'{R}/{n}-{m}'; shutil.rmtree(d,ignore_errors=True); s=d+'/s'; os.makedirs(s+'/dep')
  for p,x in F.items(): open(f'{s}/{p}','w').write(x)
  json.dump([dict(directory=s,file=f'{s}/{f}',arguments=['g++-13','-std='+STD,'-I'+s,'-c',f'{s}/{f}']) for f in ('m.cpp','b.cpp') if f not in out],open(d+'/cdb.json','w'))
  r=sp.run(['nice',SLIP,'migrate','run','--closed-world','--from','legacy','--to','acme','-j','2','--db',d+'/cdb.json','--owned',s,'--readonly',s+'/dep','--store',d+'/st','--summary',d+'/q','--relative-to',s,'--patch',d+'/p',*MODE[m]],cwd=d,env=env,capture_output=True,text=True); open(d+'/out','w').write(r.stdout+r.stderr)
  try:q=json.load(open(d+'/q'))
  except Exception: return n+' '+m+' NO SUMMARY '+r.stderr[-300:]
  p=open(d+'/p').read() if os.path.exists(d+'/p') else ''; shutil.copytree(s,d+'/i')
  if p: sp.run(['patch','-p0','-s','-i',d+'/p'],cwd=d+'/i')
  # what a full move by hand gives
  h=d+'/h'; shutil.copytree(s,h)
  for x in F:
    if not x.startswith('dep/'): u=open(f'{h}/{x}').read().replace('legacy','acme'); open(f'{h}/{x}','w').write(u)
  k=q['stayer_census']; v=[(val(s,c),val(d+'/i',c),val(h,c)) for c in('g++-13','clang++-19')]
  return f"{n:27} {m} moved {k['movers']}/{k['movers']+k['stayers']} {q['stop_reason']:13} g++13 {v[0]} clang19 {v[1]} {'WRONG' if any(a!=b for a,b,_ in v) else ''} {'(before != expected)' if v[0][0]!=w else ''} {[(y.get('reason') or y) for y in (k.get('groups') or [])][:3]}"
J=[(n,m) for n in P if len(sys.argv)<2 or n in sys.argv[1:] for m in MODE]
print('binary',SLIP,'-std='+STD,'values: (before, after the published patch, all legacy -> acme by hand)')
with ThreadPoolExecutor(8) as ex:
  for o in ex.map(go,J): print(o,flush=True)
