import sys
def T(f): return {l.split('\t')[0]:l.rstrip('\n').split('\t')[2] for l in open(f'$BUILD/619-scratch/hdr/tab/{f}.tsv') if l[0]!='h' or not l.startswith('header')}
for L in('22','19'):
    for base,vs in(('j',('n4s',f'n4sm1-{L}',f'n4sm2-{L}')),('r2n',('r2s4',f'r2s4m1-{L}',f'r2s4m2-{L}'))):
        a=T(f'13-{L}-{base}')
        for v in vs:
            try: b=T(f'13-{L}-{v}')
            except OSError: continue
            if len(b)<len(a)-1: print('partial',v,len(b)); continue
            d=[h for h in a if h in b and a[h]!='refused' and b[h]=='refused']; o=[h for h in a if h in b and a[h]=='strict'!=b[h]]; g=[h for h in a if h in b and a[h]=='refused'!=b[h]]
            print(L,base,'->',v,'newly refused',len(d),d[:12],'strict lost',len(o),o,'gained',g)
