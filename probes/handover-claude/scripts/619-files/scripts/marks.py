"""marks.py <sil file> <out prefix>: classify each silent entry of an unsatisfied check from the source text.
out: <prefix>.m1 = signatures whose silent entries are all later requirements of the failed requires-expression, or the type-constraint name after a failed operand;
     <prefix>.m2 = m1 and signatures whose entries are those or in a later atom of a conjunction."""
import sys,re,collections,bisect
T={}
def text(f):
    if f not in T:
        s=open(f,encoding='latin-1').read(); s=re.sub(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\\n])*"',lambda m:re.sub(r'[^\n]',' ',m[0]),s,flags=re.S); s=re.sub(r'^[ \t]*#(?:[^\n]*\\\n)*[^\n]*',lambda m:re.sub(r'[^\n]',' ',m[0]),s,flags=re.M); T[f]=s
    return T[f]
def close(s,i):
    o=s[i]; c={'(':')','{':'}','[':']'}[o]; d=0
    while True:
        if s[i]==o: d+=1
        elif s[i]==c:
            d-=1
            if not d: return i
        i+=1
def body(f,at):
    """(lo, hi) of the constraint: a concept's expression, or the requires-clause next to the declaration."""
    s=text(f); m=re.compile(r'\s*\w+\s*(?:\[\[.*?\]\]\s*)?=(?!=)').match(s,at)
    if m and re.search(r'\bconcept\s+$',s[max(0,at-200):at]):
        i=m.end()
        while s[i]!=';': i=close(s,i)+1 if s[i] in '({[' else i+1
        return m.end(),i
    return None
def split(s,lo,hi,seps):
    out=[]; i=b=lo
    while i<hi:
        if s[i] in '({[': i=close(s,i)+1; continue
        for p in seps:
            if s.startswith(p,i): out.append((b,i)); i+=len(p); b=i; break
        else: i+=1
    out.append((b,hi)); return [(a,b) for a,b in out if s[a:b].strip()]
def atoms(s,lo,hi):
    r=split(s,lo,hi,('&&','||'))
    if len(r)==1:
        a,b=r[0]; t=s[a:b]; i=a+len(t)-len(t.lstrip())
        if s[i]=='(' and close(s,i)==a+len(t.rstrip())-1: return atoms(s,i+1,close(s,i))
        return [(a,b)]
    return [x for a,b in r for x in atoms(s,a,b)]
def place(f,B,o):
    """(atom index, requirement index or None, part)"""
    s=text(f)
    if not B or not B[0]<=o<B[1]: return None
    for i,(a,b) in enumerate(atoms(s,*B)):
        if not a<=o<b: continue
        m=re.compile(r'\s*requires\s*(\()?').match(s,a)
        if not m: return i,None,'atom'
        j=m.end()
        if m[1]: j=close(s,m.end()-1)+1
        j=s.index('{',j); e=close(s,j)
        if o<j: return i,-1,'params'
        for k,(x,y) in enumerate(split(s,j+1,e,(';',))):
            if not x<=o<y: continue
            t=s[x:y]; h=x+len(t)-len(t.lstrip())
            if s[h]=='{':
                c=close(s,h)
                if o<c: return i,k,'expr'
                n=re.compile(r'\s*(?:noexcept)?\s*->\s*((?:\w+\s*::\s*)*\w+)').match(s,c+1)
                return i,k,'constraint' if n and n.start(1)<=o<n.end(1) else 'constraint-arg'
            return i,k,'nested' if re.match(r'requires\b',s[h:]) else 'type' if re.match(r'typename\b',s[h:]) else 'expr'
    return None
def pos(x): f,o=x.rsplit(':',1); return f,int(o)
def classify(sig):
    t,S,R,D=sig.rstrip('\n').split('\t'); tf,to=pos(t); B=body(tf,to); s=text(tf); name=re.match(r'\w+',s[to:]); name=name[0] if name else '?'
    sil=[(x.split(':')[0],int(x.split(':')[1]),x.split(':')[2]) for x in S[2:].split()]; rows=R[2:].split()
    if B is None: return name,'declaration',[('declaration',0)]
    fail=[place(*((pos(r[:-1])[0],B,pos(r[:-1])[1]))) for r in rows if r.endswith('!')]; fail=[p for p in fail if p]
    why='row'
    if not fail:
        bad=[re.match(r'\w+',text(pos(d.rsplit(':',1)[0])[0])[pos(d.rsplit(':',1)[0])[1]:])[0] for d in D[2:].split() if 'Unsatisfied' in d]
        c=[place(tf,B,int(m.start())) for n in bad for m in re.finditer(r'\b'+n+r'\b',s[B[0]:B[1]]) for m in [type('M',(),{'start':staticmethod(lambda q=m:q.start()+B[0])})]]
        rp={place(tf,B,pos(r)[1]) for r in rows if pos(r)[0]==tf}
        c=[p for p in c if p]; cr=[p for p in c if p in rp]; fail=sorted(cr or c,key=lambda p:(p[0],-2 if p[1] is None else p[1]))[:1]; why='below'
    key=lambda p:(p[0],-2 if p[1] is None else p[1]); sp=[place(f,B,o) if f==tf else None for f,o,_ in sil]
    if not fail:
        why='inferred'; good=[place(tf,B,pos(r)[1]) for r in rows if pos(r)[0]==tf]; good=[g for g in good if g]
        first=min((key(p) for p in sp if p),default=None)
        # the failure is the last place before the first silent entry that is wholly recorded
        prev=[g for g in good if first and key(g)<first]
        if prev: fail=[max(prev,key=key)]
        elif first and first>(0,0): fail=[(first[0],first[1]-1,'?')] if first[1]>0 else [(first[0]-1,None,'?')]
    if not fail: return name,'unknown',[('unknown',s[o:o+20]) for _,o,_ in sil]
    fa=min(fail,key=key); out=[]
    for p,(f,o,part) in zip(sp,sil):
        w=re.match(r'\w+|\W',s[o:]) ; w=w[0] if f==tf else f
        if not p: out.append(('elsewhere',w)); continue
        if p[0]>fa[0]: k='later atom'
        elif p[0]<fa[0]: k='earlier atom'
        elif fa[1] is None or p[1] is None: k='same atom'
        elif p[1]>fa[1]: k='later requirement'
        elif p[1]<fa[1]: k='earlier requirement'
        elif p[2]=='constraint' and fa[2]=='expr' and why=='row': k='constraint after failed operand'
        elif p[2]=='constraint-arg': k='argument of the constraint'
        else: k='same requirement'
        out.append((k,w))
    return name,why,out
if __name__=='__main__':
    L=sorted(set(open(sys.argv[1]))); C=collections.Counter(); m1=[];m2=[]
    G={'later requirement','constraint after failed operand'}
    for l in L:
        try: n,w,o=classify(l)
        except Exception as e: n,w,o='ERR',repr(e)[:80],[('ERR',l[:200])]
        ks={k for k,_ in o}; C[n,w,tuple(sorted(set(o)))]+=1
        if ks<=G: m1.append(l)
        if ks<=G|{'later atom'}: m2.append(l)
    open(sys.argv[2]+'.m1','w').writelines(m1); open(sys.argv[2]+'.m2','w').writelines(m2)
    print('signatures',len(L),'m1',len(m1),'m2',len(m2))
    for (n,w,o),c in sorted(C.items(),key=lambda x:str(x)): print(c,n,'|',w,'|',', '.join(f'{b} [{a}]' for a,b in o)[:260])
