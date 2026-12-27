import pathlib
D=pathlib.Path('$BUILD/619-scratch/probe3/pair'); P={}
for n in('right','wrong'): P[n]=((D/n/'dep.h').read_text(),(D/n/'before.cpp').read_text().replace('#include "dep.h"\n',''))
P['oneonly']=(P['right'][0].replace('t == t; hit(t);','t == t;'),P['right'][1])
P['hitfirst']=(P['right'][0].replace('t == t; hit(t);','hit(t); t == t;'),P['right'][1])
