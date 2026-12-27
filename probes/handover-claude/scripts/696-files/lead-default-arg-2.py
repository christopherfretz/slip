import subprocess,os,json,re,shutil
S='$BUILD/target/603e/release/slip'; D='$BUILD/scratch/696'
CTL='struct A { template <class T> A(T) {} };\ninline int hit(A) { return 0; }\nnamespace legacy {}\nnamespace acme { inline int hit(const K<int> &) { return 1; } }\n'
MAIN='#include "d.h"\nnamespace legacy { struct E { int v; }; }\nint x = hit(legacy::E{});\n'
P={'default-arg-template': ('template <class U> int probe(U, int);\ntemplate <class T> struct K { template <class U> friend int probe(U, int = 1) { return 1; } };\nint touch(...);\nnamespace acme { int touch(const K<int> &); }\n', '#include "d.h"\nnamespace legacy { struct E { int v; }; }\nconstexpr int x = sizeof(touch(legacy::E{}));\nint main() { return 7; }\n'), 'default-arg-dependent': ('int probe(int, int);\ntemplate <class T> struct K { friend int probe(T, int = 1) { return 1; } };\nint touch(...);\nnamespace acme { int touch(const K<int> &); }\n', '#include "d.h"\nnamespace legacy { struct E { int v; }; }\nconstexpr int x = sizeof(touch(legacy::E{}));\nint main() { return 7; }\n'), 'TWIN template, no default': ('template <class U> int probe(U, int);\ntemplate <class T> struct K { template <class U> friend int probe(U, int) { return 1; } };\nint touch(...);\nnamespace acme { int touch(const K<int> &); }\n', '#include "d.h"\nnamespace legacy { struct E { int v; }; }\nconstexpr int x = sizeof(touch(legacy::E{}));\nint main() { return 7; }\n')}
M={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','10'],'ordinary':[]}
def val(d,cc,std):
    r=subprocess.run([cc,'-std='+std,'m.cpp','-I'+D+'/w/'+d.split('/w/')[1].split('/')[0]+'/dep','-o','x'],cwd=d,capture_output=True,text=True)
    return subprocess.run(['./x'],cwd=d).returncode if r.returncode==0 else 'ERR('+next((l.split('error:')[1].strip()[:70] for l in r.stderr.splitlines() if 'error:' in l),'')+')'
n=0
for name,(h,mn) in P.items():
  for std in('c++17','c++20','c++23'):
    for m,o in M.items():
      n+=1; d=f'{D}/w/{n}'; os.makedirs(d+'/dep'); open(d+'/m.cpp','w').write(mn); open(d+'/dep/d.h','w').write(h)
      json.dump([dict(directory=d,file=d+'/m.cpp',arguments=['clang++-19','-std='+std,'-I'+d+'/dep','-c',d+'/m.cpp'])],open(d+'/cdb.json','w'))
      a=[S,*'migrate run --closed-world --db cdb.json --from legacy --to acme --owned m.cpp --readonly dep --store st -j 1 --patch p --summary q'.split(),*o,'--relative-to',d]
      r=subprocess.run(a,cwd=d,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
      q=open(d+'/q').read() if os.path.exists(d+'/q') else ''; s=re.search(r'"stop_reason": *"(\w+)"',q)
      pt=open(d+'/p').read() if os.path.exists(d+'/p') else ''; e=d+'/after'
      if pt: os.makedirs(e); shutil.copy(d+'/m.cpp',e); subprocess.run(['patch','-p0','-s','-f','-i',d+'/p'],cwd=e,check=True,capture_output=True)
      print(name,std,m,s[1] if s else 'NO SUMMARY '+r.stderr[-200:],'PUBLISHED' if pt else 'nothing',*[f'{cc} {val(d,cc,std)}->{val(e,cc,std) if pt else "-"}' for cc in('clang++-19','g++-13','g++-14')],sep=' | ',flush=True)
