import sys,subprocess
sys.path.insert(0,'$NOTES/619-files')
import attack2_t as t
for n,(r,f) in t.P.items():
  for std in('c++20','c++23'):
    open('$BUILD/606-scratch/q/z.cpp','w').write(f['m.cpp'])
    c=subprocess.run(['clang++-19','-std='+std,'-w','z.cpp','-o','z'],cwd='$BUILD/606-scratch/q',capture_output=True,text=True)
    e=subprocess.run(['./z'],cwd='$BUILD/606-scratch/q').returncode if c.returncode==0 else c.stderr[:350]
    if e!=7: print(n,std,e)
