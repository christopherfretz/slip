# Cost: the three programs with unrelated movers, in the same header (`same`) or in one of their own (`own file`); a0/a1 also with a caller
import a,b0
P={}
O='namespace legacy {\nstruct Other { int v = 1; };\ninline int other() { return Other().v; }\n}\n'
src={'A function':a.P['a1 function'],'A brief':a.P['a0 brief, h not called'],'B1 built-in |':b0.P['B1 built-in |'],'B2 range-for':b0.P['B2 range-for']}
for n,p in src.items():
    for w in('same header','own header'):
        f=dict(p['files']); last=f['m.cpp'].rstrip()
        i=last.rindex('return '); f['m.cpp']=last[:i]+'return legacy::other() - 1 + '+last[i+7:]+'\n'
        if w=='same header' and 'own.h' in f: f['own.h']+=O
        else: f['other.h']='#pragma once\n'+O; f['m.cpp']='#include "other.h"\n'+f['m.cpp']
        # a second unit that reads only the unrelated part
        P[n+', other in '+w]=dict(p,files=f)
