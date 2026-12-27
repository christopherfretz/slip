import json,collections,sys,os
def L(*fs):
    d={}
    for f in fs:
        f='$BUILD/617-scratch/hard-'+f+'.jsonl'
        if os.path.exists(f):
            for l in open(f):
                r=json.loads(l); d[(r['name'],r['std'])]=r
    return d
def g(b): return 'dtor (out_dtor)' if b=='out_dtor' else 'vla (out_vla*)' if b.startswith('out_vla') else 'complete digest (in_dtor, in_vla*)' if b in('in_dtor','in_vla','in_vlatype') else 'closure'
for std in('c++23','c++20'):
    s=std[-2:]; B,U=L('engb'+s),L('engu'+s); print('==',std,len(B),len(U))
    c=collections.Counter(); ca=collections.Counter()
    for lab,D in(('base',B),('wp617',U)):
        for (n,_),r in D.items():
            loc,b,rw=n.split('|'); c[(rw,g(b),lab,r['st'][:30])]+=1
            if rw=='right' and r['st']=='nothing':
                ca[(lab,g(b),tuple(sorted({x for e in r['rej'] for x in (e[3] or {})})),tuple(sorted({x for e in r['rej'] for x in (e[2] or {}) if x in('changed','derived_changed','recorded_part_differs','part_not_written','added','removed')})))]+=1
    for k,v in sorted(c.items()): print(v,*k)
    for k,v in sorted(ca.items(),key=lambda x:(x[0][0],-x[1])): print('  lost',v,*k)
    both=B.keys()&U.keys(); d=[(k,B[k]['st'],U[k]['st']) for k in both if B[k]['st']!=U[k]['st']]; print('compared',len(both),'differ',len(d),d[:5])
