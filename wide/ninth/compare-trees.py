#!/usr/bin/env python3
"""compare-trees.py UNMOVED WORK_U MOVED WORK_M: what kiln++ built in the two trees, one beside the other.

Objects come from the calls that kiln-cxx.py logged, tests from run-tests.py's all.json. Places are written without the tree's path.
"""
import collections, json, os, re, sys

T = {'unmoved': (sys.argv[1], sys.argv[2]), 'moved': (sys.argv[3], sys.argv[4])}

def load(tree, work):
    tree, got = os.path.realpath(tree), {}
    short = lambda s: s.replace(tree + '/src/', '').replace(tree + '/', '')
    for l in open(work + '/calls.jsonl'):
        g = json.loads(l)
        if not g['out'] or g['out'] == '/dev/null': continue
        g['error'] = short(g.get('error', ''))
        g['command'] = short(' '.join(g.get('command', [])))
        got[os.path.relpath(os.path.join(g['dir'], g['out']), tree + '/build')] = g
    return got

def rows(title, head, body):
    body = list(body)
    print('\n### %s: %d\n' % (title, len(body)))
    if body:
        print('| ' + ' | '.join(head) + ' |\n' + '|---' * len(head) + '|')
        for b in body: print('| ' + ' | '.join(str(x).replace('|', '\\|').replace('\n', ' ')[:400] for x in b) + ' |')

R = {t: load(*w) for t, w in T.items()}
C = {t: {o: g for o, g in r.items() if g['src']} for t, r in R.items()}
L = {t: {o: g for o, g in r.items() if not g['src']} for t, r in R.items()}
print('| Tree | Objects built | Failed | Links built | Failed | CPU, min | Median object, s | Slowest object, s | Largest compile, MiB | From first to last compile, min |\n|' + '---|' * 10)
for t in T:
    c, l = C[t].values(), L[t].values()
    s = sorted(g['cpu'] for g in c)
    if not s: continue
    print('| %s | %d | %d | %d | %d | %.0f | %.1f | %.0f | %d | %.1f |' % (t, sum(g['rc'] == 0 for g in c), sum(g['rc'] != 0 for g in c),
          sum(g['rc'] == 0 for g in l), sum(g['rc'] != 0 for g in l), sum(s) / 60, s[len(s) // 2], s[-1], max(g['mib'] for g in c),
          (max(g['end'] for g in c) - min(g['end'] - g['s'] for g in c)) / 60))
for what, K in (('Objects', C), ('Links', L)):
    u, m = K['unmoved'], K['moved']
    bad = lambda k, o: o in k and k[o]['rc'] != 0
    rows(what + ' that build unmoved and not moved', ['Output', 'First error'], ((o, m[o]['error']) for o in sorted(m) if bad(m, o) and o in u and not bad(u, o)))
    rows(what + ' that build moved and not unmoved', ['Output', 'First error'], ((o, u[o]['error']) for o in sorted(u) if bad(u, o) and o in m and not bad(m, o)))
    both = [o for o in sorted(u) if bad(u, o) and bad(m, o)]
    rows(what + ' that fail in both', ['Output', 'First error, unmoved', 'First error, moved'], ((o, u[o]['error'], m[o]['error']) for o in both))
    rows(what + ' tried in one tree only', ['Output', 'Tree', 'Exit'], ((o, 'unmoved' if o in u else 'moved', (u.get(o) or m.get(o))['rc']) for o in sorted(set(u) ^ set(m))))
    if both:
        print('\nFirst errors of these by count, unmoved: ' + '; '.join('%d `%s`' % (n, e[:160]) for e, n in collections.Counter(re.sub(r'^\S+:\d+:\d+: ', '', u[o]['error']) for o in both).most_common(12)))
        with open(T['moved'][1] + '/commands-%s.txt' % what.lower(), 'w') as f:
            for o in both: f.write('%s\n%s\n%s\n\n' % (o, u[o]['error'], u[o]['command']))

J = {}
for t, (_, w) in T.items():
    p = w + '/ran/all.json'
    if os.path.exists(p):
        J[t] = {}
        for n, i, rc, ok, bad in json.load(open(p)):
            J[t].update({(n, x): 'passed' for x in ok}); J[t].update({(n, x): 'failed' for x in bad})
            if rc not in (0, None) and not bad: J[t][n, 'shard %d' % i] = 'ended with %s' % rc
if len(J) == 2:
    u, m = J['unmoved'], J['moved']
    print('\n## Tests\n')
    for t in J: print('- %s: %s' % (t, dict(collections.Counter(J[t].values()))))
    rows('Tests with another result', ['Program', 'Test', 'Unmoved', 'Moved'], ((*k, u.get(k, '-'), m.get(k, '-')) for k in sorted(set(u) | set(m)) if u.get(k) != m.get(k)))
    rows('Tests not passed in both', ['Program', 'Test', 'Result'], ((*k, u[k]) for k in sorted(u) if u[k] != 'passed' and u[k] == m.get(k)))
