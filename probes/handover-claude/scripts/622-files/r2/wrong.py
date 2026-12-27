exec(open('$BUILD/622-scratch/cmpb.py').read().split("G=collections")[0])
import collections
print('B wrong', sorted({k[0] for k,d in b.items() if d['state']=='WRONG'}), 'new wrong', [k for k,d in b.items() if d['state']=='WRONG' and a[k]['state']!='WRONG'])
print(collections.Counter((k[2],a[k]['state'],d['state']) for k,d in b.items()))
print('not verified', [k for k,d in b.items() if d['state']=='same' and d['verdict']!='verified' and k[2]!='ordinary'])
