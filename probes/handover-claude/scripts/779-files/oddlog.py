import sys,io,contextlib
sys.argv=['cmplog.py']+sys.argv[1:]
o=io.StringIO()
with contextlib.redirect_stdout(o): exec(open('$BUILD/tokdef/cmplog.py').read())
import collections
print(o.getvalue().split('\n')[0]); c=collections.Counter()
for k,x,y in diff:
    if len(x)==len(y)==1:
        (s,n,p),(s2,n2,p2)=x[0],y[0]; t=(n2-n, s==s2, p==p2); c[t]+=1
        if t==(1,True,True): continue
    else: c['multi']+=1
    print(k[0][15:],k[2],k[3],x,'->',y)
print(c)
for k,x,y in diff:
    if len(x)>4:
        X,Y=(collections.Counter((s,p,n) for s,n,p in v) for v in (x,y)); print(k[0],k[2],'only before',list((X-Y).elements()),'only after',list((Y-X).elements()))
