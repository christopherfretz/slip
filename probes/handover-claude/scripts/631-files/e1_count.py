"""E1 ONLY census: e1_count.py <file or dir>...   One JSONL file per slice project (SLIP_E1_CENSUS=<file>).
An observer is judged once per round: the LAST row counts, `any round` is given beside it."""
import collections,json,pathlib,sys
F=[f for a in sys.argv[1:] for f in ([pathlib.Path(a)] if pathlib.Path(a).is_file() else sorted(pathlib.Path(a).rglob('*.jsonl')))]
last,anyc,der={},{},{}
for f in F:
    for l in f.read_text(errors='replace').splitlines():
        try: r=json.loads(l)
        except ValueError: print('unreadable line in',f); continue
        k=(str(f),r['observer'])
        if r['row']=='e1': last[k]=r; anyc[k]=anyc.get(k,False) or r['changed']; der.pop(k,None)
        else: der[k]=r
n=len(last); e=[k for k,r in last.items() if r['pre'] or r['post']]; c=[k for k in e if last[k]['changed']]; p=lambda x:f'{x} of {n} ({100*x/max(n,1):.2f} %)'
print('compared observers',n); print('with an E1 (stage 1 refuses all of these; STOP over ~1 %)',p(len(e))); print('  entry changed, last round',p(len(c))); print('  entry changed, any round',p(sum(anyc[k] for k in anyc)))
print('  only in pre',sum(not last[k]['post'] for k in e),' only in post',sum(not last[k]['pre'] for k in e)); print('derived units on one side only: pre',sum(bool(r['only_pre']) for r in der.values()),'post',sum(bool(r['only_post']) for r in der.values()),'observers')
t=collections.Counter((x[0],x[1]) for k in e for x in {tuple(y[:2]) for y in last[k]['pre']+last[k]['post']})
print('entity <- class : observers')
for (a,b),m in t.most_common(40): print(f'{m:6} {a[:90]} <- {b[:90]}')
for k in c[:20]: print('CHANGED',last[k]['main'],'\n   pre ',[x for x in last[k]['pre'] if x not in last[k]['post']][:4],'\n   post',[x for x in last[k]['post'] if x not in last[k]['pre']][:4])
