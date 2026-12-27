# Classifies the output of `probe595 -t`: which rows' own part starts right after the template head(s).
import sys,re,ast,collections
def skip(s,i):
    while True:
        m=re.compile(r'\s+|//[^\n]*|/\*.*?\*/',re.S).match(s,i)
        if not m or m.end()==i: return i
        i=m.end()
def bal(s,i,o,c):
    n=0
    while i<len(s):
        if o=='<' and s[i]=='(' : i=bal(s,i,'(',')'); continue
        if s[i]==o:n+=1
        elif s[i]==c:
            n-=1
            if n==0:return i+1
        i+=1
    return i
cnt=collections.Counter();exs={}
for l in sys.stdin:
    f=l.rstrip('\n').split('\t')
    if len(f)<6 or not f[1].startswith('pat='):continue
    k=f[0]+(' (template)' if f[1]=='pat=true' else ' (no template row)')
    if f[2]!='ok': c=f[2];e=f[5]
    else:
        p,t,o=(ast.literal_eval(re.sub(r'\\u\{(\w+)\}',lambda m:'\\u%04x'%int(m[1],16),x)) for x in f[3:6])
        i=0;heads=0
        while p.startswith('template',i):
            i=skip(p,i+8)
            if i<len(p) and p[i]=='<': i=skip(p,bal(p,i,'<','>'));heads+=1
            else: break
        r=p[i:].strip()
        c='START exact' if not r else ('requires-clause between, start?' if r.startswith('requires') else 'START WRONG')
        c+=', tail '+repr(re.sub(r'\s+|//[^\n]*|/\*.*?\*/','',t,flags=re.S))[:30]
        e=(p[-110:]+' ## '+o[:60]).replace('\n',' ')
    cnt[k,c]+=1;exs.setdefault((k,c),[]).append(e)
for (k,c),n in sorted(cnt.items()): 
    print(f'{n:6} {k}: {c}'); 
    for e in exs[k,c][:int(sys.argv[1]) if len(sys.argv)>1 else 1]: print('          ',e[:190])
