import json,sys
M,s=sys.argv[1:3]; pick=sys.argv[3:]
import pathlib
for l in open(f'$BUILD/619-scratch/{M}.jsonl'):
    r=json.loads(l)
    if pick and not any(p in r['name'] for p in pick): continue
    x=json.load(open(f"$BUILD/619-scratch/t/{M}/{r['name']}-{r['std']}/rep-{s}.json"))
    print('##',r['name'],r['std'],r['clang++-19'],r['g++-14'],'strict',x['verdict'],'by-outcome',x['observers']['verified_by_outcome'],'not_waived',[(n['rule'],n['cause'],n['kind']) for n in x['not_waived']])
    if '-v' in sys.argv or len(pick): 
        for g in x['findings']['groups']: print('     ',g['kind'],g['name'][:150],g['cause'] or g.get('field'),'pre' if g['pre'] else '-','post' if g['post'] else '-')
        print('     one-sided',[(q['side'],q['name'][:80]) for q in x['one_sided_derived']['listed']])
