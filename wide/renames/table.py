#!/usr/bin/env python3
"""The table of the report, from the figures.json of each run (figures.py).

    table.py RUNS_DIR NAME...     the summary figures of the first line go to standard error
"""
import json
import sys

runs, names = sys.argv[1], sys.argv[2:]
f = {n: json.load(open('%s/%s/figures.json' % (runs, n))) for n in names}
gib = lambda m: '%.2f' % (m / 1024)
print('| Rename | Exit, state | Places / files | Wall min | CPU min | Map s | Verify s | Top process GiB | Worker GiB '
      '| All GiB | Unchanged | Fresh-name rule | By outcome | NOT accepted | Unjudged, written | Left |')
print('|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|')
for n, x in f.items():
    d = x.get('decided', {})
    print('| `%s` | %s, `%s` | %s / %s | %.1f | %.0f | %.0f | %.0f | %s | %s | %s | %s | %s | %s | %s | %s | %s |' % (
        n, x['exit'], x['state'], x['places'], x['files'], x['wall_s'] / 60, x['cpu_s'] / 60, x['map_s'] or 0,
        x['verify_s'] or 0, gib(x['top_peak_mib']), gib(x['worker_peak_mib']), gib(x['all_peak_mib']),
        x.get('unchanged'), d.get('fresh_name', 0), d.get('outcome', 0), x.get('not_accepted'), x['written_unjudged'], x['left']))
v = list(f.values())
print('wall %.1f to %.1f min; top %s GiB; all %s GiB; not accepted %d in %d renames' % (
    min(x['wall_s'] for x in v) / 60, max(x['wall_s'] for x in v) / 60, gib(max(x['top_peak_mib'] for x in v)),
    gib(max(x['all_peak_mib'] for x in v)), sum(x.get('not_accepted') or 0 for x in v),
    sum(bool(x.get('not_accepted')) for x in v)), file=sys.stderr)
