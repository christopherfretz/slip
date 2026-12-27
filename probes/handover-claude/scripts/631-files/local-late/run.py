import os,subprocess,json,shutil,sys
S=os.path.dirname(os.path.abspath(__file__)); SLIP='$BUILD/target/main-f9d31c0efc/release/slip'
SL={'static':'static int v=f(T()); return v;','static_const':'static const int v=f(T()); return +v;','auto_const':'const int v=f(T()); return +v;','auto_plain':'int v=f(T()); return v;'}
def dep(b): return 'constexpr int f(int);\ntemplate<class T> auto sl(){ %s }\nstruct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}\nnamespace legacy{ } namespace acme{ template<class T> int hit(const B&,T,char(*)[sizeof(sl<T>())]=0); }\n'%b
M='#include "dep/d.h"\nnamespace legacy{ struct E:B{}; }\nint x=sizeof(hit(legacy::E{},0));\nconstexpr int f(int){ return __builtin_is_constant_evaluated()?30:55; }\nint main(){ return sl<int>(); }\n'
def val(d,cxx,std):
    r=subprocess.run([cxx,'-std='+std,'-w','-I',d,d+'/src/m.cpp','-o',d+'/a.out'],capture_output=True,text=True)
    return subprocess.run([d+'/a.out']).returncode if r.returncode==0 else 'nobuild'
for name,b in SL.items():
  for std in ('c++17','c++20','c++23'):
    for mode in ([],['--site-ladders']):
      d='%s/%s-%s-%s'%(S,name,std[-2:],'lad' if mode else 'ord'); shutil.rmtree(d,ignore_errors=True); os.makedirs(d+'/src/dep')
      open(d+'/src/dep/d.h','w').write(dep(b)); open(d+'/src/m.cpp','w').write(M)
      json.dump([{'directory':d+'/src','file':d+'/src/m.cpp','arguments':['clang++','-std='+std,'-c',d+'/src/m.cpp']}],open(d+'/cc.json','w'))
      pre=[val(d,c,std) for c in ('g++','clang++-19')]
      r=subprocess.run([SLIP,'migrate','run','--from','legacy','--to','acme','-j','1','--db',d+'/cc.json','--owned',d+'/src','--readonly',d+'/src/dep','--store',d+'/store','--summary',d+'/s.json','--relative-to',d,'--patch',d+'/p.patch']+mode,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
      if r.returncode: print(name,std,mode,'rc',r.returncode,r.stderr[-300:]); continue
      s=json.load(open(d+'/s.json')); p=os.path.getsize(d+'/p.patch') if os.path.exists(d+'/p.patch') else 0
      post='-'
      if p:
        a=subprocess.run(['patch','-p1','-d',d,'-i',d+'/p.patch'],capture_output=True,text=True)
        if a.returncode: a=subprocess.run(['patch','-p0','-d',d,'-i',d+'/p.patch'],capture_output=True,text=True)
        post=[val(d,c,std) for c in ('g++','clang++-19')] if a.returncode==0 else 'patchfail'
      print(name,std,'lad' if mode else 'ord',s.get('stop_reason'),'patch' if p else 'none',pre,'->',post)
