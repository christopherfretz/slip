#!/usr/bin/env python3
"""ana.py <label> [set] [ord|lad] : groups of published readers outside the set, by cause"""
import json,sys,collections,re
lab=sys.argv[1]; fs=sys.argv[2] if len(sys.argv)>2 else None; fm=sys.argv[3] if len(sys.argv)>3 else None
R=[json.loads(l) for l in open(f'$BUILD/606-scratch/p/{lab}.jsonl')]
def cause(q):
    k,n,f,c=q
    if isinstance(f,dict): f=(f.get('post') or f.get('pre') or {}).get('node')
    n=re.sub(r'<.*','<>',n); u='deduction' if n.startswith('bindings in ded') else 'match' if n.startswith('bindings in the match') else 'body' if '::<definition>' in q[1] else 'decl'
    return f'{k}/{u}/{c or f}'
def new(r):
    if r.get('gate'): 
        g=r['gate'][-1]; return g['new'],g['rows']
    s=r.get('sep')
    if s is None: return [],[]
    if isinstance(s,str): return [('?',s,[])],[]
    return s['new'],s['rows']
if __name__=='__main__':
    c=collections.Counter(); G=collections.defaultdict(list)
    for r in R:
        if fs and r['set']!=fs or fm and r['mode']!=fm: continue
        n,rows=new(r); c[(r['set'],r['mode'],r['std'],r['state'],'outside' if n else 'inside' if r['post'] is not None else '-')]+=1
        if n and r['post'] is not None:
            k=tuple(sorted({cause(q) for q in rows if q[0]!='x'})); G[(k,)].append((r['state'],r['set']+':'+r['name']+':'+r['mode']))
    for k,v in sorted(c.items()): print(*k,v)
    for (k,),v in sorted(G.items(),key=lambda x:-len(x[1])):
        w=[n for s,n in v if s=='WRONG']; a=[n for s,n in v if s!='WRONG']
        print(f'\n[{len(v)}] wrong {len(w)} right {len(a)}  '+' | '.join(k)[:600]); print('   W',w[:4]); print('   R',a[:6])
