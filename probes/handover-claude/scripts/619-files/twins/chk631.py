import noacc
R={'lamauto':'lambda_deduced','lamvar':'lambda_variable','lambda':'lambda'}
P={}
for n,q in noacc.P.items():
    h,u,k=n.split('_',2)
    if h in R: P[f'{R[h]}_{u}_{k}']=q
    elif k=='inj_conv': P[n]=q
