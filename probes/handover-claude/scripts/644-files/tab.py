import json,sys,collections
T=collections.defaultdict(dict); L=sys.argv[1:]
for lab in L:
    for l in open(f'$BUILD/644-scratch/pos-{lab}.jsonl'):
        r=json.loads(l); p,k,w=r['name'].split('|'); s=r['st'].split()[0]+('*' if r.get('pinned') else ''); 
        if s=='WRONG': s+=f"({r.get('post')}/{str(r.get('post_gcc'))[:9]})"
        T[p,k][lab,r['mode'],w,r['std'][3:]]=s; T[p,k]['gcc']=str(r['pre_gcc'])[:9]
for (p,k),v in T.items():
    o=[]
    for lab in L:
        for m in('ord','lad'):
            for w in('wrong','right'):
                x={v.get((lab,m,w,s)) for s in('17','20','23')}-{None}; o.append(f'{lab}/{m}/{w}='+'|'.join(sorted(x)))
    print(f'{p:14}{k:10} g++:{v["gcc"]:10}',' '.join(o))
