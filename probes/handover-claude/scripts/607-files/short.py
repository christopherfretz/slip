"""short.py <out.txt>: one line per case; rows about substitution attempts (`bindings in ...`) counted apart from the others"""
import re,sys
cur=None; O=[]
for l in open(sys.argv[1]):
    if not l.startswith('    '): cur=[l.rstrip(),[],0]; O.append(cur)
    elif cur:
        x=l.strip()
        if re.match(r'(derived_)?\w+ bindings in',x): cur[2]+=1
        else: cur[1].append(re.sub(r' field=None| cause=None','',x))
for h,r,n in O:
    if h.startswith('ok'): continue
    print(h[:150]+'  | '+('; '.join(r)[:260] or '-')+(f'  [+{n} binding rows]' if n else ''))
