# the smallest set that must stay, found with a policy
import a,b0
P={}
for n,sets in {'B1 built-in |':['E','f','E f'],'B2 range-for':['R','R B','R begin end','R B begin end','B begin end'],'B3 range-for, no conversion differs, in a template':['R','begin end','R begin end']}.items():
    for x in sets: P[n[:12]+' stay '+x]=dict(b0.P[n],policy=x.split())
