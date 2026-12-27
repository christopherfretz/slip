"""classes with two static_asserts of the same text, in the preprocessed units of the Support slice"""
import json,re,subprocess as sp,sys,shlex
from concurrent.futures import ThreadPoolExecutor
db=json.load(open(sys.argv[1])); TOK=re.compile(r'''R"([^()\\ ]{0,16})\(.*?\)\1"|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[A-Za-z_]\w*|\d[\w.']*|\s+|.''',re.S)
def unit(c):
    a=c.get('arguments') or shlex.split(c['command']); out=[]; skip=0
    for x in a:
        if skip: skip=0; continue
        if x=='-o': skip=1; continue
        if x=='-c': continue
        out.append(x)
    r=sp.run(out+['-E','-P'],cwd=c['directory'],capture_output=True,text=True,errors='replace')
    if r.returncode: return c['file'],r.stderr[-300:],0
    t=[m.group(0) for m in TOK.finditer(r.stdout)]; t=[x for x in t if not x.isspace()]
    st=[]; head=[]; found=[]; n=0; i=0
    while i<len(t):
        x=t[i]
        if x=='{':
            # a class head: class/struct/union outside template parameters and parentheses
            h=head; d=0; cls=None; par=0
            for k,y in enumerate(h):
                if y=='<': d+=1
                elif y=='>': d=max(0,d-1)
                elif y=='(': par+=1
                elif y==')': par-=1
                elif y in('class','struct','union') and d==0 and par==0 and (k==0 or h[k-1]!='enum'): cls=' '.join(h[k:k+8])
            if cls and ')' in h[-1:]: cls=None
            st.append((cls,{},'template' in h)); head=[]
        elif x=='}':
            if st:
                cls,seen,tm=st.pop()
                if cls: found+=[(cls,k,v,tm) for k,v in seen.items() if v>1]
            head=[]
        elif x==';' : head=[]
        elif x in('static_assert','_Static_assert') and t[i+1]=='(':
            d=0;j=i+1
            while True:
                if t[j]=='(':d+=1
                elif t[j]==')':
                    d-=1
                    if d==0:break
                j+=1
            if st and st[-1][0]: n+=1; k=' '.join(t[i:j+1]); st[-1][1][k]=st[-1][1].get(k,0)+1
            i=j; head=[]
        else:
            head.append(x)
            if x==':' and len(head)==2 and head[0] in('public','private','protected'): head=[]
        i+=1
    return c['file'],found,n
with ThreadPoolExecutor(8) as ex: R=list(ex.map(unit,db))
bad=[r for r in R if isinstance(r[1],str)]; print('units',len(R),'failed',len(bad),bad[:2])
S={(a,b,v,tm) for r in R if not isinstance(r[1],str) for a,b,v,tm in r[1]}
print('class assertions seen (all units, with repeats)',sum(r[2] for r in R),'distinct class/text pairs with the same text twice',len(S))
for s in sorted(S): print(s)
