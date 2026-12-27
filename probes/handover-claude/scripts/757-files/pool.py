# pool.py <label> <root>...: groups of function templates that write the same dependent owned name in the same spelling (a split needs one of a group to be respelled alone)
import sys,re,os,collections
from sigscan import *
F=[os.path.join(q,f) for r in sys.argv[2:] for q,_,fs in os.walk(r) for f in fs if f.endswith(('.h','.cpp','.def','.inc'))]
T={f:toks(open(f,errors='replace').read()) for f in set(F)}
decl=set()
for t in T.values():
    for (a,_),(b,_) in zip(t,t[1:]):
        if a in('class','struct','using','concept') : decl.add(b)
for t in T.values():
    for ns,a,b,ps,fn in sigs(t): decl.add(fn)
    for i in range(len(t)-2):
        if t[i][0] in('bool','unsigned','size_t','auto') and t[i+2][0]=='=' : decl.add(t[i+1][0])
G=collections.defaultdict(set)
for f,t in T.items():
    for ns,a,b,ps,fn in sigs(t):
        for q,term,j in names(t,a,b,ps):
            n=re.match(r'\w+',term).group()
            # an expression: inside the signature after decltype/enable_if/noexcept/requires or with ::value; a plain class type is mangled canonically
            tail=[x for x,_ in t[j+1:j+1+80]]
            if n not in decl or n==fn or q.split('::')[-1] in ps: continue
            e=close(t,j+1) if t[j+1][0]=='<' else paren(t,j+1)
            expr = t[j+1][0]=='(' or (e+1<len(t) and t[e+1][0]=='::') or n.endswith('_v') or n in('all_of','is_one_of')
            z=e+1
            while z+2<len(t) and t[z][0]=='::' and re.match(r'~?\w+$|operator',t[z+1][0]): z+=2
            decl_of = z>e+1 and (t[z-1][0]==fn or t[z][0]=='(' and t[z-1][0]==fn or 'operator' in t[z-1][0] or t[z-1][0]=='~')
            if expr and not decl_of: G[(q,term)].add((f,fn,t[a][1]))
M={k:v for k,v in G.items() if len(v)>1}
print(sys.argv[1],'names in signatures written as an expression',len(G),'| written by two or more function templates',len(M),'| templates in those',len({x for v in M.values() for x in v}),'| files',len({x[0] for v in M.values() for x in v}))
for (q,term),v in sorted(M.items(),key=lambda kv:-len(kv[1]))[:14]: print('   ',len(v),repr(q),term[:70],sorted({os.path.basename(x[0]) for x in v})[:4],sorted({x[1] for x in v})[:6])
