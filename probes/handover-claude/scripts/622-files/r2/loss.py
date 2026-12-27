import json,sys,os
D={}
for t in('f1main','f1c'):
    for l in open(t+'.jsonl'):
        d=json.loads(l)
        if d['mode']=='judged' and d['std']=='20': D[t,d['case']]=d
def f(o,k):
    if isinstance(o,dict):
        for a,b in o.items():
            if a==k: yield b
            yield from f(b,k)
    elif isinstance(o,list):
        for b in o: yield from f(b,k)
for n in sys.argv[1:]:
    w=f'$BUILD/622-scratch/p-f1c/{n}-20-judged'; print('=====',n)
    for r,_,fs in os.walk(w+'/src'):
        for x in fs: print('--',os.path.relpath(r+'/'+x,w+'/src')); print(''.join(l for l in open(r+'/'+x) if not l.startswith('#pragma')),end='')
    print('  main image:'); [print('   ',p) for p in D['f1main',n].get('plus',[])]
    s=json.load(open(w+'/s.json'))
    for u in f(s,'unpublished'):
        for r in (u or {}).get('readers',[]):
            for x in r['rows']:
                e=x.get('evidence') or {}; q=lambda k:(e.get(k) or {}); print('  now:',x['reason'],e.get('kind'),q('pre').get('path','').split('/')[-1],q('pre').get('line'),q('pre').get('what'), json.dumps(e)[:0 if e.get('pre') else 400])
