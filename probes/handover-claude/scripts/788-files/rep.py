import json,glob,collections,sys
R=[json.load(open(f)) for f in glob.glob('$BUILD/788-scratch/scan/*.json')]
print('TUs',len(R),'bad',sum(1 for r in R if r['rc'] or r['err'] or r['record']!='record complete'))
G=collections.defaultdict(list)
for r in R:
    for k,d in r['defs'].items():
        for i,(s,e) in enumerate(d['ch']):
            sh={x.split(':')[1]:n for x,n in d['shapes'].items() if x.startswith(f'{i}:')}
            if sh: G[(k,d['name'],i,tuple(d['ch'][i]))].append((r['file'],sh,d['body']))
# extent the front end joins for a shape: index of last non-empty operand if at least two are non-empty
def ext(o):
    n=[i for i,c in enumerate(o) if c!='E']; return n[-1] if len(n)>=2 else None
tot=collections.Counter()
for (k,nm,i,c),L in sorted(G.items(),key=lambda x:x[0]):
    allsh=collections.Counter()
    for f,sh,b in L: allsh.update(sh)
    if not any('E' in o for o in allsh): tot['chains with no empty call']+=1; tot['readers of those']+=len(L); continue
    tot['chains with an empty call']+=1
    cl=collections.Counter()
    for f,sh,b in L:
        n=len(next(iter(sh)))-1; ex={o:ext(o) for o in sh}; full=any(v==n for v in ex.values())
        emp=[o for o in sh if 'E' in o]
        if not emp: cl['named only']+=1
        elif not full: cl['no full call']+=1
        elif any(v is not None and v!=n for v in ex.values()): cl['shorter paste']+=1
        elif any(ex[o] is None and [x for x in o if x!='E']==['A'] for o in emp): cl['argument survives']+=1
        else: cl['trial works']+=1
    print(k.split('/')[-1],nm,'chain',c,dict(allsh),'readers',len(L),dict(cl)); print('     ',L[0][2][:170]); print('     ',L[0][0][-60:])
print(dict(tot))
