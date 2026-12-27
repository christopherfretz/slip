import re,sys
def load(p):
    d={};k=None
    for l in open(p):
        m=re.match(r'(\S+) (c\+\+\d+) (\w+): (.*)',l)
        if m: k=m.group(1)+' '+m.group(2)+' '+m.group(3); d[k]=[re.sub(r' (pins|frozen) \[.*?\](?= |$)','',m.group(4)),[]]; d[k].append(m.group(4))
        elif k: d[k][1].append(l.strip()[:160])
    return d
n=e=0
for s in ('20','23'):
    a,b=[load(f'$BUILD/625-scratch/all-slip-{x}-{s}.log') for x in sys.argv[1:3]]
    for k in a:
        if k not in b: continue
        n+=1
        if a[k][0]==b[k][0] and a[k][1]==b[k][1]: e+=1; continue
        if s=='23' and '-q' not in sys.argv: 
            k2=k.replace('c++23','c++20')
        print(k); print('   B',a[k][2][:230]); print('   N',b[k][2][:230])
print(n,'compared',e,'equal')
