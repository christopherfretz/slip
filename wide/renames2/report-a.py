#!/usr/bin/env python3
"""Writes the part of REPORT.md about run A: report-a.py OUT NAMES ROOT SLIP_SHA FRONT_SHA (OUT/figures.json and claims.json exist)."""
import json
import os
import re
import subprocess
import sys

out, names, root, slip, front = sys.argv[1:6]
here = os.path.dirname(os.path.abspath(__file__))
f = json.load(open(out + '/figures.json'))
rows = subprocess.check_output([sys.executable, '-I', here + '/names.py', out, names, root, '--sites', here + '/refused-sites.tsv'], text=True)
said = open(out + '/rename.out').read()
gib = lambda m: '%.2f' % (m / 1024)
print('''## Run A: all ten names in one run

`rename.sh ROOT OUT SLIP @ten.renames - -`: all of clang owned, `--free-in llvm`, `--write --candidate-patch`, a new plan, a new store, no `-j`.
Tool `%s`, front end `%s`. All figures are of this one run; a parse of the whole stand-in ran on the same CPUs at the same time, so its wall time is
longer than it would be alone.

| | Run A, ten names | First report, two names in one run |
|---|---:|---:|
| Exit, state | %d, `%s` | 1, `not_verified` |
| Wall min | %.1f | 27.5 |
| CPU min | %.0f | 1336 |
| Map s | %.0f | 368 |
| Verify s | not reached | 1272 |
| Top process GiB | %s | 0.04 |
| All processes GiB | %s | 51.01 |
| Places written | 0 | 62 |

The tool refused the edits after the map, before any reader was judged, and wrote neither the tree nor a candidate patch. In its words (without the %d
`refusal` lines: 83 `site_refused` places are in `refused-sites.tsv`, beside 8 places that some reader could not resolve; the 3 `divergent` ones are below):

```text
%s
```
''' % (slip, front, f['exit'], f['state'], f['wall_s'] / 60, f['cpu_s'] / 60, f['map_s'], gib(f['top_peak_mib']), gib(f['all_peak_mib']),
       len(re.findall('^refusal ', said, re.M)),
       '\n'.join(x for x in said.splitlines() if re.match(r'(map:|state|edit |kept|refused|the edits|rename )', x))))
print(rows)
