# every name of another spelling: is it the source name with the root replaced, but for entities that stay in clang?
import re,sys,collections,subprocess
for m in sys.argv[1:]:
    P=re.findall(r'^SPELL (\S+) -> (\S+) \|',open(m+'.out').read(),re.M); ns=[x for p in P for x in p]
    d=subprocess.run(['/usr/lib/llvm-19/bin/llvm-cxxfilt'],input='\n'.join(ns)+'\n',capture_output=True,text=True).stdout.split('\n'); stay=collections.Counter(); bad=[]
    for i in range(0,2*len(P),2):
        s,t=d[i],d[i+1]; keep=set(re.findall(r'\bclang::(\w+)',t)); stay.update(keep)
        if re.sub(r'\bclang::(\w+)',lambda k:k[0] if k[1] in keep else 'llvm::'+k[1],s)!=t: bad.append((s,t))
    print(m,'names',len(P),'cut',sum(len(x)>=300 for x in ns),'stay in clang::',dict(stay),'not explained',len(bad),bad[:6])
