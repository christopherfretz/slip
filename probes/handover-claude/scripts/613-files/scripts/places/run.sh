cd $BUILD/613-scratch/places
for b in main:$BUILD/target/main/release/slip h602:$BUILD/tmp/602-head h613:$BUILD/target/613/debug/slip; do (timeout 110 python3 img.py ${b#*:} ${b%%:*} > ${b%%:*}.txt 2>&1) & done; wait
python3 - <<'P'
import re
r={}
for l in('main','h602','h613'):
    for b in open(l+'.txt').read().split('== ')[1:]:
        n=b.split()[0]; ls=b.splitlines(); v=[x.strip()[:200] for x in ls if 'VERIFY' in x or re.match(r'      \w',x) or 'DECLARE' in x or 'NOT COMP' in x]
        r.setdefault(n,{})[l]=' | '.join(re.sub(r'by_outcome=\S+|VERIFY exit \d|cause=None','',x) for x in v)
for n in r:
    print(n); [print('   ',l,r[n].get(l)) for l in r[n]]
P
