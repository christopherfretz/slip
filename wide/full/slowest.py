#!/usr/bin/env python3
"""The units a phase waits for.

    slowest.py SLIP OUT            the units without a shard in the newest round, by name
    slowest.py SLIP OUT ROUND [N]  the N units with most CPU in a round that has ended
"""
import glob
import json
import os
import subprocess
import sys

slip, out = sys.argv[1:3]


def dump(path):
    return json.loads(subprocess.run([slip, 'dump', path], check=True, capture_output=True).stdout)['sections']


names = {}
for path in glob.glob(out + '/store/plans/*'):
    for o in dump(path)['observers']:
        names[o['id']] = o['main']['path'].split('/src/')[-1]
if len(sys.argv) > 3:
    for f in glob.glob(out + '/store/runs/*/map.%s.*.run' % sys.argv[3]):
        jobs = sorted(dump(f)['jobs'], key=lambda j: -int(j['cpu_ns']))
        total = sum(int(j['cpu_ns']) for j in jobs)
        for j in jobs[:int(sys.argv[4]) if len(sys.argv) > 4 else 10]:
            print('%7.0f s %5.1f %% %6d MiB  %-10s %s' % (int(j['cpu_ns']) / 1e9, 100 * int(j['cpu_ns']) / total,
                                                        int(j['peak_rss']) >> 20, j['end'], names[j['observer']]))
else:
    newest = max(glob.glob(out + '/store/shards/*/*'), key=os.path.getmtime)
    done = {e[:-6] for e in os.listdir(newest) if e.endswith('.shard')}
    print(os.path.basename(newest), len(done))
    print('\n'.join(sorted(n for i, n in names.items() if i not in done)))
