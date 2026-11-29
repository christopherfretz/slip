import re,sys,glob
files=sys.argv[1:]
fns={}  # name -> list of (file, body)
for f in files:
    src=open(f).read()
    # crude: find 'fn name' and brace-match body
    for m in re.finditer(r'\bfn\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*(<[^>{]*>)?\s*\(', src):
        name=m.group(1)
        i=src.find('{', m.end())
        semi=src.find(';', m.end())
        if i<0 or (semi>=0 and semi<i and '->' not in src[m.end():semi] and False): continue
        depth=0;j=i
        while j<len(src):
            c=src[j]
            if c=='{':depth+=1
            elif c=='}':
                depth-=1
                if depth==0:break
            j+=1
        fns.setdefault(name,[]).append((f,src[i:j]))
names=set(fns)-set(__import__("os").environ.get("ZZ_DROP","").split(","))
graph={}
for n,bodies in fns.items():
    calls=set()
    for f,b in bodies:
        for m in re.finditer(r'\b([a-zA-Z_][a-zA-Z0-9_]*)\s*(::<[^>]*>)?\s*\(', b):
            c=m.group(1)
            if c in names: calls.add(c)
    graph[n]=calls
# find SCCs (Tarjan)
idx={};low={};st=[];on=set();out=[];counter=[0]
sys.setrecursionlimit(100000)
def sc(v):
    idx[v]=low[v]=counter[0];counter[0]+=1;st.append(v);on.add(v)
    for w in graph[v]:
        if w not in idx: sc(w);low[v]=min(low[v],low[w])
        elif w in on: low[v]=min(low[v],idx[w])
    if low[v]==idx[v]:
        comp=[]
        while True:
            w=st.pop();on.discard(w);comp.append(w)
            if w==v:break
        if len(comp)>1 or v in graph[v]: out.append(comp)
for v in graph:
    if v not in idx: sc(v)
for c in out: print(sorted(c))
