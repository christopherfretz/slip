import hold
from holdpol import F
P={}
for n,v in hold.P.items():
    h=F[n.split()[0]]
    P[n+' STAY hook']=dict(v,policy=h.split()); P[n+' STAY R hook']=dict(v,policy=['R']+h.split())
