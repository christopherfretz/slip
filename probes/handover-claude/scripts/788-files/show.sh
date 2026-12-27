# show.sh <binary> <run dir> : per map round: refused/replaced claims and the head/t2 counters
B=$1; D=$2
for f in $(ls $D/st/shards/*/map.*/*.shard | sort -t. -k2); do echo "[$(echo $f | grep -o 'map\.[0-9]*')]"; $B dump $f > $BUILD/788-scratch/dump.txt; python3 - <<'P'
import re
t=open('$BUILD/788-scratch/dump.txt').read()
m=re.search(r'"claims": (\[)',t)
import json
d=json.JSONDecoder()
if m:
  cl,_=d.raw_decode(t[m.start(1):])
  for c in cl:
    if c.get('stance')!='keep': print('  ',{k:v for k,v in c.items() if k not in('file','tiers','votes','subjects','obligation')} if len(str(c))<700 else str(c)[:700])
c=re.findall(r'"name": "(m4\.rq[^"]*)",\s*"value": ([1-9]\d*)',t)
print('   ',' '.join(f'{a[6:]}={b}' for a,b in c if any(x in a for x in('head','t2','body','unseen','captured'))))
P
done
