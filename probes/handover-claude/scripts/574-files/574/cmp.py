#!/usr/bin/env python3
"""cmp.py <log>...: per case, one block with each log's outcome (paths and long ids removed)."""
import re, subprocess, sys
def rd(f):
    d = {}; k = None
    for l in subprocess.run(['python3', 'tab.py', f], capture_output=True, text=True).stdout.splitlines():
        if l[:1] != ' ' and l: k = l.split()[0]; d[k] = re.sub(r'\s+', ' ', l.strip())[len(k) + 1:]
        elif k: d[k] += ' ' + l.strip()
    d = {k: re.sub(r'fold: content_key_split.*?(wd=)', r'\1', v) for k, v in d.items()}
    uv = {}
    for b in re.split(r'(?m)^(?=== )', open(f).read()):
        if b.strip():
            m = re.findall(r'gate: .*?rejected=(\d+) unverified=(\d+)', b); uv[b.split()[1].rstrip(':')] = m[-1] if m else None
    return {k: f"(rej,unv)={uv.get(k)} " + v for k, v in d.items()}
L = [(f, rd(f)) for f in sys.argv[1:]]
for k in sorted(set().union(*(d for _, d in L))):
    print('##', k)
    for f, d in L: print(f"  {f[:-4]:11}", d.get(k, '-')[:330])
