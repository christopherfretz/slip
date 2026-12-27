# item delta: declarations of namespaces (then of classes, then single lines), removed from the end backwards in growing runs
import re,sys,time,concurrent.futures as cf
sys.argv=[sys.argv[0]]+sys.argv[1:]
from red import ok
src,out=sys.argv[1:3]; T=open(src,errors='replace').read()
TOK=re.compile(r'"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])+\'|//[^\n]*|/\*.*?\*/|[{}();]|\bR"',re.S)
def items(T,inside):
    # [lo,hi) of declarations directly in namespaces / extern "C" blocks (inside=False) or also in classes (inside=True)
    r=[]; st=[]; start=0; par=0; head=0
    for m in TOK.finditer(T):
        c=m.group()
        if c=='(': par+=1
        elif c==')': par-=1
        elif c=='{':
            h=T[start:m.start()].strip()
            ns=bool(re.match(r'(inline\s+)?namespace\b|extern\s*"C(\+\+)?"\s*$',h)) and par==0
            cl=inside and par==0 and bool(re.search(r'\b(class|struct|union)\b',h)) and not re.search(r'\)\s*(const|noexcept|override)?\s*$',h) and '=' not in h.split('struct')[-1]
            op=(not st or st[-1][0])
            st.append(((ns or cl) and op,start,par,op)); par=0
            if (ns or cl) and op: start=m.end()
        elif c=='}':
            if not st: continue
            o,s,par,op=st.pop()
            if o:
                e=m.end(); mm=re.match(r'\s*(__attribute__\s*\(\(.*?\)\)\s*)?;',T[e:e+200])
                if mm: e+=mm.end()
                r.append((s,e)); start=e
            elif op and par==0:
                # end of a function body, unless ';' or a declarator follows
                n=T[m.end():m.end()+80].lstrip()
                if n[:1] not in(';',',',')','=') and not re.match(r'\w+\s*[;,=\[]',n) : r.append((start,m.end())); start=m.end()
        elif c==';' and par==0 and (not st or st[-1][0]):
            r.append((start,m.end())); start=m.end()
    return r
def cut(T,R):
    R=sorted(R); o=[]; p=0
    for a,b in R:
        if a<p: 
            p=max(p,b); continue
        o.append(T[p:a]); o.append('\n'); p=b
    o.append(T[p:]); return re.sub(r'\n\s*\n+','\n',''.join(o))
ex=cf.ThreadPoolExecutor(4); good=lambda t:ok(t.split('\n'))
for level in (False,True,False,True,True):
    n0=len(T); I=[x for x in items(T,level) if x[0]<x[1]]; I.sort(key=lambda x:(x[1],-x[0])); dead=set(); i=len(I); size=max(1,len(I)//8); t=time.time()
    while i>0:
        sizes=[s for s in (size,size//4,size//16) if s>=1] or [1]
        tests=[[k for k in range(max(0,i-s),i)] for s in sizes]
        res=list(ex.map(lambda ks:good(cut(T,[I[k] for k in list(dead)+ks])),tests))
        for ks,x in zip(tests,res):
            if x: dead.update(ks); i=ks[0]; size=max(1,len(ks)*2); break
        else:
            s=len(tests[-1])
            if s==1: i-=1; size=1
            else: size=max(1,s//4)
        if time.time()-t>20: t=time.time(); open(out,'w').write(cut(T,[I[k] for k in dead])); print(level,'at',i,'of',len(I),'dead',len(dead),flush=True)
    T=cut(T,[I[k] for k in dead]); open(out,'w').write(T); print('pass',level,len(T),'bytes',T.count('\n'),'lines',flush=True)
