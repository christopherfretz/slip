"""holds.py SUMMARY OUT.tsv : the holds of the final plan, by cause text and by reason."""
import collections, json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import judged, cell
s = json.load(open(sys.argv[1])); out = open(sys.argv[2], 'w')
j = list(judged(s))[-1]
lines, ents, mixed = collections.Counter(), collections.defaultdict(set), collections.Counter()
rlines, rents, ex = collections.Counter(), collections.defaultdict(set), {}
for n, stay in enumerate(j.get('stays', []), 1):
    files = stay.get('files') or []
    for u in stay['units']:
        rents[u['reason']].add(u['key'])
        if not files: rlines[u['reason']] += 1
    units = stay['units']
    if files:
        reached = [u for u in units if 'from' in u]; units = [u for u in units if 'from' not in u]
        for u in reached:
            c = ('reach', 'found only through ' + cell(', '.join(u['from']))); rlines['reach'] += 1
            lines[c] += 1; ents[c].add(u['key']); ex.setdefault(c, f"plan {n}: {u['name']}")
        why = {cell(f['why']) for f in files}
        for f in files:
            lines[(f['reason'], cell(f['why']))] += 1; rlines[f['reason']] += 1
            ex.setdefault((f['reason'], cell(f['why'])), f"plan {n}: {f['main']}")
        for c in why:
            ents[('inputs' if files[0]['reason'] != 'file' else 'file', c)] |= {u['key'] for u in units}
            if len(why) > 1: mixed[c] += 1
    else:
        for u in stay['units']:
            c = (u['reason'], 'found only through ' + cell(', '.join(u['from'])) if 'from' in u else f"named by the rejection ({u['reason']}), no cause text")
            lines[c] += 1; ents[c].add(u['key']); ex.setdefault(c, f"plan {n}: {u['name']}")
print('# holds by cause text; a hold line is one `stays` line of the log', file=out)
print('# a stay with files of several causes gives the entities of the whole stay to each of them (last column: how many such stays)', file=out)
print('hold_lines\tdistinct_entities\treason\tcause\tfirst_example\tstays_with_several_causes', file=out)
for c in sorted(lines, key=lambda c: (-len(ents[c]), -lines[c], c)):
    print(lines[c], len(ents[c]), c[0], c[1], cell(ex[c]), mixed[c[1]], sep='\t', file=out)
print('\n# holds by reason\nhold_lines\tdistinct_entities\treason', file=out)
for r in sorted(rents, key=lambda r: -len(rents[r])): print(rlines[r], len(rents[r]), r, sep='\t', file=out)
c = s.get('stayer_census', {})
print('\n# final stayers by rule (S6:pin are the holds above, S7 are ties)\nstayers\trule', file=out)
for k, v in sorted(c.get('by_rule', {}).items(), key=lambda x: -x[1]): print(v, k, sep='\t', file=out)
print(f"\n# movers {c.get('movers')}, stayers {c.get('stayers')}, moved {c.get('moved_pct')} %, pins_added {s.get('pins_added')}", file=out)
