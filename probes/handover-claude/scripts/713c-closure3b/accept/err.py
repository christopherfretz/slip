import re,json,collections,os
A='$BUILD/713c-accept/after/'; t=open(A+'rest.log',errors='replace').read()
bad=sorted(set(re.findall(r'make\[\d\]: \*\*\* \[[^\]]*?: ([^\]\s]+\.o)\] Error',t))); print('failed objects',len(bad)); 
d={x['output'] for x in json.load(open('$BUILD/755-scratch/db13gp-closure-all.json'))}
norm=[b for b in bad]; inrun=[b for b in norm if b in d]; print('of them commands the run read',len(inrun),inrun)
print('other',[re.sub(r'.*\.dir/','',b) for b in norm if b not in d])
P0=[l[4:].split('\t')[0].strip() for l in open('$BUILD/713c-scratch/r/713c-closure3b/final.patch',errors='replace') if l.startswith('+++ ')]
patched={p for p in P0}
E=re.findall(r'^(/[^\s:]+):(\d+):\d+: (?:fatal )?error: (.*)$',t,re.M); c=collections.Counter(f.replace(A+'image/','') for f,_,_ in E); print('error lines',len(E),'in patched files',sum(n for f,n in c.items() if f in patched),{f:n for f,n in c.items() if f in patched})
print(c.most_common(12)); print('other *** lines',sorted(set(re.findall(r'\*\*\* (?!\[)[^\n]*',t)))[:5], re.findall(r'\*\*\* \[[^\n]*',t)[-3:])
cur=None
for o in inrun:
    print('==',o)
