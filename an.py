import sys,re
buf=[]; out={}
cur=None
for line in open(sys.argv[1]):
    if line.startswith('ZZSR') or line.startswith('ZZUNOWNED'):
        buf.append(line.rstrip()); continue
    m=re.match(r'-- (\S+) side=(\S) tables=(\S+) r13_off=(\S+)',line)
    if m:
        key=(m.group(1),m.group(3),m.group(4))
        if buf:
            out.setdefault(key,[]).extend(buf); buf=[]
filt=sys.argv[2] if len(sys.argv)>2 else 'ZZSR'
pat=sys.argv[3] if len(sys.argv)>3 else ''
for k,v in out.items():
    sel=sorted(set(x for x in v if x.startswith(filt) and re.search(pat,x)))
    if sel:
        print('##',k)
        for x in sel: print('  ',x)
