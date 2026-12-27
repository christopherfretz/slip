import json,collections
C=['clang19','gcc13','gcc14','gcc16']; v=lambda x: None if x is None else [str(x.get(c,'?'))[:40] for c in C]
for f in ('fin','fin-j'):
    c=collections.Counter(); vd=collections.Counter(); odd=0
    for l in open(f'$BUILD/622-scratch/{f}.jsonl'):
        d=json.loads(l); c[(d['mode'],d['std'],d['state'])]+=1
        if d['state']=='WRONG': print(f,'WRONG',d['case'],d['mode'],d['std'],v(d['before']),v(d['after']),d['verdict'])
        if d['state']=='same':
            vd[(d['mode'],d['std'],d['verdict'])]+=1
            if len(set(v(d['before'])))>1: print(f,'compilers differ before',d['case'],d['mode'],d['std'],v(d['before'])[:2],v(d['after'])[:2]); odd+=1
    print(f,sorted(c.items()),sorted(vd.items()),'odd',odd)
