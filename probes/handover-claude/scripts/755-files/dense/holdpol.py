import hold
P={}
F={'==':'operator==','<<':'operator<<','swap':'swap','to_string':'to_string','begin/end':'begin end','brief,':'to_string'}
for n,v in hold.P.items():
    h=F[n.split()[0]]
    P[n+' STAY R B hook']=dict(v,policy=('R B '+h).split()); P[n+' STAY caller']=dict(v,policy=['user' if 'legacy' in n else 'f'])
    P[n+' STAY R']=dict(v,policy=['R'])
