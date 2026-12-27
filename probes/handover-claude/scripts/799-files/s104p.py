# functions that hold a text with "clang::" in the pass-free compile, and those whose symbol has parameters with a template argument list
import json,re,shlex,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
D=json.load(open('$BUILD/f7/c2/s104.json'))
def one(x):
    a=shlex.split(x['command']); i=a.index('-o'); del a[i:i+2]; a[a.index('-c')]='-S'
    p=subprocess.run(a+['-Xclang','-disable-llvm-passes','-w','-o','-'],cwd=x['directory'],capture_output=True,text=True,errors='replace')
    if p.returncode: return x['file'].split('/')[-1],None
    txt=set(); lab=None; fn=None; use=collections.defaultdict(set)
    for l in p.stdout.split('\n'):
        m=re.match(r'([\w$.]+):',l)
        if m: lab=m[1]
        m2=re.match(r'\s*\.type\s+([\w$.]+),@function',l)
        if m2: fn=m2[1]
        if re.match(r'\s*\.(asciz|ascii|string)',l) and 'clang::' in l: txt.add((lab,l.strip()[:120]))
        elif fn:
            for s in re.findall(r'\.L[\w$.]+',l): use[s].add(fn)
    r=collections.defaultdict(list)
    for s,t in txt:
        for f in use.get(s,()): r[f].append(t)
    names=sorted(r); d=subprocess.run(['c++filt'],input='\n'.join(names)+'\n',capture_output=True,text=True).stdout.split('\n') if names else []
    return x['file'].split('/')[-1],[(n,k,r[n]) for n,k in zip(names,d)]
with ThreadPoolExecutor(8) as ex: R=list(ex.map(one,D))
json.dump(R,open('$BUILD/799t-scratch/s104/p.json','w'))
allf=[(f,)+t for f,r in R for t in (r or [])]; print('files failed',[f for f,r in R if r is None],'files with such a function',sum(bool(r) for _,r in R),'functions',len(allf),'texts',sum(len(t[3]) for t in allf))
def params(k):
    d=0
    for i,c in enumerate(k):
        if c in '<': d+=1
        elif c=='>' and k[i-1]!='-': d-=1
        elif c=='(' and d==0 and not k[i:].startswith('(anonymous'): return k[i:]
    return ''
hit=[t for t in allf if '<' in params(t[2])]; print('with a template argument list among the parameters',len(hit)); [print('  ',f,k[:200],'|',x[0]) for f,n,k,x in hit[:15]]
pf=[t for t in allf if all(('(' in x and '::' in x and ('[with' in x or '[T' in x or re.search(r'\) ?(const)?"$|\)\\\\000"',x))) for x in t[3])]; print('only function signatures',len(pf)); print(collections.Counter(x.split('"')[1][:70] for t in allf for x in t[3]).most_common(12))
