#!/usr/bin/env python3
"""tab.py <run.py output>: one line per case."""
import re, sys
t=open(sys.argv[1]).read()
for b in re.split(r'(?m)^(?=== )',t):
    if not b.strip(): continue
    h=b.splitlines(); n=h[0].split()[1].rstrip(':'); stop=re.search(r'before=(.*?) migrate exit (\d) stop=(\S+) rounds=(\d+)',h[0])
    if not stop: print(n, h[0]); continue
    if stop[1][:1] not in '0123456789': print(n, stop[1]); continue
    fe=[l.split('fold_error=')[1][:200] for l in h if 'fold_error=' in l and 'fold_error=None' not in l]
    wd=[l.split('withdrawn: ')[1].replace(' round ','@').replace(' cause ',':') for l in h if 'withdrawn' in l]
    img=' '.join(l.strip()[7:] for l in h if 'image:' in l); both=[l.strip()[24:] for l in h if 'BOTH-' in l]
    d=''.join(' ['+l.strip()+']' for l in h if re.match(r'    [+]',l))
    print(f"{n:40} was={stop[1]} exit={stop[2]} {stop[3]} r={stop[4]} {'FOLD '+fe[-1] if fe else ''} wd={wd} | {img[:150]}{' SPLIT '+str(both) if both else ''}\n        {d[:600]}")
