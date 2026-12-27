"""tables.py OUT RESULT [J ...] : judgments.tsv, not-parsed.tsv and rejected-rows.tsv (of the judgments J) from OUT/dump.
The place of a not-waived row is found as in probes/standin-pin/tools/rows.py: a finding counts when `not_waived` has rule r1 with
its kind, or its cause is that of an entry of rule r2 or r3, or of rule r4 with two different digests. The place is the one after
the edit, or the one before if there is none after."""
import collections, glob, json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import cell, scrub
from shards import FIRST, state
out, res = sys.argv[1:3]; want = {int(x) for x in sys.argv[3:]}
mains = json.load(open(out + '/mains.json'))
short = lambda p: scrub(p).replace('src/llvm/include/', '')
def placed(s):
    v, c = s.get('verdict') or {}, s.get('causes') or {}; nw = c.get('not_waived') or []
    r1 = {n['kind'] for n in nw if n['rule'] == 'r1'}; soft = {n['cause'] for n in nw if n['rule'] in ('r2', 'r3')}
    r4 = {n['cause'] for n in nw if n['rule'] == 'r4'}
    cause = {x['finding']: c['names'][x['cause']] for x in c.get('findings') or []}
    for i, x in enumerate(v.get('findings') or []):
        if x['kind'] in r1 or cause.get(i) in soft or (cause.get(i) in r4 and x.get('pre') != x.get('post')):
            w = x.get('where') or {}; w = w.get('post') or w.get('pre') or {}
            f = w.get('file') or x.get('file')
            yield x['kind'], f"{short(f) if f else '?'}:{w.get('line', 0)}", w.get('node', ''), cause.get(i, ''), x.get('name') or ''
def short_name(names): return '; '.join(cell(n)[:160] for n, _ in names.most_common(2))
J, NP, RR = [], [], []
for p in sorted(glob.glob(out + '/dump/verify.*.jsonl')):
    j = int(p.split('.')[-2]) - FIRST + 1
    S = [json.loads(l) for l in open(p)]; st = collections.Counter(map(state, S))
    lad = f'{out}/rounds/site-ladders-{j - 1 + FIRST}.json'; plan = '?'; held = '?'
    if os.path.exists(lad):
        d = json.load(open(lad)); plan = d['map_round']; held = len((d.get('site_ladders') or {}).get('pins') or [])
    J.append((j, plan, st['verified'] + st['by_outcome'], st['verified'], st['by_outcome'], st['rejected'], st['unverified'], st['not_parsed'], len(S), held))
    g = collections.Counter(cell((s['outcome'].get('message') or s['outcome'].get('status'))) for s in S if state(s) == 'not_parsed')
    for m, n in g.most_common():
        a = m.split(': ', 1); NP.append((j, plan, n, *(a if len(a) == 2 else ('-', m))))
    if j not in want: continue
    rej = [s for s in S if state(s) in ('rejected', 'unverified')]
    who, rows, names = collections.defaultdict(set), collections.Counter(), collections.defaultdict(collections.Counter)
    differ = 0
    for s in rej:
        o = s['header']['observer'] if 'header' in s else s['shard'].split('.')[0]; t = 0
        for kind, place, node, cause, name in placed(s):
            k = (place, kind, node, cause); who[k].add(o); rows[k] += 1; names[k][name] += 1; t += 1
        differ += t != sum(n['keys'] for n in (s.get('causes') or {}).get('not_waived') or [])
        if not t: k = ('-', 'no placed row', state(s), ''); who[k].add(o); rows[k] += 1
    print(f'judgment {j}: {len(rej)} rejected or unverified, {len(who)} groups; readers whose placed rows do not add up to the tool\'s own count: {differ}')
    for k in sorted(who, key=lambda k: (-len(who[k]), -rows[k], k)):
        r = sorted(scrub(mains[o]).replace('src/clang/', '') for o in who[k])
        RR.append((j, len(r), rows[k], *k, short_name(names[k]), r[0]))
def write(name, head, rows):
    with open(f'{res}/{name}', 'w') as f:
        f.write(head + '\n'); f.writelines('\t'.join(cell(c) for c in r) + '\n' for r in rows)
write('judgments.tsv', 'judgment\tplan\taccepted (of 104)\tverified\tby outcome\trejected\tunverified\tnot parsed\tshards\tpins in the round file', J)
write('not-parsed.tsv', 'judgment\tplan\treaders\tfirst error: place\tfirst error: text', NP)
if want: write('rejected-rows.tsv', 'judgment\treaders\trows\tplace\tkind\tnode\tcause\tentities (two most frequent)\tone reader', RR)
for r in J: print(*r, sep='\t')
