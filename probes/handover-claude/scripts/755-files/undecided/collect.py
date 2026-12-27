# collect.py <store> <round offset> <slip> <out.jsonl>: per reader of one judgment, each undecided finding: key, declaring file:line, name, node, causes (what), equal in both images
import json,glob,subprocess,sys
from concurrent.futures import ThreadPoolExecutor
S,n,B,O=sys.argv[1:5]; fs=sorted(glob.glob(f'{S}/shards/*/verify.{2**63+int(n)}/*.shard'))
def one(p):
    s=json.loads(subprocess.run(['nice','-n','5',B,'dump',p],capture_output=True).stdout)['sections']; v=s.get('verdict') or {}; R=[]; o=0
    for f in v.get('findings') or []:
        if 'ndeterminate' not in f['kind']: o+=1; continue
        w=f.get('where') or {}; q=w.get('post') or {}; 
        if not q.get('what'): q=w.get('pre') or {}
        R.append([f['key'],q.get('file',''),q.get('line',0),f['name'],q.get('node',''),q.get('what',''),f['pre']==f['post'],f['kind']])
    m=[i['path'] for i in s['inputs'] if i['path'].endswith(('.cpp','.c','.cc'))]; b=s.get('by_outcome') or {}
    return dict(reader=s['header']['observer'],main=m[-1] if m else '',kind=v.get('kind'),total=v.get('total',0),other=o,equal_rows=any(w['cause'].startswith('equal-rows') for w in b.get('waived') or []),by_outcome=bool(b),not_waived=(s.get('causes') or {}).get('not_waived'),rows=R)
with ThreadPoolExecutor(6) as e, open(O,'w') as f:
    for r in e.map(one,fs): f.write(json.dumps(r)+'\n')
print('DONE',len(fs))
