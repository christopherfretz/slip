import json,sys
for t in sys.argv[1:]:
    j=json.load(open(f'marks-{t}/o.json')); c=j['census']
    print(t,open(f'marks-{t}/rc').read().strip(),{k:c[k] for k in('observers','ok','unparsed','not_ok','indeterminate_observers')},[(x['name'],x['keys'],x['observers']) for x in c['cause_texts']],[(x['cause'],x['keys'],x['observers']) for x in c['causes']],'stderr',repr(open(f'marks-{t}/err').read()[:300]))
