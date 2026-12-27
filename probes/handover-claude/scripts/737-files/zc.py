import re
def rd(f):
  R={}
  for l in open('$BUILD/737-scratch/'+f):
    m=re.match(r'(\S+) (c\+\+\d+) (\S+) (\S+) (\S+) -> (\S+) \| (\S+) .*sha=(\w+)$',l.strip())
    if m: R[m[1],m[2],m[3]]=(m[5],m[6],m[7],m[8],'WRONG' in l)
    else: print('unparsed',l)
  return R
M,P=rd('zm.txt'),rd('zp.txt')
b=[k for k in P if k in M]; print('compared',len(b),'programs',len({k[0] for k in b}))
no='da39a3ee5e'
for mo in ('lad','ord'):
  k=[k for k in b if k[2]==mo]
  print(mo,len(k),'published on main',sum(M[x][3]!=no for x in k),'patch differs',[x for x in k if M[x][3]!=P[x][3]],'stop differs',[x for x in k if M[x][2]!=P[x][2]])
k=[k for k in b if k[2]=='eng']
for s in ('c++17','c++20','c++23'):
  q=[x for x in k if x[1]==s]
  lost=[x[0] for x in q if M[x][3]!=no and P[x][3]==no]; g=[x[0] for x in q if M[x][3]==no and P[x][3]!=no]
  print('eng',s,len(q),'lost',lost,'gained',len(g),'wrong',sorted(x[0] for x in q if P[x][4]),'of these gained',sum(x[0] in g for x in q if P[x][4]),'other patch',[x[0] for x in q if M[x][3]!=no and P[x][3]!=no and M[x][3]!=P[x][3]])
six=['r-hidroot-call','r-hidroot-ck','r-ownro','r-str','t-readers','t-rouse']
print({(n,s,m):P.get((n,s,m),('','','?'))[2] for n in six for s in ('c++17','c++20','c++23') for m in ('eng','lad')})
