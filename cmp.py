import re,sys
def load(p,drop):
    L=open(p).read().split('\n')
    if drop: L=[l for l in L if not re.search(r' (A|B) t=false',l)]
    return L
def blocks(L):
    d={};cur=None
    for l in L:
        if not l: continue
        if not l.startswith(' '):
            cur=l.rsplit(' ',1)[0]; d.setdefault(cur,[]).append(l)
        else: d.setdefault(cur,[]).append(l)
    return d
a,b=sys.argv[1],sys.argv[2]
bm,bh=blocks(load(a,'main' in a)),blocks(load(b,'main' in a))
only_m=[k for k in bm if k not in bh]; only_h=[k for k in bh if k not in bm]
diff=[k for k in bm if k in bh and bm[k]!=bh[k]]
print('only first',len(only_m),only_m[:6]); print('only second',len(only_h)); print('differ',len(diff))
for k in diff[:60]:
    print('==',k)
    s1=set(bm[k][1:]); s2=set(bh[k][1:])
    for l in sorted(s1-s2): print('  -',l.strip()[:230])
    for l in sorted(s2-s1): print('  +',l.strip()[:230])
