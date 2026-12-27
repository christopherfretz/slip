import os,re
src=open('$BUILD/wt/785/crates/slip_cli/tests/migrate_run/wp584_compilers.rs').read()
R=re.search(r'const REQUIRES: &str = "(.*?)\n";',src,re.S).group(1).replace('\\"','"')+'\n'
D=re.search(r'const DECLTYPE: &str = "(.*?)\n";',src,re.S).group(1).replace('\\"','"')+'\n'
L=[("explicit constexpr X() {}","","{}"),("explicit constexpr X(int) {}","int a;","{1}")]
for t,m in(('req',R),('dec',D)):
  for i,(x,y,l) in enumerate(L):
    for n in('k','other'):
      d=f'w584/w-{t}{i}-{n}/src'; os.makedirs(d+'/dep',exist_ok=True)
      open(d+'/m.cpp','w').write(m.replace('LIST',l))
      open(d+'/dep/dep.h','w').write(f"#pragma once\nstruct X {{ {x} }};\nstruct Y {{ {y} }};\nnamespace acme {{ constexpr int {n}(X, int) {{ return 9; }} }}\n")
