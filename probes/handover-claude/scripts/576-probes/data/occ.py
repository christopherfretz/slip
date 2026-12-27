"""occ.py <summary.json.gz> <out.json>: preprocess every unit with its own command, lex the live tokens, list namespace aliases and using enum."""
import gzip,json,sys,re,subprocess,shlex,collections,os
from concurrent.futures import ThreadPoolExecutor
s=json.load(gzip.open(sys.argv[1])); db=json.load(open('$BUILD/corpus/llvm$BUILD/compile_commands.json'))
by=collections.defaultdict(list)
for e in db: by[os.path.normpath(os.path.join(e['directory'],e['file']))].append(e)
LM=re.compile(r'# (\d+) "((?:[^"\\]|\\.)*)"')
TOK=re.compile(r'"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)*\'|R"([^()\\ ]*)\(|[A-Za-z_]\w*|\d[\w.\']*|::|[^\s]')
def toks(txt):
    f=l=None; raw=None
    for ln in txt.split('\n'):
        if raw is None:
            m=LM.match(ln)
            if m: l=int(m[1]); f=m[2]; continue
            if ln.startswith('#'): l+=1; continue
        i=0
        while i<len(ln):
            if raw is not None:
                j=ln.find(raw,i)
                if j<0: break
                i=j+len(raw); raw=None; continue
            m=TOK.search(ln,i)
            if not m: break
            i=m.end()
            if m[1] is not None and m[0].startswith('R"'): raw=')'+m[1]+'"'; continue
            yield m[0],f,l
        l+=1
def scan(u):
    es=by.get(u) or []
    if len(es)!=1: return u,None,f'{len(es)} entries'
    e=es[0]; a=e.get('arguments') or shlex.split(e['command'])
    b=[];k=0
    while k<len(a):
        if a[k]=='-o': k+=2; continue
        if a[k]!='-c': b.append(a[k])
        k+=1
    p=subprocess.run(b+['-E','-w'],cwd=e['directory'],capture_output=True,text=True,errors='replace')
    if p.returncode: return u,None,p.stderr[:300]
    T=list(toks(p.stdout)); files={f for _,f,_ in T}
    st=[];hits=[];start=0
    for i,(t,f,l) in enumerate(T):
        if t in ';': start=i+1
        elif t=='{':
            h=[x[0] for x in T[start:i]]
            if 'namespace' in h and '=' not in h and '(' not in h[h.index('namespace')+1:][:1]:
                n=''.join(x for x in h[h.index('namespace')+1:] if x not in('[',']')) or '(unnamed)'; st.append('ns '+n)
            elif h[:1]==['extern']: st.append('linkage')
            else: st.append('block')
            start=i+1
        elif t=='}':
            if st: st.pop()
            start=i+1
        elif t=='namespace' and i+2<len(T):
            j=i+1
            if re.match(r'[A-Za-z_]',T[j][0]):
                j+=1
                while T[j][0]=='[' or T[j][0]==']' : j+=1
                if T[j][0]=='=':
                    e2=j+1
                    while T[e2][0]!=';': e2+=1
                    hits.append(('alias',f,l,' / '.join(st),T[i+1][0]+' = '+''.join(x[0] for x in T[j+1:e2])))
        elif t=='using' and T[i+1][0]=='enum':
            e2=i+2
            while T[e2][0]!=';': e2+=1
            hits.append(('using enum',f,l,' / '.join(st),''.join(x[0] for x in T[i+2:e2])))
    return u,hits,[len(T),len(files),sorted(files),len(st)]
units=sorted({u['main_path'] for u in s['units']})
print(len(units),'units')
res={}
with ThreadPoolExecutor(2) as ex:
    for u,h,x in ex.map(scan,units): res[u]=(h,x)
json.dump(res,open(sys.argv[2],'w'))
bad=[(u,x) for u,(h,x) in res.items() if h is None]; print('failed',len(bad),bad[:3])
print('unbalanced',sum(1 for h,x in res.values() if h is not None and x[3]))
c=collections.defaultdict(set)
for u,(h,x) in res.items():
    for k in h or []: c[tuple(k)].add(u)
for k,v in sorted(c.items()): print(len(v),k)
