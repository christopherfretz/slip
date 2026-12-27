# walk.py <front-end dump> <regex of the attempt's key>...: from each open attempt down the delegations to the keys that hold the miss themselves
import re,sys
rows={};deleg={};extra={}
for l in open(sys.argv[1],errors='replace'):
    if not l.startswith('keys  key='): continue
    l=l[10:].rstrip('\n')
    m=re.match(r'(.*) rows=(\d+) unaccounted=(\S+)(.*)$',l)
    if m: rows[m[1]]=(int(m[2]),m[3],m[4].strip()); continue
    m=re.match(r'(.*?) delegation=(.*)$',l)
    if m: deleg.setdefault(m[1],[]).append(m[2]); continue
    m=re.match(r'(.*) (fail=.*|unaccounted-misses=.*|place=.*|diverged.*|cause=.*)$',l)
    if m and not m[2].startswith('place='): extra.setdefault(m[1],[]).append(m[2])
def find(k):
    if k in rows: return k
    c=re.sub(r' (linked|order|n)=.*$','',k)
    return c if c in rows else None
for p in sys.argv[2:]:
    for k in [k for k in rows if re.search(p,k) and 'cert=0' in rows[k][2]]:
        print('ATTEMPT',k[:330],rows[k],extra.get(k))
        seen=set();st=[(k,0)]
        while st:
            x,d=st.pop()
            if x in seen: continue
            seen.add(x)
            for y in deleg.get(x,[]):
                z=find(y)
                if z is None: print('   '*(d+1)+'NO KEY',y[:260]); continue
                if 'cert=0' in rows[z][2]: print('   '*(d+1)+'open',z[:260],rows[z],extra.get(z)); st.append((z,d+1))
