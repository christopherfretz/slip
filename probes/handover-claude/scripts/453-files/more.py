P0=None
import re,sys,runpy,os,json,shutil,subprocess as sp
src=open(os.path.dirname(os.path.abspath(__file__))+'/c.py').read(); exec(src[:src.index("J=[(n,m)")])
Cz='template <class T> concept Big = sizeof(T) > 1; template <class T> concept Num = __is_arithmetic(T) || sizeof(T) > 2; '
P0=dict(P); P.clear(); P.update({
 'cut-ext':(12,{'m.cpp':P0['class'][1]['m.cpp'],'own.h':P0['class'][1]['own.h'],'dep/b.cpp':P0['class'][1]['b.cpp'].replace('dep/dep.h','dep.h'),'dep/dep.h':P0['class'][1]['dep/dep.h'],'b.cpp':'#include "dep/b.cpp"\n'},['b.cpp']),
 'nested-ns':(12,prog('namespace in { '+cls('Module',1)+' }','namespace in { '+cls('Module',2)+' }','legacy::in::Module{}.v()','acme::in::Module{}.v()'),[]),
 'inline-ns':(12,prog('inline namespace v1 { '+cls('Module',1)+' }','namespace v1 { '+cls('Module',2)+' }','legacy::Module{}.v()','acme::v1::Module{}.v()'),[]),
 'constraint':(12,prog('template <class T> concept Big = sizeof(T) > 1; template <class T> requires Big<T> int v(T) { return 1; }','template <class T> concept Num = sizeof(T) > 2; template <class T> requires Num<T> int v(T) { return 2; }','legacy::v(1)','acme::v(1)'),[]),
 'constraint-same-concept':(12,prog('template <class T> requires (sizeof(T) > 1) int v(T) { return 1; }','template <class T> requires (sizeof(T) > 2) int v(T) { return 2; }','legacy::v(1)','acme::v(1)'),[]),
 'constrained-placeholder':(12,prog('inline int v(auto x) requires (sizeof(x) > 1) { return 1; }','inline int v(auto x) requires (sizeof(x) > 2) { return 2; }','legacy::v(1)','acme::v(1)'),[]),
 'friend':(12,prog('struct A { friend int v(int) { return 1; } }; int v(int);','struct B { friend int v(int) { return 2; } }; int v(int);','legacy::v(1)','acme::v(1)'),[]),
 'overload-twin':(12,prog('inline int v(int) { return 1; }','inline int v(long) { return 2; }','legacy::v(1)','acme::v(1l)'),[]),
 'unnamed-typedef':(12,prog('typedef struct { int v() const { return 1; } } Module;','typedef struct { int v() const { return 2; } } Module;'),[]),
 'c-linkage-twin':(11,prog('extern "C" inline int cv() { return 1; }','extern "C" inline int cv() { return 1; }','legacy::cv()','acme::cv()'),[]),
 'abi-tag':(12,prog('inline int __attribute__((abi_tag("t"))) v() { return 1; }','inline int v() { return 2; }','legacy::v()','acme::v()'),[]),
 'local-class':(12,prog('inline auto mk() { struct L { int v() const { return 1; } }; return L{}; }','inline auto mk() { struct L { int v() const { return 2; } }; return L{}; }','legacy::mk().v()','acme::mk().v()'),[]),
})
def hand(n):
  w,F,out=P[n]; d=f'{R}/{n}-hand'; shutil.rmtree(d,ignore_errors=True); s,t=d+'/s',d+'/post'; os.makedirs(s+'/dep')
  for p,x in F.items(): open(f'{s}/{p}','w').write(x)
  shutil.copytree(s,t)
  for x in F:
    if not x.startswith('dep/'): u=open(f'{t}/{x}').read().replace('legacy','acme'); open(f'{t}/{x}','w').write(u)
  json.dump([dict(directory=s,file=f'{s}/{f}',arguments=['g++-13','-std='+STD,'-I'+s,'-c',f'{s}/{f}']) for f in ('m.cpp','b.cpp') if f not in out],open(d+'/cdb.json','w'))
  open(d+'/rule','w').write('relocate legacy => :: acme\nenumerate\n'); A=['--store',d+'/st','--owned',s,'--readonly',s+'/dep']
  q=lambda a:sp.run(['nice',SLIP,*a],cwd=d,env=env,capture_output=True,text=True)
  p=q(['parse','-j','2','--db','cdb.json',*A]); m=re.search(r'^plan (\S+)',p.stdout,re.M)
  if not m: return n+' parse '+p.stderr[-200:]
  p1=q(['declare','-j','2','--plan',m[1],'--from',d+'/rule','--out',d+'/r',*A,'--root',s,'--post',t]); p2=q(['verify','-j','2','--plan',m[1],'--declared',d+'/r','--root',s,'--post',t,'--store',d+'/st','--report',d+'/rep','--findings','1000'])
  v=[(val(s,c),val(t,c)) for c in('g++-13','clang++-19')]
  try: V=json.load(open(d+'/rep')); g=[(x['kind'],x.get('name') or x.get('key'),x.get('reason')) for x in V['findings']['groups'][:3]]; r=V['verdict']+' findings '+str(V['findings']['total'])+' '+str(g if g else '')
  except Exception: r='no report '+(p1.stderr+p2.stderr)[-250:]
  return f"{n:27} hand image, all legacy -> acme: g++13 {v[0]} clang19 {v[1]} slip verify: {r}"
if __name__=='__main__':
  what=sys.argv[1]
  if what=='run':
    with ThreadPoolExecutor(8) as ex:
      for o in ex.map(go,[(n,m) for n in P for m in ('eng','lad')]): print(o,flush=True)
  else:
    P.update(P0)
    with ThreadPoolExecutor(8) as ex:
      for o in ex.map(hand,list(P)): print(o,flush=True)
