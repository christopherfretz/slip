#!/usr/bin/env python3
"""Stayer root attribution from a kept run's explain/stay-explain.<round>[.gz].

Each stay-explain row names the stayer, its rule, and `via=<depth>:<parent>=<hash>`.
Following `via` to depth 0 gives one root per stayer (single parent per row, so a
count is the stayers that ONE root holds; another support may hold some of them too:
read counts as upper bounds of what removing the root frees).

Usage: stay_roots.py <explain-dir> <round> [--rule <rule>] [--top N]
"""
import collections, gzip, os, re, sys

def load(path):
    if os.path.exists(path + '.gz'):
        path += '.gz'
    op = gzip.open if path.endswith('.gz') else open
    ent, names, at = {}, {}, {}
    for line in op(path, 'rt'):
        p = line.rstrip('\n').split('\t')
        if p[0] == 'adl_reach_lost':
            continue
        rule = p[0] + ':' + p[1].split('[')[0]
        name, h = p[2], p[3]
        via = [x for x in p if x.startswith('via=')][0][4:]
        depth, _, par = via.partition(':')
        ph = par.rsplit('=', 1)[1] if '=' in par else None
        if ph:
            names.setdefault(ph, par.rsplit('=', 1)[0])
        if name:
            names[h] = name
        a = [x for x in p if x.startswith('at=')]
        at[h] = a[0][3:] if a else ''
        ent[h] = (rule, int(depth), ph)
    return ent, names, at

def root(ent, h):
    r, n = h, 0
    while True:
        _, d, ph = ent[r]
        if d == 0 or ph is None or ph not in ent or n > 500:
            return r
        r, n = ph, n + 1

def main():
    a = sys.argv[1:]
    exp, rnd = a[0], a[1]
    want = a[a.index('--rule') + 1] if '--rule' in a else None
    top = int(a[a.index('--top') + 1]) if '--top' in a else 25
    ent, names, at = load(f'{exp}/stay-explain.{rnd}')
    held = collections.Counter(root(ent, h) for h in ent)
    by_rule = collections.Counter()
    for r, v in held.items():
        by_rule[ent[r][0]] += v
    print('stay seeds', len(ent))
    print('by own rule:', dict(collections.Counter(v[0] for v in ent.values()).most_common()))
    print('by root rule:')
    for k, v in by_rule.most_common():
        print(f'  {v:5d} {k}')
    print('top roots:')
    shown = 0
    for r, v in held.most_common():
        if want and ent[r][0] != want:
            continue
        loc = re.sub(r'^\$CORPUS/llvm/src/llvm/', '', at[r])
        print(f'  {v:5d} {ent[r][0]} {names.get(r, r[:12])[:100]} at={loc}')
        shown += 1
        if shown >= top:
            break

main()
