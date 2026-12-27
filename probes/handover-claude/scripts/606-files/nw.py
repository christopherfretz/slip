import json,collections,sys,glob
def nw(p):
    r=json.load(open(p)); return [(w['rule'],w['cause'],w['kind'],w['keys']) for w in r.get('not_waived',[])]
if __name__=='__main__':
    for s in sys.argv[1:]:
        c=collections.defaultdict(list); n=0
        for p in sorted(glob.glob(f'p/{s}/hdr-*/rep.json')):
            x=nw(p); n+=1; h=p.split('/')[-2][4:-4]
            for r,ca,k,_ in x: c[(r,ca,k)].append(h)
            if not x: c['accepted or no change'].append(h)
        print('###',s,n)
        for k,v in sorted(c.items(),key=lambda q:-len(q[1])): print(len(v),k,' '.join(v[:9]))
