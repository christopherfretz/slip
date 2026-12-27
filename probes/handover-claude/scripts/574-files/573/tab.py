#!/usr/bin/env python3
"""tab.py <run.py output>: one line per case."""
import re, sys
t=open(sys.argv[1]).read()
for b in re.split(r'(?m)^(?=== )',t):
    if not b.strip(): continue
    h=b.splitlines(); n=h[0].split()[1].rstrip(':'); stop=re.search(r'exit (\d) stop=(\S+) rounds=(\d)',h[0])
    if not stop: print(n, h[0]); continue
    sites=["+".join(x for x in re.sub(r"['{}]","",l.split('sites=')[1].split(' fold_error')[0]).replace(': ',':').split(', ') if 'spell_rejected:' not in x[:16] or x.startswith('spell_rejected:1')) for l in h if ' sites=' in l]
    pins=sum(' pin | ' in l for l in h); wd=[l.split('withdrawn: ')[1].replace(' round ','@').replace(' cause ',':') for l in h if 'withdrawn' in l]
    plus=[l.strip()[1:] for l in h if l.startswith('    +')]; img=[l.strip() for l in h if 'image:' in l]
    un='unrelated' in ' '.join(plus); el='elsewhere' in ' '.join(plus)
    v=img[0].split(';',1)[1].strip()[:28] if img else ' '.join(h[-1:])[:140]
    r='REJECT ' if img and 'REJECTS' in img[0] else ''
    print(f"{n:52} {stop.group(2):15} {' / '.join(s or '-' for s in sites):58} pins={pins} wd=[{', '.join(wd)}] unrelated={'moved' if un else 'NO'}{(' elsewhere='+('moved' if el else 'NO')) if '-two' in n else ''} | {r}{v}")
