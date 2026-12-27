"""cost.py <tag>: CPU per binary: clang and each g++ lane, split object/link/check, from the per-launch records."""
import json,sys,collections
C=collections.defaultdict(collections.Counter); W=collections.defaultdict(collections.Counter)
for l in open(f'log/{sys.argv[1]}.jsonl'):
    r=json.loads(l); b=r['bin'].rsplit('-',1)[0]
    if r['kind']!='cc': C[b]['runs']+=1; continue
    m=r.get('mode','info'); m='img' if m in('object','link') else m
    C[b]['clang.'+m]+=r['clang']['cpu']; C[b]['n.'+m]+=1
    for g in('13','14','13O2','14O2'):
        if g in r and 'cpu' in r[g]: C[b][g+'.'+m]+=r[g]['cpu']
for b,c in sorted(C.items()): print(b,{k:round(v,1) for k,v in sorted(c.items())})
