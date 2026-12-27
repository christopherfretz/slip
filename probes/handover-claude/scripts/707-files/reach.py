"""reach.py <name>...: the rules applied to the counting log. D = every include directory of every command of the database."""
import sys,json,os,shlex,collections,functools
O='$BUILD/707-scratch/count/'
SEP={'-I','-isystem','-iquote','-idirafter','-cxx-isystem'}
def dirs(db):
    out=set()
    for e in db:
        a=e.get('arguments') or shlex.split(e['command']); i=0
        while i<len(a):
            for o in SEP:
                v=a[i+1] if a[i]==o and i+1<len(a) else a[i][len(o):] if a[i].startswith(o) and a[i]!=o else None
                if v: out.add(os.path.normpath(os.path.join(e['directory'],v))); break
            else:
                if a[i].startswith('--embed-dir='): out.add(os.path.join(e['directory'],a[i][12:]))
            i+=1
    return sorted(out)
def owner(args):
    a=open(args).read().split('\n'); own=[(p,k) for k,p in zip(a[::2],a[1::2])]
    @functools.lru_cache(None)
    def cls(p):
        best=max(((len(q),k) for q,k in own if p==q or p.startswith(q+'/')),default=(0,'--readonly')); return best[1][2:]
    files=set()
    for q,k in own:
        if k=='--readonly': continue
        if os.path.isfile(q): files.add(q)
        for r,ds,fs in os.walk(q):
            if '.git' in ds: ds.remove('.git')
            files.update(p for p in (os.path.join(r,f) for f in fs) if cls(p)!='readonly')
    return cls,files
def comps(h):
    o=[]
    for p in h.split('/'):
        if p in('','.'): continue
        if p=='..': o and o.pop()
        else: o.append(p)
    return o
def main(n):
    db=json.load(open(O+n+'.json')); D=dirs(db); W=dirs(json.load(open('$BUILD/corpus/llvm$BUILD/compile_commands.json'))); cls,files=owner(O+n+'.args')
    byname=collections.defaultdict(list)
    for f in sorted(files): byname[f.rsplit('/',1)[-1]].append(f)
    @functools.lru_cache(None)
    def suffix(h):
        c=comps(h); return next((f for f in byname.get(c[-1],()) if f.split('/')[-len(c):]==c),None) if c else None
    @functools.lru_cache(None)
    def reach(h,ds):
        for d in {'D':D,'W':W}[ds]:
            p=os.path.join(d,h)
            if os.path.isfile(p):
                r=os.path.realpath(p)
                if cls(r)!='readonly': return r
    def beside(holder,w):
        p=os.path.join(os.path.dirname(holder),w[1:-1])
        if w[0]=='"' and os.path.isfile(p) and cls(os.path.realpath(p))!='readonly': return os.path.realpath(p)
    @functools.lru_cache(None)
    def swap(holder,w):  # the holder's path below one directory of the database, put below every other one
        if w[0]!='"': return None
        for d in D:
            if not holder.startswith(d+'/'): continue
            for e in D:
                p=os.path.join(e,os.path.dirname(holder[len(d)+1:]),w[1:-1])
                if e!=d and os.path.isfile(p) and cls(os.path.realpath(p))!='readonly': return os.path.realpath(p)
    R=collections.OrderedDict((k,collections.defaultdict(collections.Counter)) for k in ('found owned','macro','242: missing, name','242 without the exemption','707: missing, reachable','707 without the exemption','707 + found read-only','707 + found read-only, no exemption','707 + found read-only + holder below another directory','the same, no exemption, dirs of the whole llvm db'))
    tu=None; T=set(); N=0
    for l in open(O+n+'.tsv',errors='replace'):
        f=l.rstrip('\n').split('\t')
        if f[0]=='TU': tu=f[1]; T.add(tu); continue
        _,holder,line,spelled,ro,kind,w,state,target,comp=f; N+=1; h=w[1:-1]; comp=comp=='true'
        def hit(k,t): R[k][(t,f'{kind} {w} at {holder}:{line} ({ro})')][tu]+=1
        if state=='macro': hit('macro',''); continue
        if state=='found-owned': hit('found owned',target); continue
        s=suffix(h) if state=='missing' else None
        if s:
            hit('242 without the exemption',s)
            if not comp: hit('242: missing, name',s)
        r=None if h.startswith('/') else beside(spelled,w) or reach(h,'D')
        if r:
            if state=='missing':
                hit('707 without the exemption',r)
                if not comp: hit('707: missing, reachable',r)
            hit('707 + found read-only, no exemption',r)
            if not comp: hit('707 + found read-only',r)
        r=r or (None if h.startswith('/') else swap(spelled,w))
        if r and not comp: hit('707 + found read-only + holder below another directory',r)
        r=None if h.startswith('/') else beside(spelled,w) or reach(h,'W')
        if r: hit('the same, no exemption, dirs of the whole llvm db',r)
    print(f'== {n}: {len(T)} main files, {N} skipped includes judged, {len(D)} include directories in the database ({len(W)} in the whole one), {len(files)} owned/rebuilt files')
    for k,v in R.items():
        print(f'{len(set().union(*[set(c) for c in v.values()])) if v else 0:5} readers  {k}')
        for (t,at),c in sorted(v.items(),key=lambda x:-len(x[1]))[:12]: print(f'        {len(c):4} {t}  <- {at}')
for n in sys.argv[1:]: main(n)
