import re,sys
def slots(a,b):
    f,g={}, {}; other=0
    for x,y in zip(a,b):
        if len(a)!=len(b): return 'length'
        r=r'(-?\d*)\(%rsp\)'
        if re.sub(r,'S',x)!=re.sub(r,'S',y): other+=1
        for p,q in zip(re.findall(r,x),re.findall(r,y)):
            if f.setdefault(p,q)!=q or g.setdefault(q,p)!=p: return ('no map',x,y)
    return 'other lines',other,{int(k or 0):int(v or 0) for k,v in f.items() if k!=v}
from ex import body
for n in ('mason','llvn','abcd'): print('JSONTest',n,slots(body('j-llvm.s','llvm'),body(f'j-{n}.s',n)))
for k in (9,12):
    for n in ('mason','llvn','abcd'): print(k,n,slots(open(f't/llvm{k}.n').read().split('\n'),open(f't/{n}{k}.n').read().split('\n')))
