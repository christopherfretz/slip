import sys; sys.path.insert(0,'$BUILD/scratch/gccstarts'); import gs,subprocess,os
I13=['-nostdinc++','-isystem','/usr/include/c++/13','-isystem','/usr/include/x86_64-linux-gnu/c++/13']
I14=[x.replace('13','14') for x in I13]
for c in('g++-13','g++-14','clang++-19'):
  for ln,I in(('lib13',I13),('lib14',I14)):
    for std in('17','20','23'):
      got={}
      for o in('-O0','-O2','-O3'):
        r=subprocess.run([c,*I,'-w','-std=c++'+std,o,'-S','t/red.cpp','-o','t/red.s'],capture_output=True,text=True)
        got[o]=tuple(sorted(gs.scan('t/red.s')['refs'])) if not r.returncode else 'ERR '+r.stderr[:300]
      print(c,ln,std,got['-O0'] if len(set(got.values()))==1 else got)
