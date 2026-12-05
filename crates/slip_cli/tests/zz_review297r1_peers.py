import re,sys,csv,os
D=sys.argv[1]
def lex(src):
    # yield (kind, text, pos)
    i=0;n=len(src);out=[]
    while i<n:
        c=src[i]
        if src.startswith('//',i):
            j=src.find('\n',i); i=n if j<0 else j; continue
        if c=='"' :
            j=i+1;buf=[]
            while src[j]!='"':
                if src[j]=='\\':
                    e=src[j+1]
                    if e=='n': buf.append('\n')
                    elif e=='t': buf.append('\t')
                    elif e=='\n':
                        j+=2
                        while src[j] in ' \t\n': j+=1
                        continue
                    else: buf.append(e)
                    j+=2
                else: buf.append(src[j]); j+=1
            out.append(('s',''.join(buf),i)); i=j+1; continue
        if src.startswith('r#"',i):
            j=src.find('"#',i+3); out.append(('s',src[i+3:j],i)); i=j+2; continue
        if c.isalnum() or c=='_':
            j=i
            while j<n and (src[j].isalnum() or src[j]=='_' or src.startswith('::',j)): j+= 2 if src.startswith('::',j) else 1
            out.append(('i',src[i:j],i)); i=j; continue
        if c.isspace(): i+=1; continue
        out.append(('p',c,i)); i+=1
    return out
def consts(toks):
    m={}
    for k in range(len(toks)-4):
        if toks[k]==('i','const',toks[k][2]) or (toks[k][0]=='i' and toks[k][1]=='const'):
            name=toks[k+1][1]
            # find '=' then string
            j=k+2
            while toks[j][1]!='=' : j+=1
            if toks[j+1][0]=='s' and toks[j+2][1]==';': m[name]=toks[j+1][1]
    return m
def variant(toks,cm,name):
    for k,t in enumerate(toks):
        if t[0]=='s' and t[1]==name and toks[k-2][1]=='name':
            # backtrack to 'Variant' '{'
            j=k
            while not (toks[j][1]=='Variant' and toks[j+1][1]=='{'): j-=1
            depth=0;e=j+1
            while True:
                if toks[e][1] in '{[(': depth+=1
                if toks[e][1] in '}])': depth-=1
                e+=1
                if depth==0: break
            body=toks[j+2:e-1]
            return fields(body,cm), toks[e:e+30]
    return None,None
def fields(body,cm):
    f={};k=0
    while k<len(body):
        if body[k][0]=='i' and k+1<len(body) and body[k+1][1]==':' and body[k][1] in ('policy','files','views','name','class'):
            key=body[k][1];j=k+2;depth=0;vals=[]
            while j<len(body):
                t=body[j]
                if t[1] in '{[(' and t[0]=='p': depth+=1
                if t[1] in '}])' and t[0]=='p': depth-=1
                if depth<0 or (depth==0 and t[1]==','): break
                if t[0]=='s': vals.append(t[1])
                elif t[0]=='i' and t[1] in cm: vals.append(cm[t[1]])
                elif t[0]=='i' and t[1] not in ('Some','None'): vals.append('<'+t[1]+'>')
                elif t[0]=='i': vals.append(t[1])
                j+=1
            f[key]=vals;k=j
        else: k+=1
    return f
srcs={}
for fn in os.listdir(D):
    if fn.endswith('.rs'):
        s=open(os.path.join(D,fn)).read(); t=lex(s); srcs[fn]=(t,consts(t))
def find(suite,name):
    files={'raw-a':['raw_a.rs','raw_policy.rs'],'raw-b':['raw_b.rs','raw_policy.rs'],'raw-c':['raw_c.rs','raw_policy.rs'],'raw-d':['raw_d.rs','raw_policy.rs'],'raw-e':['raw_e.rs','raw_policy.rs']}.get(suite,[suite+'.rs'])
    for fn in files:
        t,cm=srcs[fn]; v,after=variant(t,cm,name)
        if v: return fn,v,after
    return None,None,None
rows=list(csv.reader(open(os.path.join(D,'raw_binding_provenance.tsv')),delimiter='\t'))[1:]
for r in rows:
    if not r[5]: continue
    a=find(r[0],r[1]); b=find(r[5],r[6])
    if not a[1] or not b[1]: print('MISSING',r[0],r[1],r[5],r[6],bool(a[1]),bool(b[1])); continue
    same_files=a[1].get('files')==b[1].get('files'); same_views=a[1].get('views')==b[1].get('views')
    ra=[x[1] for x in a[2][:12] if x[0] in 's' or x[1] in('Some','None')][:3]
    print(f"{r[0]:6} {r[1][:48]:48} -> {r[5]:6} {r[6][:44]:44} files={same_files} views={same_views} pol={a[1].get('policy')}|{b[1].get('policy')} tail={ra}")
