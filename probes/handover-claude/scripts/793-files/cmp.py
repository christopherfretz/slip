def rd(p):
    t={}
    try: ls=open(p)
    except OSError: return t
    for l in ls:
        w=l.split()
        if len(w)>3 and w[1]=='c++23': t[(w[0],w[2])]=w[3]+(' W!' if 'WRONG' in l else '')
    return t
for f in('c2','c3','c5','c6'):
    m=rd(f'$BUILD/793-scratch/run13-none-{f}.txt'); a=rd(f'$BUILD/793-scratch/run10-A-{f}.txt'); F=rd(f'$BUILD/793-scratch/run10-F-{f}.txt')
    print('##',f,len(m),len(a),len(F))
    for k in m:
        v=(m[k],a.get(k,'-'),F.get(k,'-'))
        if len({x=='refusal_free' for x in v if x!='-'})>1 or any('W!' in x for x in v): print('  ',*k,*v)
