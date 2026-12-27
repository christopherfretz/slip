"""count.py TAG...: the directive and resident logs of a plan (sv.sh). Last decision of each directive counts."""
import collections,sys
for t in sys.argv[1:]:
    d=f'$BUILD/hdr-scratch/dir/S/{t}/'
    L={}
    for l in open(d+'dirs'):
        f=l.rstrip('\n').split('\t'); L[(f[0],f[1])]=f
    k=[f for f in L.values() if f[3]=='Keep' and f[4]!='Keep']
    b=lambda f,x: f'{x}=true' in f
    print(f'== {t}: directives {len(L)}, block {sum(b(f,"block") for f in L.values())}, kept only because of residents {len(k)}:',dict(collections.Counter(f[4] for f in k)))
    print('   of these: root itself',sum(f[2]=='clang' for f in k),'; mover and stayer reached',sum(b(f,'reach_m') and b(f,'reach_s') for f in k),'; mover and a stayer reached or declared in or below',sum((b(f,'reach_m') or b(f,'movers_below')) and (b(f,'reach_s') or b(f,'stay_direct') or b(f,'stay_nested')) for f in k))
    print('   block directives, target other than root',sum(b(f,'block') and f[2]!='clang' for f in L.values()),'with movers and stayers',sum(b(f,'block') and b(f,'movers_below') and (b(f,'stay_direct') or b(f,'stay_nested')) for f in L.values()))
    R=collections.defaultdict(lambda:[set(),False,'',set()])
    for l in open(d+'res'):
        fi,ow,de,kind,name,key=l.rstrip('\n').split('\t')
        if not key: continue
        r=R[key]; r[0].add(ow); r[2]=name; r[3].add((fi.split('/src/clang/')[-1],kind))
        if de=='def=true' and 'Template' not in kind.replace('TemplateSpec','Spec'): r[1]=True
    res={k:r for k,r in R.items() if 'owned=true' in r[0]}
    dep=[r for r in res.values() if 'owned=false' in r[0]]; own=[r for r in res.values() if 'owned=false' not in r[0]]
    print(f'   residents {len(res)}: seen in a read-only file by another unit {len(dep)}; never seen there: written definition {sum(r[1] for r in own)}, declared only {sum(not r[1] for r in own)}')
    for r in sorted(own,key=lambda r:r[2])[:200]:
        if t!='s104' or r[1]: print('     ','DEF ' if r[1] else 'decl',r[2][:90],sorted(r[3])[0])
