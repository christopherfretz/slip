import json,sys
q=json.load(open(sys.argv[1]+'/q')); print(q['stop_reason'],q['judge_rounds'])
def find(o,k):
    if isinstance(o,dict):
        for a,b in o.items():
            if a==k: yield b
            else: yield from find(b,k)
    elif isinstance(o,list):
        for b in o: yield from find(b,k)
for b in find(q,'blame'):
    if isinstance(b,list):
        for r in b:
            for x in r['refutations']:
                t=x['target']; t=(t['path'].rsplit('/',1)[-1],t['lo'],t['hi'],t.get('slot')) if isinstance(t,dict) else t[:8]
                e=x.get('evidence') or {}; print(r['verify_round']-2**63,x['blame'],t,e.get('message') or (e.get('kind'),))
