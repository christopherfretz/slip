"""cut.py OUT RESULT : holds-entities.tsv, summary-cut.json, final.patch, migrate.log, memory.tsv; prints the memory peaks."""
import json, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import cell, judged, scrub
out, res = sys.argv[1:3]
s = json.load(open(out + '/summary.json')); j = list(judged(s))[-1]
with open(res + '/holds-entities.tsv', 'w') as f:
    f.write('plan\tjudgment\treason\tentity\tkey\tcause text\n')
    for n, st in enumerate(j['stays'], 1):
        why = '; '.join(sorted({cell(x['main']) + ': ' + cell(x['why']) for x in st['files']}))
        for u in st['units']:
            f.write('\t'.join([str(n), str(st['verify_round'] - 2**63 + 1) if 'verify_round' in st else '-', u['reason'], cell(u['name']), u['key'][:16], 'found only through: ' + cell(', '.join(u['from'])) if 'from' in u else why]) + '\n')
def cut(o, d=0):
    if isinstance(o, str):
        o = scrub(o); return o if len(o) <= 400 else o[:400] + f' ... [cut, {len(o)} characters]'
    if isinstance(o, list):
        n = 8 if d < 4 else 3
        return [cut(x, d + 1) for x in o[:n]] + ([f'... [cut, {len(o)} entries in all]'] if len(o) > n else [])
    if isinstance(o, dict):
        i = list(o.items()); r = {scrub(k): cut(v, d + 1) for k, v in i[:60]}
        if len(i) > 60: r['...'] = f'[cut, {len(i)} members in all]'
        return r
    return o
c = {k: cut(v) if k != 'changed_files' else [scrub(x) if isinstance(x, str) else cut(x) for x in v] for k, v in s.items()}
open(res + '/summary-cut.json', 'w').write(json.dumps(c, indent=1) + '\n')
open(res + '/final.patch', 'w').write(scrub(open(out + '/final.patch').read()))
with open(res + '/migrate.log', 'w') as w:
    for l in open(out + '/migrate.log', errors='replace'):
        l = scrub(l); w.write(l if len(l) <= 1200 else l[:1200] + f' ... [cut, {len(l)} characters]\n')
text = open(out + '/memory.tsv').read(); open(res + '/memory.tsv', 'w').write(text)
head, *rows = [l.split('\t') for l in text.splitlines() if l]
for i in (1, 2, 3, 4, 6):
    r = max(rows, key=lambda r: int(r[i])); print('peak', head[i], r[i], 'at', r[0])
