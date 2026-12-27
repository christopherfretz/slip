import sys,collections
for f in sys.argv[1:]:
    c=collections.Counter(); lost=collections.defaultdict(set)
    for l in open(f):
        w=l.split()
        if 'NB' in w: c['NB']+=1; continue
        tag,k=w[0].split('_',1); m='nothing' if w[5]=='-' else 'right' if w[5]==w[3] else 'WRONG'; u='kept' if w[7]=='7' else 'lost'
        c[tag,m,'unrelated '+u]+=1
        if tag=='fail' and m!='right': lost[k].add(w[1])
    print(f,dict(c)); print('  right not published:',{k:sorted(v) for k,v in lost.items()} if len(lost)<30 else len(lost))
