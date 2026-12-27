import json,sys,os
K=('exit','published','stop','pins','diff','pre','post','verify','jr')
M={r['prog']:r for r in map(json.loads,open('mrg.jsonl')) if r['mode']=='lad'}
P={}
for l in open('probe.jsonl'):
    r=json.loads(l); P.setdefault(r['bin'],{})[r['prog']]=r
def d(a,b): return {k:(a.get(k),b.get(k)) for k in K if a.get(k)!=b.get(k) and k!='diff'} or ({'diff':1} if a.get('diff')!=b.get('diff') else {})
def al(r,b):
    try: s=json.load(open(f"roots/{r}-lad-{b}/s.json"))
    except Exception: return None
    return s.get('old_spelling_aliases'),s.get('alias_count')
for b,R in P.items():
    print('==',b,len(R)); ref=M if b=='probe-none' else P['probe-none']
    for p,r in sorted(R.items()):
        if p in ref and d(ref[p],r): print('  ',p,d(ref[p],r), al(p,b))
        if r.get('published') and (r['pre']!=r['post'] or r['verify']!='verified'): print('  WRONG?',p,r['pre'],r['post'],r['verify'])
