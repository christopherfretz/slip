#!/bin/bash
# zz_q4: parse a cdb with and without --owned into two stores; compare shard dumps minus owned parts.
set -u
SLIP=/build/slip-helper/target-rev-172s2/debug/slip
D=$1; OWNED=$2
cd "$D"
rm -rf s0 s1
mkdir s0 s1
"$SLIP" parse --db cdb.json --store s0 -j4 > p0.out 2>&1; echo "parse0 exit $?"
"$SLIP" parse --db cdb.json --store s1 --owned "$OWNED" -j4 > p1.out 2>&1; echo "parse1 exit $?"
grep -E '^plan|shard ok' p0.out p1.out
for f in s0/shards/*/map.0/*.shard; do
  b=${f#s0/}
  "$SLIP" dump "$f" > a.json; "$SLIP" dump "s1/$b" > b.json
  python3 -I - a.json b.json <<'PY'
import json,sys
a=json.load(open(sys.argv[1])); b=json.load(open(sys.argv[2]))
def strip(x):
    s=x['sections']
    s.pop('owned_lists',None)
    s['counters']=[c for c in s.get('counters',[]) if not c['name'].startswith('map.owned') and 'time' not in c['name'] and not c['name'].endswith('.ns') and 'peak' not in c['name'] and 'rss' not in c['name']]
    return x
ol=b['sections'].get('owned_lists')
oc=[c for c in b['sections']['counters'] if c['name'].startswith('map.owned')]
sa=strip(a); sb=strip(b)
ks=set(sa['sections'])|set(sb['sections'])
diff=[k for k in sorted(ks) if sa['sections'].get(k)!=sb['sections'].get(k)]
print(b['sections']['header']['observer'][:12], 'status', b['sections']['outcome']['status'], 'lists', None if ol is None else len(ol.get('lists',[])) if isinstance(ol,dict) else ol, 'owned-counters', {c['name']:c['value'] for c in oc}, 'DIFF' if diff else 'same', diff)
if diff:
    for k in diff:
        if k=='counters':
            ca={c['name']:c['value'] for c in sa['sections'][k]}; cb={c['name']:c['value'] for c in sb['sections'][k]}
            print('  counters differ', {n:(ca.get(n),cb.get(n)) for n in set(ca)|set(cb) if ca.get(n)!=cb.get(n)})
PY
done
echo DONE
