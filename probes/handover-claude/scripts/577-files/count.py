#!/usr/bin/env python3
"""count.py <log>...: joins the D577 logs of the WP-577 throwaway build. Declarations come from
every log, movers from the last one (give the log of the fixed run first, the D577_OFF one last)."""
import re, sys, collections
ties={}; movers={}
for path in sys.argv[1:]:
  movers={}
  for line in open(path, errors='replace'):
    line=re.sub(r'(Some\()?\[([0-9, ]+)\]\)?', lambda m: bytes(map(int, m[2].split(', '))).decode(errors='replace'), line)
    p=line.rstrip('\n').split(' ')
    if p[0]=='mover': movers[p[2]]=p[1]
    elif p[0]=='spec': ties[p[2]]=('spec '+p[1],p[3],line.strip())
    elif p[0]=='block': ties[p[2]]=('block '+p[1],p[3],line.strip())
print('movers', len(movers), 'not named by a final write', sum(v=='unwritten' for v in movers.values()))
t=collections.Counter()
for k,(kind,_,_) in ties.items(): t[kind,movers.get(k,'stays')]+=1
for (kind,m),n in sorted(t.items()): print(f'{kind:24} {m:10} {n}')
for k,(kind,w,line) in sorted(ties.items(), key=lambda x:x[1]): print(movers.get(k,'stays'), 'owner:'+movers.get(w,'stays'), line)
for k,v in movers.items():
    if v=='unwritten' and k not in ties: print('unwritten, not tied', k)
