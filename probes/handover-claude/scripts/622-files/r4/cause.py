import json,re,sys
t=sys.argv[1]; std=sys.argv[2]
for n in 'const-dest const-global body-dest body-global ro-use-dest ro-use-global adl-dest adl-global var-dest var-global body-other body-dest-nested body-late-dest body-late-global adl-owned-global const-old-only body-old-only adl-old-only body-nested'.split():
    for m in('judged','ladders'):
        s=json.load(open(f'$BUILD/622-scratch/p-{t}/{n}-{std}-{m}/s.json')); r=json.dumps(s['rounds'][-1])
        ev=set(re.findall(r'"node": "(\w+)", "what": "([^"]+)"',r)); print(n,m,s['stop_reason'],s['judge_unattributed'],sorted(ev)[:6])
