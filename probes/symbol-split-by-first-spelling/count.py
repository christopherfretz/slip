"""count.py <run dir> [<old>:<new>] [-v] [<source root>...]: how many published
respellings can split a symbol, from the text of a run of `migrate run`.

The run dir holds `vfs.json` (the published overlay); the sources and the blobs
it names must still be at the paths it names, or the counts say nothing: `files
missing` must be 0. Default names: llvm:mason. The source roots add unchanged
headers, for the spelling of other templates.

A candidate is a name that depends on a template parameter, in the signature of
a function template, at a place that clang mangles as written, that the patch
respelled while another function template that spelled it the same before now
spells it otherwise. A candidate is no split yet: clang shares whole types only,
so compare the two return types by hand. Text only: names in a `#define` are not
seen, and friend templates are left out.

Control: `count.py policy legacy:acme` (a folder of this probe) finds candidates,
`count.py nothing-stays legacy:acme` finds none."""
import json,sys,os,re,difflib,collections
D=sys.argv[1]; FROM,TO=(sys.argv[2].split(':') if len(sys.argv)>2 and ':' in sys.argv[2] else ('llvm','mason')); files={}
def go(x,pre=''):
    if isinstance(x,list): [go(y,pre) for y in x]; return
    q=os.path.join(pre,x.get('name',''))
    if 'external-contents' in x: files[q]=x['external-contents']
    go(x.get('contents',[]),q); go(x.get('roots',[]),q)
if os.path.isdir(D+'/image'):  # a folder of this probe
    files={os.path.join(q,f):os.path.join(q,f).replace(D+'/source',D+'/image',1) for q,_,fs in os.walk(D+'/source') for f in fs}
else: go(json.load(open(D+'/vfs.json')))
TOK=re.compile(r'//[^\n]*|/\*.*?\*/|R"\((?:.|\n)*?\)"|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])+\'|(?m:^[ \t]*\#(?:[^\n\\]|\\\n|\\.)*)|[A-Za-z_]\w*|\d[\w.\']*|::|->|&&|\|\||==|!=|<=|>=|<<|\S',re.S)
def toks(t): return [(m.group(),m.start()) for m in TOK.finditer(t) if not m.group().startswith(('//','/*')) and not re.match(r'[ \t]*#',m.group())]
def close(T,i):  # T[i]=='<' ; index of the matching '>'
    d=p=0
    for j in range(i,min(len(T),i+3000)):
        x=T[j][0]
        if x in '([{': p+=1
        elif x in ')]}': p-=1
        elif p==0 and x=='<': d+=1
        elif p==0 and x=='>':
            d-=1
            if d==0: return j
    return None
KW={'const','typename','volatile','return','inline','constexpr','static','class','struct','template','operator','friend','explicit','virtual','extern','else','case','new','delete','throw'}
KEY={'decltype','noexcept','sizeof','alignof','requires','explicit','if','return','typeid'}
def paren(T,i):
    d=0
    for j in range(i,min(len(T),i+3000)):
        if T[j][0] in '([{': d+=1
        elif T[j][0] in ')]}':
            d-=1
            if d==0: return j
def matcher(A,B):
    """token of B -> same token of A: lines first, tokens inside the changed blocks"""
    m={}; la=collections.defaultdict(list); lb=collections.defaultdict(list)
    TA=toks(A); TB=toks(B)
    def lines(X,T):
        n=[0]; [n.append(k.end()) for k in re.finditer(r'\n',X)]; import bisect
        r=[[] for _ in n]; [r[bisect.bisect_right(n,o)-1].append(k) for k,(_,o) in enumerate(T)]; return X.split('\n'),r
    a,ra=lines(A,TA); b,rb=lines(B,TB)
    for t,i1,i2,j1,j2 in difflib.SequenceMatcher(None,a,b,autojunk=False).get_opcodes():
        if t=='equal':
            for k in range(i2-i1): m.update(zip(rb[j1+k],ra[i1+k]))
        elif t=='replace':
            xa=[k for r in ra[i1:i2] for k in r]; xb=[k for r in rb[j1:j2] for k in r]
            for g in difflib.SequenceMatcher(None,[TA[k][0] for k in xa],[TB[k][0] for k in xb],autojunk=False).get_matching_blocks():
                for k in range(g.size): m[xb[g.b+k]]=xa[g.a+k]
    return TA,TB,m
def sigs(T):
    """function templates: (namespaces, first, last, params, name)"""
    out=[]; st=[]; i=0
    while i<len(T):
        x=T[i][0]
        if x=='namespace':
            j=i+1; n=[]
            while j<len(T) and T[j][0] not in '{;=': n.append(T[j][0]); j+=1
            if j<len(T) and T[j][0]=='{': st.append(''.join(n) or '(anon)'); i=j+1; continue
        if x=='{': st.append(None)
        elif x=='}':
            if st: st.pop()
        elif x=='template' and i+1<len(T) and T[i+1][0]=='<':
            a=i; ps=[]; j=i
            while j+1<len(T) and T[j][0]=='template' and T[j+1][0]=='<':
                e=close(T,j+1)
                if e is None: break
                d=0
                for k in range(j+2,e+1):
                    y=T[k][0]
                    if y in ('<','(','['): d+=1
                    if (y in (',','=') or k==e) and d==0 and re.match(r'[A-Za-z_]\w*$',T[k-1][0]) and T[k-1][0] not in('typename','class'): ps.append(T[k-1][0])
                    if y in ('>',')',']'): d-=1
                j=e+1
            else:
                k=j; d=0; fn=None
                while k<len(T):
                    y=T[k][0]
                    if y=='<' :
                        e=close(T,k)
                        if e and e-k<400: k=e+1; continue
                    if y in '([':
                        if y=='(' and d==0 and fn is None and re.match(r'[A-Za-z_]\w*$|[^\w\s]',T[k-1][0]) and T[k-1][0] not in('decltype','noexcept','alignas','requires','explicit','__attribute__'): fn=T[k-1][0]
                        d+=1
                    elif y in ')]': d-=1
                    elif d==0 and y in '{;': break
                    elif d==0 and y==':' and fn: break
                    k+=1
                kind=T[j][0] if j<len(T) else ''
                if fn and ps and kind not in('class','struct','union','using','concept','friend'): out.append((tuple(n for n in st if n),a,k,ps,fn))
                i=j; continue
        i+=1
    return out
def asw(T,a,b,j,s,fn):
    """clang mangles the name T[j] (its chain starts at s) as written: an expression, not in a default type argument, noexcept or a body"""
    e=close(T,j+1) if T[j+1][0]=='<' else paren(T,j+1); n=T[j][0]
    if T[j+1][0]=='<':
        z=e+1
        if T[s-1][0] in('requires','&&','||') and n in CONC: return True
        if T[z][0]=='(' : pass                                   # f<X>(...)
        elif T[z][0]=='::':
            if T[s-1][0] in('typename','template'): return False  # typename X<T>::type
            while T[z][0]=='::' : z+=2 if T[z+1][0]!='template' else 3
            if T[z-1][0] in(fn,'operator','~') or T[z-2][0]=='~': return False   # the declarator itself
        elif not(n.endswith('_v') or n in VARS): return False
    elif n==fn: return False
    # enclosing brackets, outermost first
    st=[]
    for k in range(a,j):
        x=T[k][0]
        if x in '([{<' : st.append(k)
        elif x in ')]}>' and st: st.pop()
    if any(T[k-1][0]=='noexcept' for k in st if k): return False
    h=[k for k in st if T[k][0]=='<' and T[k-1][0]=='template']
    if h:
        k=j; d=0
        while k>h[-1]:
            x=T[k][0]
            if x in ')]}>': d+=1
            elif x in '([{<': d-=1
            elif x==',' and d==-(len(st)-st.index(h[-1])-1): break
            k-=1
        if T[k+1][0] in('typename','class'): return False
    return True
def names(T,a,b,ps):
    """dependent template-ids and qualified names in [a,b): (qualifier, terminal text with parameters renamed, token index)"""
    r=[]; i=a
    while i<b:
        if (re.match(r'[A-Za-z_]\w*$',T[i][0]) and T[i][0] not in KW or T[i][0]=='::') and (i==0 or T[i-1][0]!='::' ):
            j=i; q=[]
            if T[j][0]=='::': q.append(''); j+=1
            while j+2<b and re.match(r'[A-Za-z_]\w*$',T[j][0]) and T[j+1][0]=='::' : q.append(T[j][0]); j+=2
            if j<b and j+1<len(T) and T[j+1][0] in '<(' and T[j][0] not in KEY:
                e=close(T,j+1) if T[j+1][0]=='<' else paren(T,j+1)
                if e and e<=b:
                    arg=[]
                    for x,_ in T[j+1:e+1]:
                        if x=='::':
                            if arg and re.match(r'[A-Za-z_]\w*$',arg[-1]) and arg[-1] not in ps: arg.pop()
                        else: arg.append(x)
                    if any(p in arg for p in ps): r.append(('::'.join(q),T[j][0]+' '.join('$%d'%ps.index(x) if x in ps else x for x in arg),j,i))
            i=j+1; continue
        i+=1
    return r
for r in [x for x in sys.argv[3:] if x!='-v']:
    for q,_,fs in os.walk(r):
        for f in fs:
            if f.endswith(('.h','.cpp','.def','.inc')): files.setdefault(os.path.join(q,f),os.path.join(q,f))
VARS=set(); CONC=set()
for p,b in files.items():
    if not os.path.exists(b): continue
    CONC|=set(re.findall(r'\bconcept\s+(\w+)',open(b,errors='replace').read()))
    VARS|=set(re.findall(r'template\s*<[^;{}()]*>\s*(?:static\s+|inline\s+|constexpr\s+)*(?:const\s+)?(?:bool|auto|unsigned|int|size_t)\s+(\w+)\s*=',open(b,errors='replace').read()))
S=collections.Counter({'files missing':0}); idx=collections.defaultdict(list); resp=[]
for path,blob in sorted(files.items()):
    if not os.path.exists(path) or not os.path.exists(blob): S['files missing']+=1; continue
    A=open(path,errors='replace').read(); B=open(blob,errors='replace').read()
    if A==B: S['files same']+=1
    else: S['files changed']+=1
    TA,TB,m=matcher(A,B)
    for ns,a,b,ps,fn in sigs(TB):
        S['function templates']+=1; stays=FROM in '::'.join(ns).split('::'); S['  staying in llvm']+=stays
        for q,term,j,at in names(TB,a,b,ps):
            if not asw(TB,a,b,j,at,fn): S['  not mangled as written']+=1; continue
            S['dependent names mangled as written']+=1
            i=m.get(j); old=None
            if i is not None:
                k=i; o=[]
                while k>=1 and TA[k-1][0]=='::':
                    if k>=2 and re.match(r'[A-Za-z_]\w*$',TA[k-2][0]): o.insert(0,TA[k-2][0]); k-=2
                    else: o.insert(0,''); k-=1
                old='::'.join(o)
            row=(re.sub(r'.*/(src/llvm|w/src|src)/','',path),B.count('\n',0,TB[j][1])+1,'::'.join(ns),fn,old,q,term,stays); idx[term].append(row)
            if old is not None and old!=q or old is None: resp.append(row)
print(dict(S)); print('respelled dependent names in function-template signatures',len(resp),'in stayers',sum(r[7] for r in resp))
pure=lambda o,q: o is not None and re.sub(r'\b%s\b'%FROM,TO,o)==q
new=[]
for r in resp:
    tw=[x for x in idx[r[6]] if x[5]!=r[5]]; was=[x for x in tw if x[4]==r[4]]
    if '-v' in sys.argv or was: print(('STAY ' if r[7] else 'move ')+f'{r[0]}:{r[1]} {r[3]}  {r[4]!r} -> {r[5]!r}  {r[6][:90]}  other-spelled twins {len(tw)}, spelled the same before {len(was)}')
    if was: new.append(r); [print('      twin',x[0],x[1],x[3],repr(x[4]),'->',repr(x[5])) for x in was[:4]]
print('pure from->to',sum(pure(r[4],r[5]) for r in resp),'| candidates of a NEW split',len(new),'by file',dict(collections.Counter(r[0] for r in new)),'| of them in stayers',sum(r[7] for r in new))
