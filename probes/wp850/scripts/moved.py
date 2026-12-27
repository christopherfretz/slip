"""moved.py OUT LISTING... : moved.tsv on stdout. LISTING is the output of `slip units --plan ID --store OUT/store --only FILE`."""
import json, sys
m = {k[:16] for k in json.load(open(sys.argv[1] + '/summary.json'))['sides']['movers']}; n = {}
for p in sys.argv[2:]:
    for l in open(p, errors='replace'):
        f = l.rstrip('\n').split(' ', 4)
        if f[0] in m: n.setdefault(f[0], (f[1], f[4]))
assert len(n) == len(m), (len(n), len(m))
print('kind\tentity (its name before)')
for k, e in sorted(n.values(), key=lambda x: x[1]): print(k, e, sep='\t')
