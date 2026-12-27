import json,sys
v=json.load(open(sys.argv[1])); s=json.load(open('$BUILD/job76/real/w-C4/s.json'))
ids={u['observer']:u['main_path'].split('/')[-1] for u in s['units'] if u['main_path'].endswith('.c')}
print(json.dumps(v.get('observers')),v['verdict'])
print({k:(x if not isinstance(x,(list,dict)) else type(x).__name__+str(len(x))) for k,x in v['ownership'].items()}, {k:(type(x).__name__+str(len(x)) if isinstance(x,(list,dict)) else x) for k,x in v['findings'].items()})
def walk(p,x):
    if isinstance(x,dict):
        h=[y for y in x.values() if isinstance(y,str) and y in ids]
        if h: print(p,ids[h[0]],json.dumps(x)[:1500])
        for k,y in x.items(): walk(p+'.'+k,y)
    elif isinstance(x,list):
        for y in x: walk(p+'[]',y)
    elif isinstance(x,str) and x in ids and p.endswith(']'): print(p,'=',ids[x])
walk('',v)
