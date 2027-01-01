#!/usr/bin/env python3
"""What the map of a `slip rename --renames` run says of every place, over all readers.

    claims.py OUT SLIP ROOT NAMES WORKERS     writes OUT/claims.json and prints a table

A rename that is refused writes nothing, but each reader's map shard keeps the
claims: the bytes it would replace, and those that it cannot edit with the
reason. NAMES is the file of `rename` lines: line i of it is claim list i of a
shard. Everything is from `slip dump` of the shards.
"""
import collections
import concurrent.futures
import glob
import json
import subprocess
import sys

out, slip, root, names, workers = sys.argv[1:6]
lines = [x.split() for x in open(names) if x.startswith('rename ')]


def text(v):
    return v if isinstance(v, str) else bytes(v).decode() if isinstance(v, list) else str(v)


def one(shard):
    p = subprocess.run([slip, 'dump', shard], capture_output=True)
    if p.returncode:
        return shard, None, p.stderr.decode(errors='replace')[:300]
    d = json.loads(p.stdout)
    s, found = d['sections'], []
    sets = [s.get('edits')] + [x['edits'] for x in s.get('line_edits') or []]
    for i, e in enumerate(sets):
        if not e:
            continue
        files = [text(f['path']) for f in e['files']]
        for c in e['claims']:
            found.append((i, files[int(c['file'])], int(c['lo']), int(c['hi']), c['stance'], c['reason'],
                          int(c['tiers']), json.dumps(c['macro']) if c.get('macro') else '',
                          json.dumps(c['pieces'])))
    return shard, found, None


def main():
    shards = sorted(glob.glob(out + '/store/shards/*/map*/*.shard'))
    places, bad = collections.defaultdict(collections.Counter), []
    with concurrent.futures.ProcessPoolExecutor(int(workers)) as pool:
        for shard, found, err in pool.map(one, shards, chunksize=4):
            if found is None:
                bad.append((shard, err))
                continue
            for f in found:
                places[f[:4]][f[4:]] += 1
    rows = [[*k, [[*c, n] for c, n in v.items()]] for k, v in sorted(places.items())]
    json.dump(rows, open(out + '/claims.json', 'w'))
    print('%d shards, %d not read%s' % (len(shards), len(bad), ': ' + str(bad[0]) if bad else ''))
    count = collections.defaultdict(collections.Counter)
    for i, f, lo, hi, cs in rows:
        kinds = {(c[0], c[1]) for c in cs}
        count[i]['places'] += 1
        for k in kinds:
            count[i]['%s %s' % k] += 1
        if len({c[0] for c in cs}) > 1:
            count[i]['readers disagree'] += 1
    for i in sorted(count):
        print(lines[i][1], dict(count[i].most_common()))


main()
