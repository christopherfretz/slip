#!/usr/bin/env python3
"""The readers that the judge of a run did not accept, those that do not parse included, as Markdown.

    refusal2.py OUT SLIP ROOT      (../renames/refusal.py knows only readers that parse)
"""
import collections
import glob
import json
import re
import subprocess
import sys

out, slip, root = sys.argv[1:4]
r = json.load(open(out + '/report.json'))
ok = {x['observer'] for x in r.get('verified_by_outcome') or []}
held = [x for x in r['not_verified'] if x['observer'] not in ok]
state = collections.Counter(x['state'] for x in held)
clean = lambda s: s.replace(root + '/', '').replace('src/clang/', '')
print('%d readers not accepted: %s.\n' % (len(held), ', '.join('%d `%s`' % (n, s) for s, n in state.most_common())))
first, shape = collections.Counter(), collections.Counter()
for x in held:
    if x['state'] == 'not_parsed':
        first[clean(x['message'])] += 1
        shape[clean(x['message']).split(': ', 1)[1]] += 1
print('| First error of a reader that does not parse | Readers |\n|---|---:|')
for k, n in shape.most_common(12):
    print('| %s | %d |' % (k.replace('|', '\\|'), n))
print('\nIn full, the most frequent: `%s` (%d readers).\n' % first.most_common(1)[0])
kinds, same, one, total = collections.Counter(), collections.Counter(), {}, 0
for x in held:
    if x['state'] == 'not_parsed':
        continue
    d = json.loads(subprocess.check_output([slip, 'dump', glob.glob('%s/store/shards/*/verify.1/%s.shard' % (out, x['observer']))[0]]))['sections']
    total += d['verdict']['total']
    for g in d['verdict']['findings']:
        kinds[g['kind']] += 1
        same[g['kind'], 'equal' if g['pre'] == g['post'] else 'different'] += 1
        one.setdefault(g['kind'], (clean(x['main']), g))
print('Readers that parse: %d findings in all; at most 64 are listed for a reader.\n' % total)
print('| Kind, listed findings | Findings | Hashes before and after equal | different |\n|---|---:|---:|---:|')
for k, n in kinds.most_common():
    print('| `%s` | %d | %d | %d |' % (k, n, same[k, 'equal'], same[k, 'different']))
for k, n in kinds.most_common():
    print('\nOne `%s`, of the reader `%s`:\n\n```json\n%s\n```' % (k, one[k][0], clean(json.dumps(one[k][1], indent=1))))
