"""reach.py <old report.json> <causes.json...> : readers a column would accept if every check that the older front end certifies were certified again.

COMPUTED FROM STORED ROWS, NOT RUN. <old report.json>: a run of the column `outcome` with the older front end over the same image. A check that stays
undecided counts against a reader only if it is undecided in both runs. See README for what makes the figure too high."""
import collections as C,json,sys
G=json.load(open(sys.argv[1]))['findings']['groups']; U={q['key']:q for q in G if 'row-unresolved' in (q.get('cause') or '')}
print('undecided checks of the older front end',len(U))
for f in sys.argv[2:]:
    R=json.load(open(f)); N={k:v for r in R for k,v in r['names'].items()}; T=C.Counter(); acc=changed=now=0
    for r in R:
        left={N.get(k,'no place, '+U[k]['file'].split('/')[-1]) for k in r['keys'] if k in U}; now+=not r['keys']; acc+=not left; changed+=not left and bool(r['other']); T.update(left)
    print('==',f,'readers',len(R),'without an undecided check as run',now,'| computed',acc,'(with a changed row of their own',changed,') held',len(R)-acc)
    for p,n in T.most_common(12): print('   ',n,p)
