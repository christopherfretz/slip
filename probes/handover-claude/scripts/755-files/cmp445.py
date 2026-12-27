import re,collections
def rd(f,b):
  W={};S={}
  for l in open('$BUILD/755-scratch/'+f+'.txt'):
    m=re.match(r'(\S+) (\S+) (\S+) (\S+) (\S+) -> (\S+) \|',l)
    if m and m[4]==b: S[m[1],m[3]]=(m[5],m[6]); 
    if m and m[4]==b and m[6]!='-/-' and m[5]!=m[6]: W[m[1],m[3]]=m[6]
  return W,S
W4,S4=rd('w445','p445'); 
for f in('d5','d6'):
  W,S=rd(f,'main'); 
  same=[k for k in W if k in W4]; held=[k for k in W if k in S4 and k not in W4]; miss=[k for k in W if k not in S4]
  print(f,'wrong on main',len(W),'also #445',len(same),'#445 withholds',len(held),held[:4],'not run',len(miss),miss[:4]); print('  #445 only wrong',len([k for k in W4 if k in S and k not in W]))
print(collections.Counter(re.sub(r'dt-(\w+-\w+-ptr)-(\w+)/.*',r'\1 \2',k[0])+' '+k[1] for k in W4))
