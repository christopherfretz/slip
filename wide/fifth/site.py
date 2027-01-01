#!/usr/bin/env python3
"""One place of a file as each reader records it in the first round.

    site.py OUT ROOT SLIP FILE LINE

Per reader of the shards `map.1` whose claims or judge sites touch the line: the movement state, the
claim's stance, reason and notes, and the candidates with their texts.
"""
import collections
import glob
import json
import os
import re
import subprocess
import sys

out, root, slip, path, line = sys.argv[1:]
out, root, line = os.path.realpath(out), os.path.realpath(root), int(line)
path = os.path.join(root, path)
text = open(path, 'rb').read().split(b'\n')
lo = sum(len(x) + 1 for x in text[:line - 1])
hi = lo + len(text[line - 1])
units = {}
if os.path.exists(out + '/summary.json'):
    units = {u['observer']: u['main_path'].replace(root + '/', '') for u in json.load(open(out + '/summary.json')).get('units') or []}


def dump(f):
    return json.loads(subprocess.run([slip, 'dump', f], capture_output=True, env=dict(os.environ, SLIP_HARNESS='1')).stdout)


def walk(d, files, at=''):
    """Every object with lo/hi in the line whose file (an index or a path) is this one."""
    if isinstance(d, dict):
        files = d['files'] if isinstance(d.get('files'), list) else files
        if 'lo' in d and 'hi' in d and lo <= int(d['lo']) < hi:
            f = d.get('file', d.get('path'))
            f = files[f] if isinstance(f, int) and files and f < len(files) else f
            if path in json.dumps(f):
                yield at, d
        for k, v in d.items():
            hit = k == 'place' and any(True for _ in walk(v, files, ''))
            yield from [(at + ' (the report)', {**d, 'place': [v['lo'], v['hi']]})] if hit else walk(v, files, at + '/' + k)
    elif isinstance(d, list):
        for v in d:
            yield from walk(v, files, at)


same = collections.defaultdict(list)
for f in sorted(glob.glob(out + '/store/shards/*/map.1/*.shard')):
    raw = open(f, 'rb').read()
    if os.path.basename(path).encode() not in raw:
        continue
    d = dump(f)
    hits = [(a, {k: v for k, v in h.items() if k not in ('file', 'votes')}) for a, h in walk(d, None)]
    if hits:
        state = sorted(set(re.findall(r'm4\.rq\.movement\.(\w+)', json.dumps(d))))
        same[json.dumps([state, hits])].append(units.get(os.path.basename(f)[:-6], os.path.basename(f)[:12]))
for k, readers in sorted(same.items(), key=lambda x: -len(x[1])):
    state, hits = json.loads(k)
    print('\n%d readers, movement %s: %s\n' % (len(readers), ', '.join(state) or '-', ', '.join('`%s`' % r for r in sorted(readers)[:8])))
    for a, h in hits:
        print('- `%s`: `%s`' % (a, json.dumps(h)[:1500]))
