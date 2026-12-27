import json,sys
sys.path.insert(0,'$NOTES/619-files')
def rd(l): 
    try: return {(r['name'],r['mode']):r for r in map(json.loads,open(f'$BUILD/606-scratch/p/{l}.jsonl'))}
    except FileNotFoundError: return {}
def acc(r):
    if r.get('gate'):
        g=r['gate'][-1]; return ('refused' if g['new'] or g['definite'] else 'ACCEPTED')
    s=r.get('sep'); return '-' if not isinstance(s,dict) else 'refused' if s['new'] else 'ACCEPTED'
for l in sys.argv[1:]:
    d=rd(l); c={}
    for (n,m),r in d.items(): c.setdefault((m,r['state'],acc(r)),[]).append(n)
    print('##',l,len(d))
    for k,v in sorted(c.items()): print('  ',*k,len(v),' '.join(v) if k[1]!='nothing' or k[2]=='ACCEPTED' else '')
