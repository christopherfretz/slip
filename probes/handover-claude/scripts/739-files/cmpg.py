import sys,collections
D=collections.defaultdict(dict)
for l in open(sys.argv[1]):
    p=l.split(' ',4)
    if len(p)<5: continue
    n,std,m,b,r=p; v,f,stop,fr,rc=[x.strip() for x in r.split(' | ')][:5] if r.count(' | ')>=4 else (r.strip(),'','','','')
    D[(n,std)][(m,b)]=(v,('M' if fr.startswith('MOVES') else 's' if fr.startswith('stays') else '-'),stop[:60],fr)
for (n,std),d in D.items():
    row=[]
    for b in sorted({b for _,b in d}):
        ms=[d.get((m,b),('?',)*4) for m in ('eng','lad','ord')]
        row.append(b+' '+''.join(x[1] for x in ms)+' '+('|'.join(dict.fromkeys(x[0] for x in ms)))+' '+'|'.join(dict.fromkeys(x[2] for x in ms if x[2]!='refusal_free')))
    ch='*' if row[0].split(' ',1)[1]!=row[-1].split(' ',1)[1] else ' '
    print(ch,n,std,' || '.join(row), '' if ch==' ' else d.get(('eng','fold'),('','','',''))[3][5:90])
