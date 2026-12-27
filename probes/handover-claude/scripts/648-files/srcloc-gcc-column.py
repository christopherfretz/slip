import subprocess,os,json,re,shutil
S='$BUILD/target/603e/release/slip'; D='$BUILD/scratch/srcloc'
CTL='struct A { template <class T> A(T) {} };\ninline int hit(A) { return 0; }\nnamespace legacy {}\nnamespace acme { inline int hit(const K<int> &) { return 1; } }\n'
MAIN='#include "d.h"\nnamespace legacy { struct E { int v; }; }\nint x = hit(legacy::E{});\n'
H='#include <source_location>\nnamespace llvm {\n%s}\n%s\nint main() { __builtin_printf("%%d\\n", f(1)); }\n'
HERE='template <class T> constexpr int here(T, std::source_location l = std::source_location::current()) { return l.column(); }\n'
P={'test program':('',H%(HERE,'template <class T> int f(T) { int a[llvm::here(T())]; return sizeof(a) / 4; }')),
'not a template':('',H%(HERE,'int f(int) { int a[llvm::here(1)]; return sizeof(a) / 4; }')),
'run time only':('',H%(HERE,'int f(int v) { return llvm::here(v); }')),
'builtin column':('',H%('constexpr int here(int, int c = __builtin_COLUMN()) { return c; }\n','int f(int) { int a[llvm::here(1)]; return sizeof(a) / 4; }')),
'line, twin':('',H%(HERE.replace('column','line'),'int f(int) { int a[llvm::here(1)]; return sizeof(a) / 4; }'))}
M={'engine':['--judged-control','--judge-rounds','40'],'ladders':['--site-ladders','--judge-rounds','10'],'ordinary':[]}
def val(d,cc,std):
    r=subprocess.run([cc,'-std='+std,'m.cpp','-I'+D+'/w/'+d.split('/w/')[1].split('/')[0]+'/dep','-o','x'],cwd=d,capture_output=True,text=True)
    return subprocess.run(['./x'],cwd=d,capture_output=True,text=True).stdout.strip() if r.returncode==0 else 'ERR('+next((l.split('error:')[1].strip()[:70] for l in r.stderr.splitlines() if 'error:' in l),'')+')'
n=0
for name,(h,mn) in P.items():
  for std in('c++20','c++23'):
    for m,o in M.items():
      n+=1; d=f'{D}/w/{n}'; os.makedirs(d+'/dep'); open(d+'/m.cpp','w').write(mn); open(d+'/dep/d.h','w').write(h)
      json.dump([dict(directory=d,file=d+'/m.cpp',arguments=['clang++-19','-std='+std,'-I'+d+'/dep','-c',d+'/m.cpp'])],open(d+'/cdb.json','w'))
      a=[S,*'migrate run --closed-world --db cdb.json --from llvm --to mason --owned m.cpp --store st -j 1 --patch p --summary q'.split(),*o,'--relative-to',d]
      r=subprocess.run(a,cwd=d,capture_output=True,text=True,env={**os.environ,'SLIP_HARNESS':'1'})
      q=open(d+'/q').read() if os.path.exists(d+'/q') else ''; s=re.search(r'"stop_reason": *"(\w+)"',q)
      pt=open(d+'/p').read() if os.path.exists(d+'/p') else ''; e=d+'/after'
      if pt: os.makedirs(e); shutil.copy(d+'/m.cpp',e); subprocess.run(['patch','-p0','-s','-f','-i',d+'/p'],cwd=e,check=True,capture_output=True)
      print(name,std,m,s[1] if s else 'NO SUMMARY '+r.stderr[-200:],'PUBLISHED' if pt else 'nothing',re.findall(r'\\+.*?(k->\\S*m\\(\\))',pt),*[f'{cc} {val(d,cc,std)}->{val(e,cc,std) if pt else "-"}' for cc in('clang++-19','g++-13','g++-14')],sep=' | ',flush=True)
