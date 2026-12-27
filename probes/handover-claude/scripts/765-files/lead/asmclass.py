import sys,re,difflib,collections,glob,ast
def norm(p,src):
    t=open(p,errors='replace').read().replace('$BUILD/755-scratch/cmpclos/image2/','$BUILD/corpus13gp/llvm/')
    if src: t=re.sub(r'\bllvm::','mason::',t.replace('4llvm','5mason'))
    return t.split('\n')
S=re.compile(r'\s*\.(string|ascii)\s+"(.*)"$')
def dl(s): return len(re.sub(r'\\([0-7]{1,3}|.)','x',s))
for s in sorted(glob.glob('*.source.s')):
    raw=open(s,errors='replace').read().split('\n'); a=norm(s,1); b=norm(s.replace('source.s','image.s'),0)
    # all changed strings, rename included: lengths before/after
    ra=[S.match(l) for l in raw]; rb=[S.match(l) for l in b]
    L=set(); 
    if len(raw)==len(b):
        for x,y in zip(ra,rb):
            if x and y and x[2]!=y[2]: L.add((dl(x[2]),dl(y[2])))
    c=collections.Counter(); odd=[]
    for op,i1,i2,j1,j2 in difflib.SequenceMatcher(None,a,b,autojunk=False).get_opcodes() if len(a)<100000 else []:
        if op=='equal': continue
        A,B=a[i1:i2],b[j1:j2]
        if len(A)!=len(B): c['shape']+=1; odd.append((A,B)); continue
        for x,y in zip(A,B):
            p,q=S.match(x),S.match(y)
            if p and q: c['string ::' if p[2]==q[2].replace('::mason::','mason::') else 'string other']+=1; 
            elif re.sub(r'\$\d+','$N',x)==re.sub(r'\$\d+','$N',y):
                n,m=[int(re.search(r'\$(\d+)',z)[1]) for z in (x,y)]
                k='length' if any((n-d,m-d) in L for d in(0,1)) else 'number'; c[k]+=1
                if k=='number': odd.append((x,y))
            else: c['other']+=1; odd.append((x,y))
            if p and q and p[2]!=q[2].replace('::mason::','mason::'): odd.append((x,y))
    print(s[5:-9],dict(c)); 
    for o in odd[:7]: print('    ',str(o)[:420])
