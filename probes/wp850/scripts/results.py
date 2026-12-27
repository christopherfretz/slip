"""results.py OUT RESULT REFERENCE_ROWS.json : holds-by-cause.tsv, moved.tsv is made by moved.py; prints the table of the 20 largest
groups of judgment 4 beside the reference's. REFERENCE_ROWS is `probes/standin-pin/a-short/rows.json.gz`, unpacked.
holds-by-cause.tsv: from `judged_control.stays` of the summary. The tool holds the union of what its files read, and does not say
which file held which entity. So a cause has the largest count of one of its files (a lower bound of what it holds) beside the
size of the whole hold (an upper bound)."""
import collections, json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import cell, scrub
from shards import FIRST
out, res, ref = sys.argv[1:4]
s = json.load(open(out + '/summary.json')); J = s['rounds'][0]['site_ladders']['judged_control']['stays']
rows, seen, reasons = [], {}, collections.Counter()
for n, st in enumerate(J, 1):
    g = collections.defaultdict(list)
    for f in st['files'] or []: g[(f['reason'], scrub(f['why']))].append((f['held'], scrub(f['main'])))
    by = collections.Counter(u['reason'] for u in st['units'])
    for u in st['units']: seen[u['key']] = u['reason']
    for (r, why), fs in g.items():
        rows.append((n, r, why, len(fs), max(fs)[0], by[r], max(fs)[1]))
    for r in ('finding', 'diagnostic', 'reach'):
        for u in st['units']:
            if u['reason'] == r: rows.append((n, r, 'named: ' + u['name'] + (' (found through ' + ', '.join(u['from']) + ')' if r == 'reach' else ''), 1, 1, 1, '-'))
rows.sort(key=lambda r: (-r[5] if r[1] in ('inputs', 'file') else 0, -r[3], r))
with open(res + '/holds-by-cause.tsv', 'w') as f:
    f.write('plan\treason\tcause\thold lines\tentities: the most that one file of the cause holds\tentities: the whole hold of this plan and reason\tthe file that holds the most\n')
    f.writelines('\t'.join(map(cell, map(str, r))) + '\n' for r in rows)
    f.write('\n# distinct entities by reason (each entity once)\nreason\tentities\n')
    f.writelines(f'{r}\t{n}\n' for r, n in collections.Counter(seen.values()).most_common())
    f.write('\n# stayers of the last plan by rule\nrule\tentities\n'); f.writelines(f'{r}\t{n}\n' for r, n in s['stayer_census']['by_rule'].items())
    f.write('\n# held entities by class (the tool\'s own count)\nclass\tentities\n'); f.writelines(f'{r}\t{n}\n' for r, n in s['stayer_census']['pinned_by_class'].items())
R = json.load(open(ref)); 
def refgroups(j):
    c = collections.Counter()
    for x in R[f'verify.{j - 1 + FIRST}']:
        for k in {(p[0], p[1], p[2], p[3]) for p in x.get('places') or []}: c[k] += 1
    return c
for j in (2, 4):
    c = refgroups(j); t = [l.rstrip('\n').split('\t') for l in open(res + '/rejected-rows.tsv')][1:]
    t = [x for x in t if x[0] == str(j)]; mine = {(x[4], x[3], x[5], x[6]): int(x[1]) for x in t}
    print(f'\njudgment {j}: groups here {len(mine)}, reference {len(c)}, only here {len(set(mine) - set(c))}, only there {len(set(c) - set(mine))}, with another reader count {sum(mine[k] != c[k] for k in mine if k in c)}')
    print('| place | kind | readers here | readers, reference |\n|---|---|---|---|')
    for k, v in sorted(mine.items(), key=lambda kv: (-kv[1], kv[0][1]))[:20]: print(f'| `{k[1]}` | {k[0]} {k[2]} | {v} | {c[k]} |')
