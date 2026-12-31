#!/usr/bin/env python3
"""The readers that a rename's judge did not accept, as Markdown on standard output.

    refusal.py OUT SLIP ROOT

For each such reader: why the fresh-name rule did not hold, its findings, and
the count of keys not waived. Everything is from the reader's own shard, which
`slip dump` prints. The shard counts every finding by reason (the counters
`digest.cause.*`; their sum is checked against the total) but lists only the
first 64, so the KIND and the equal hashes are those of the listed ones.
"""
import collections
import glob
import json
import subprocess
import sys

out, slip, root = sys.argv[1:4]
r = json.load(open(out + '/report.json'))
ok = {x['observer'] for x in r.get('verified_by_outcome') or []}
fresh = {}
for x in r.get('fresh_name') or []:  # one entry for each rename of the run
    fresh.setdefault(x['observer'], []).append(x)
off, pairs, total, others = [], collections.Counter(), 0, collections.Counter()
held = sorted((x for x in r['not_verified'] if x['observer'] not in ok), key=lambda x: x['main'])
rows, whole, kinds, equal, why = [], collections.Counter(), collections.Counter(), collections.Counter(), collections.Counter()


def short(p):
    p = p.replace(root + '/', '')
    return p[p.index('/c++/') + 1:] if '/c++/' in p else p


for x in held:
    f = glob.glob('%s/store/shards/*/verify.1/%s.shard' % (out, x['observer']))[0]
    d = json.loads(subprocess.check_output([slip, 'dump', f]))['sections']
    names, listed = d['causes']['names'], d['verdict']['findings']
    cause = {c['finding']: names[c['cause']] for c in d['causes']['findings']}
    here = collections.Counter({c['name'][len('digest.cause.'):]: c['value'] for c in d['counters']
                                if c['name'].startswith('digest.cause.') and c['value']})
    if not sum(here.values()) == d['verdict']['total'] == x['findings']:
        off.append((short(x['main']), sum(here.values()), d['verdict']['total']))
    whole.update(here)
    others[sum(v for k, v in here.items() if not k.startswith('unaccounted.substitution'))] += 1
    total += x['findings']
    pairs.update((g['kind'], cause.get(i, 'none')) for i, g in enumerate(listed))
    equal.update('equal' if g['pre'] == g['post'] else 'different' for g in listed)
    n = collections.Counter()
    for w in x['not_waived']:
        n[(w['cause'], w['kind'])] += w['keys']
        kinds[(w['rule'], w['cause'], w['kind'])] += w['keys']
    qs = fresh.get(x['observer'], [])
    keys = sorted({s['keys'] for s in d.get('fresh_names') or [d.get('fresh_name') or {'keys': 0}]})
    held_by = []
    for q, c in ((q, c) for q in qs for c in ('n1', 'n2', 'n3', 'records')):
        if q[c]['state'] != 'holds':
            held_by.append('%s%s %s: %s, `%s` at %s:%s' % (
                '`%s`: ' % q['was'] if len(qs) > 1 else '', c, q[c]['state'], q[c].get('why'), q[c].get('name'), short(q[c].get('file') or '?'), q[c].get('line')))
    if qs and not held_by:
        held_by = ['all four conditions hold, but the rule decided %s keys: it takes a reader only when every '
                   'finding is a substitution; other reasons here: %s' % (keys[-1] or 'no', ', '.join(
                       '`%s`' % k for k in sorted(here) if not k.startswith('unaccounted.substitution')) or 'none')]
    for h in held_by or ['the shard has no fresh-name record']:
        why[h] += 1
    rows.append('| `%s` | %d | %s | %s |' % (
        short(x['main']).replace('src/clang/', ''), x['findings'],
        '; '.join('%s %d' % (k.replace('unaccounted.', ''), v) for k, v in here.most_common()),
        ', '.join('%d %s' % (v, k[1]) for k, v in n.items()) or '0'))
print('%d readers not accepted; %d findings. Of the %d listed (at most 64 a reader): %s.\n' % (
    len(held), total, sum(equal.values()), ', '.join('%d with %s pre and post hashes' % (v, k) for k, v in equal.items())))
if off:
    print('Counters and total differ (reader, counters, total): %s\n' % off)
print('Findings of a reason other than a substitution: %s.\n' % ', '.join(
    '%d in each of %d readers' % kv for kv in sorted(others.items())))
print('Why the rule for fresh names does not hold:\n')
for k, v in why.most_common():
    print('- %d readers: %s' % (v, k))
print('\n| Reason, all findings | Findings |\n|---|---:|')
for k, v in whole.most_common():
    print('| `%s` | %d |' % (k, v))
print('\n| Kind, listed findings only | Reason | Findings |\n|---|---|---:|')
for (k, c), v in pairs.most_common():
    print('| `%s` | `%s` | %d |' % (k, c, v))
print('\nNot waived: %s\n' % '; '.join('rule `%s`, reason `%s`: %d keys of the kind %s' % (k[0], k[1], v, k[2]) for k, v in kinds.most_common()))
print('| Reader | Findings | By reason | Keys not waived |\n|---|---:|---|---|')
print('\n'.join(rows))
