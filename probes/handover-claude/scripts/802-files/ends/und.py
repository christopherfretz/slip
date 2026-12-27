# und.py <summary main> <summary port>: per reader, the undecided rows of its survey digest, before and after; readers without any = upper bound of "decided by the records alone"
import json,sys,os
A,B=[{u['main_path'].replace('/t-port/','/t-main/').replace('/c-port/','/c-main/'):u for u in json.load(open(p))['units']} for p in sys.argv[1:3]]
t=[0]*4; diff=[]
for k in sorted(set(A)|set(B)):
    a,b=A.get(k),B.get(k); f=lambda u:None if not u or u['round0_status']!='ok' else sum(u['survey_digest_indeterminate'].values())
    x,y=f(a),f(b); t[0]+=x==0; t[1]+=y==0; t[2]+=x or 0; t[3]+=y or 0
    if (x==0)!=(y==0) or (x is None)!=(y is None): diff.append((k,x,y))
    if '-v' in sys.argv: print(k.split('/src/')[-1],a and a['round0_status'],b and b['round0_status'],a and a['survey_digest_indeterminate'],b and b['survey_digest_indeterminate'])
print('readers',len(A),len(B),'without an undecided row',t[0],'->',t[1],'undecided rows',t[2],'->',t[3]); print('readers that change side',diff[:40])
