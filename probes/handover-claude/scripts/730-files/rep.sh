# rep.sh <dir of run.py's output for one program> <new round> : slip verify of its image, what is not waived
cd $1; SLIP_T_PRE=9223372036854775808 SLIP_T_PREMISE=1 SLIP_T_RO=1 ${SLIP:-$BUILD/changed-scratch/slip-t6} verify --plan $(basename st/plans/*.plan .plan) --round $2 --declared st/declared/$(ls st/declared) --overlay $(basename st/overlays/*.ovly .ovly) --store st -j 2 --findings 100000 --locate 100000 --report rep.json > v.out 2>v.err
python3 - <<'P'
import json
d=json.load(open('rep.json'))
print({k:v for k,v in d['observers'].items() if v}); print(json.dumps(d.get('not_waived')))
for g in d['findings']['groups']:
    if g['kind']!='derived_indeterminate' or g['pre']!=g['post']: print(g['kind'],g['name'][:170],g.get('cause'),(g['pre'] or '-')[:8],(g['post'] or '-')[:8])
P
