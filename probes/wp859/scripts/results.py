"""results.py OUT RESULT REFERENCE_ROWS.tsv : holds-by-plan.tsv; prints the table of the 20 largest groups of each judgment in
rejected-rows.tsv beside the reference's. REFERENCE_ROWS is `probes/wp850/rejected-rows.tsv` of `wip/850-standin-main`.
holds-by-plan.tsv: from `judged_control.stays` of the summary. The tool holds the union of what its files read, and does not say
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
with open(res + '/holds-by-plan.tsv', 'w') as f:
    f.write('plan\treason\tcause\thold lines\tentities: the most that one file of the cause holds\tentities: the whole hold of this plan and reason\tthe file that holds the most\n')
    f.writelines('\t'.join(map(cell, map(str, r))) + '\n' for r in rows)
    f.write('\n# distinct entities by reason (each entity once)\nreason\tentities\n')
    f.writelines(f'{r}\t{n}\n' for r, n in collections.Counter(seen.values()).most_common())
    f.write('\n# stayers of the last plan by rule\nrule\tentities\n'); f.writelines(f'{r}\t{n}\n' for r, n in s['stayer_census']['by_rule'].items())
    f.write('\n# held entities by class (the tool\'s own count)\nclass\tentities\n'); f.writelines(f'{r}\t{n}\n' for r, n in s['stayer_census']['pinned_by_class'].items())
def groups(p):
    g = collections.defaultdict(dict)
    for l in list(open(p))[1:]:
        x = l.rstrip('\n').split('\t'); g[int(x[0])][(x[4], x[3], x[5], x[6])] = int(x[1])
    return g
mine, c = groups(res + '/rejected-rows.tsv'), groups(ref)
for j in sorted(mine):
    m, r = mine[j], c.get(j, {})
    print(f'\njudgment {j}: groups here {len(m)}, at the reference\'s judgment {j} {len(r)}, only here {len(set(m) - set(r))}, only there {len(set(r) - set(m))}, with another reader count {sum(m[k] != r[k] for k in m if k in r)}')
    print('| place | kind | readers here | readers, reference |\n|---|---|---|---|')
    for k, v in sorted(m.items(), key=lambda kv: (-kv[1], kv[0][1]))[:20]: print(f'| `{k[1]}` | {k[0]} {k[2]} | {v} | {r.get(k, "-") if r else "no rows kept"} |')
