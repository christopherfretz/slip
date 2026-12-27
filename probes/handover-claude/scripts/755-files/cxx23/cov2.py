# cov2.py <run dir> <details.json>: coverage of the equal-rows readers of the LAST judgment named in out.log, by name
import re,json,sys,collections as C
L=[re.match(r'equal rows accepted, round (\d+): (\S+?): ',l) for l in open(sys.argv[1]+'/out.log',errors='replace')]; L=[m for m in L if m]; last=max(int(m[1]) for m in L); S={m[2] for m in L if int(m[1])==last}
U=C.defaultdict(list)
for r in json.load(open(sys.argv[2]))['rows']: U[r['file']].append(r)
cls=lambda p:'REFUSED' if not U[p] or any(r['verdict']!='equal' for r in U[p]) else 'covered' if any(r['info'].get('naming_moved') for r in U[p]) else 'NOT COVERED'
c=C.defaultdict(list); [c[cls(p)].append(p.split('/src/')[-1]) for p in S]; print('judgment',last,'readers',len(S),{k:len(v) for k,v in c.items()}); print('REFUSED',sorted(c['REFUSED'])); print('NOT COVERED',sorted(c['NOT COVERED']))
o=[p for p in U if p not in S and not p.endswith('.S')]; print('others',len(o),C.Counter(map(cls,o)),[p.split('/')[-1] for p in o if cls(p)!='covered'])
