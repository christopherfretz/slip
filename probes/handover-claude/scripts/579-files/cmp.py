import json,collections
k=('published','stop','state','diff','pre','post','verify','err')
def load(*fs):
    R=collections.defaultdict(dict)
    for f in fs:
        for l in open(f):
            j=json.loads(l); R[(j['prog'],j['mode'])][j['bin']]=j
    return R
A=load('tri.jsonl','trif.jsonl'); B=load('triw.jsonl','triwo.jsonl')
for name,R in(('no other mover',A),('with other mover',B)):
    print('==',name,len(R),'incomplete',[x for x,v in R.items() if 'fin' not in v or 'main' not in v])
    for b in('main','571','fin'):
        w=[x for x,v in R.items() if b in v and v[b].get('published') and (v[b]['pre']!=v[b]['post'] or v[b]['verify']!='verified')]
        print('  wrong publications',b,len(w),w)
    for x,v in sorted(R.items()):
        m,f=v['main'],v['fin']
        good=m.get('published') and m['pre']==m['post'] and m['verify']=='verified'
        if m.get('diff')!=f.get('diff') and good: print('  DIFFERS from a good main:',x,'main',len(m['diff']),'lines; fin',len(f.get('diff',[])),'lines, pins',m['pins'],f['pins'])
        if bool(m.get('err'))!=bool(f.get('err')): print('  ERR',x,m.get('err'),f.get('err'))
    print('  pins main->fin differ:',[(x,v['main'].get('pins'),v['fin'].get('pins')) for x,v in sorted(R.items()) if v['main'].get('pins')!=v['fin'].get('pins')])
print('fin differs from 571r@86961edc82:',[x for x,v in A.items() if '571r' in v and 'fin' in v and any(v['571r'].get(q)!=v['fin'].get(q) for q in k+('pins','jr'))])
